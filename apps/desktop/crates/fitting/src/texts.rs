//! Text only a user interface shows, from `texts.dat`.

#[allow(warnings, clippy::all)]
#[rustfmt::skip]
#[path = "generated/texts_generated.rs"]
mod generated;

use flatbuffers::InvalidFlatbuffer;
use generated::texts as fbs;

use crate::{Game, format::short};

/// Units EVE writes against the number.
const ATTACHED_UNITS: [&str; 3] = ["%", "+", "x"];

pub struct Texts {
    bytes: Vec<u8>,
}

/// The bonuses of one heading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BonusSection {
    pub title: String,
    pub bonuses: Vec<Bonus>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bonus {
    /// Like "7.5%", or a dot for one without a number.
    pub value: String,
    pub text: Vec<Span>,
}

/// A part of a text with one style.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

impl Texts {
    pub fn new(bytes: Vec<u8>) -> Result<Self, InvalidFlatbuffer> {
        fbs::root_as_texts(&bytes)?;
        Ok(Self { bytes })
    }

    /// What EVE shows when hovering a ship, in the order it shows it; nothing for most types.
    pub fn bonuses(&self, game: &Game, type_id: i32) -> Vec<BonusSection> {
        let root = fbs::root_as_texts(&self.bytes).expect("verified when opened");
        let Some(all) = root.type_bonuses() else { return Vec::new() };
        let Some(found) = all.lookup_by_key(type_id, |one, id| one.key_compare_with_value(*id)) else {
            return Vec::new();
        };
        let section = |title: String, bonuses: Option<flatbuffers::Vector<'_, _>>| {
            let bonuses = bonuses.into_iter().flatten().map(|one| bonus(game, one)).collect();
            BonusSection { title, bonuses }
        };
        let skills = found.skills().into_iter().flatten().collect::<Vec<_>>();
        let mut sections: Vec<BonusSection> = skills
            .into_iter()
            .rev()
            .map(|skill| {
                let name = game.type_name(skill.skill_type_id()).unwrap_or("Unknown");
                section(format!("{name} bonuses (per skill level):"), Some(skill.bonuses()))
            })
            .collect();
        sections.push(section("Role Bonus:".to_owned(), found.role_bonuses()));
        sections.push(section("Misc bonus:".to_owned(), found.misc_bonuses()));
        sections.retain(|section| !section.bonuses.is_empty());
        sections
    }
}

fn bonus(game: &Game, raw: fbs::TypeBonus<'_>) -> Bonus {
    let value = raw.bonus().map_or_else(
        || "\u{b7}".to_owned(),
        |value| {
            let value = short(value.into(), 2);
            let units = game.sde.root().dogma_units();
            let unit = units.and_then(|units| units.iter().find(|unit| unit.id() == raw.unit_id())?.display_name());
            match unit {
                Some(unit) if ATTACHED_UNITS.contains(&unit) => format!("{value}{unit}"),
                Some(unit) if !unit.is_empty() => format!("{value} {unit}"),
                _ => value,
            }
        },
    );
    Bonus { value, text: markup(raw.text()) }
}

/// EVE's markup as styled parts; tags may close out of order, as in EVE's own text.
fn markup(text: &str) -> Vec<Span> {
    let mut open = [0_u32; 4];
    let mut spans = Vec::new();
    let (mut from, mut search) = (0, 0);
    while let Some(start) = text[search..].find('<').map(|at| search + at) {
        let inside = &text[start + 1..];
        let (closes, name) = match inside.strip_prefix('/') {
            Some(name) => (true, name),
            None => (false, inside),
        };
        let mut letters = name.chars();
        let tag = letters.next();
        let ends_name = !letters.next().is_some_and(|next| next.is_alphanumeric() || next == '_');
        let index = tag.and_then(|tag| "abiu".find(tag));
        let end = inside.find('>').map(|at| start + 1 + at + 1);
        let (Some(index), Some(end), true) = (index, end, ends_name) else {
            search = start + 1;
            continue;
        };
        spans.extend(span(&text[from..start], open));
        open[index] = if closes { open[index].saturating_sub(1) } else { open[index] + 1 };
        (from, search) = (end, end);
    }
    spans.extend(span(&text[from..], open));
    spans
}

/// With how many of `a`, `b`, `i` and `u` are open.
fn span(text: &str, [link, bold, italic, underline]: [u32; 4]) -> Option<Span> {
    // Links are shown bold.
    let span = Span { text: text.to_owned(), bold: link + bold > 0, italic: italic > 0, underline: underline > 0 };
    (!text.is_empty()).then_some(span)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn styled(text: &str, bold: bool, italic: bool) -> Span {
        Span { text: text.to_owned(), bold, italic, underline: false }
    }

    #[test]
    fn styles_the_markup() {
        assert_eq!(
            markup("bonus to <a href=showinfo:3454><b>Missile</a></b> and <i>a < b</i>"),
            [
                styled("bonus to ", false, false),
                styled("Missile", true, false),
                styled(" and ", false, false),
                styled("a < b", false, true),
            ]
        );
    }
}
