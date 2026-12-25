use std::fmt;
use std::io::Read;

use base64::Engine;
use esf_data::InfoNameSde;
use esf_dogma_engine::{Character, Fit};
use esf_format::{dna, import_fit, link, post_load};

use crate::Game;

#[derive(Debug, PartialEq, Eq)]
pub enum ImportError {
    /// A killmail link holds no fit, only its ID and hash at ESI.
    Killmail(String),
    Invalid(String),
}

impl fmt::Display for ImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Killmail(_) => f.write_str("The fit of a killmail link is at ESI"),
            Self::Invalid(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for ImportError {}

fn invalid(error: impl fmt::Display) -> ImportError {
    ImportError::Invalid(error.to_string())
}

impl Game {
    /// Reads a fit as a user pastes it: any text format, or a link to EVEShip.fit. Flown by `character`.
    pub fn import(&self, text: &str, character: Character) -> Result<Fit, ImportError> {
        let names = InfoNameSde::new(&self.sde, Some(&self.names)).map_err(invalid)?;
        let linked = link_of(text.trim());
        let text = linked.as_deref().unwrap_or(text.trim());

        let (mut fit, complete) = match text.split_once(':') {
            Some(("killmail", payload)) => return Err(ImportError::Killmail(payload.to_owned())),
            Some(("dna", payload)) => (dna::load_dna(&self.sde, payload).map_err(invalid)?, false),
            Some((version @ ("v1" | "v2" | "v3" | "eft"), payload)) => {
                let fit = link::load_link(&names, version, &unpack(payload)?).map_err(invalid)?;
                (fit, version != "eft")
            }
            _ => return Ok(import_fit(&self.sde, &names, text, character).map_err(invalid)?.fit),
        };
        fit.character = character;
        if !complete {
            post_load(&self.sde, &mut fit);
        }
        Ok(fit)
    }
}

/// The fit in a link to the website: `?fit=<fit>`, or `#fit:<fit>` as v1 of the website wrote them.
fn link_of(text: &str) -> Option<String> {
    let rest = text.strip_prefix("https://")?;
    let (host, path) = rest.split_once(['/', '?', '#'])?;
    if host != "eveship.fit" && !host.ends_with(".eveship.fit") {
        return None;
    }
    if let Some((_, fit)) = path.split_once("#fit:").or_else(|| Some(("", path.strip_prefix("fit:")?))) {
        return Some(decode_percent(fit));
    }
    let query = path.split('#').next()?.rsplit('?').next()?;
    query.split('&').find_map(|pair| pair.strip_prefix("fit=")).map(decode_percent)
}

fn decode_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        decoded.push(escaped.unwrap_or(bytes[at]));
        at += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// More than any fit unpacks to, so a small link cannot fill the memory.
const LARGEST: u64 = 1 << 20;

fn unpack(payload: &str) -> Result<String, ImportError> {
    // A `+` in a query string reads back as a space.
    let packed = base64::engine::general_purpose::STANDARD.decode(payload.replace(' ', "+")).map_err(invalid)?;
    let mut text = String::new();
    flate2::read::GzDecoder::new(packed.as_slice()).take(LARGEST).read_to_string(&mut text).map_err(invalid)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_fit_in_a_link() {
        assert_eq!(link_of("https://eveship.fit/?fit=eft:a%2Bb%3D&x=1").as_deref(), Some("eft:a+b="));
        assert_eq!(link_of("https://next.eveship.fit/?x=1&fit=esf1:abc#top").as_deref(), Some("esf1:abc"));
        assert_eq!(link_of("https://eveship.fit/#fit:v2:abc").as_deref(), Some("v2:abc"));
        assert_eq!(link_of("https://example.com/?fit=esf1:abc"), None);
        assert_eq!(link_of("[Rifter, https://eveship.fit/?fit=x]"), None);
    }
}
