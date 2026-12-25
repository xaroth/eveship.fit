use esf_dogma_engine::Fit;
use esf_format::{eft, esf};

use crate::Game;

impl Game {
    /// Nothing for a ship the SDE does not know.
    pub fn to_eft(&self, fit: &Fit) -> Option<String> {
        eft::save_eft(&self.sde, fit).ok()
    }

    /// Opens the fit on the website.
    pub fn to_link(&self, fit: &Fit) -> Option<String> {
        let bytes = esf::save_esf_binary(&self.sde, &[esf::from_fit(&self.sde, fit).ok()?]).ok()?;
        Some(format!("https://eveship.fit/?fit=esf1:{}", esf::encode_base64url(&bytes)))
    }

    /// The text format of EVEShip.fit, which keeps everything of a fit.
    pub fn to_esf(&self, fit: &Fit) -> Option<String> {
        esf::save_esf(&self.sde, &[esf::from_fit(&self.sde, fit).ok()?]).ok()
    }
}
