//! What Show Info says about a type, as the website has it.

use esf_dogma_engine::{Fit, Slot};

use crate::{Game, Simulation, browse::sort_key};

/// What was asked about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// The ship of the fit.
    Hull,
    /// The item at this place in the fit, or the charge loaded in it.
    Item(usize),
    /// A type on its own.
    Type,
}

/// Where the subject is in the fit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Hull,
    NotFitted,
    Fitted(Slot),
    Loaded(Slot),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    /// What a fitted item was before it was mutated.
    pub mutated_from: Option<i32>,
    pub place: Place,
    /// The published ones; as the fit has them for the hull and what is fitted.
    pub attributes: Vec<InfoAttribute>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InfoAttribute {
    pub id: i32,
    pub name: String,
    pub text: String,
    /// How the fit changes the value, if it does.
    pub better: Option<bool>,
}

impl Game {
    pub fn info(&self, type_id: i32, subject: Subject, fit: Option<&Simulation>) -> Info {
        let mut listed = type_id;
        let mut mutated_from = None;
        let mut place = Place::NotFitted;
        let mut on_fit = None;
        match (subject, fit) {
            (Subject::Hull, Some(fit)) if fit.fit().ship.type_id == type_id => {
                place = Place::Hull;
                on_fit = Some(&fit.calculation.ship);
            }
            (Subject::Item(at), Some(fit)) => {
                if let Some(item) = fit.fit().items.get(at) {
                    let result = fit.calculation.items.get(at);
                    if item.type_id == type_id {
                        place = Place::Fitted(item.slot);
                        on_fit = result;
                        mutated_from = item.mutation.as_ref().map(|mutation| mutation.base);
                        listed = mutated_from.unwrap_or(type_id);
                    } else if item.charge.as_ref().is_some_and(|charge| charge.type_id == type_id) {
                        place = Place::Loaded(item.slot);
                        on_fit = result.and_then(|result| result.charge.as_deref());
                    }
                }
            }
            _ => {}
        }

        let own = self.sde.get_type(listed).and_then(|found| found.dogma_attributes());
        let attributes = own
            .into_iter()
            .flatten()
            .filter_map(|one| {
                let id = one.attribute_id();
                let attribute = self.sde.get_dogma_attribute(id).filter(|attribute| attribute.published())?;
                let name = attribute.display_name()?.to_owned();
                let base = f64::from(one.value());
                let value = on_fit.and_then(|result| result.attributes.get(&id)).map_or(base, |found| found.value);
                let text = self.format_attribute(id, value);
                let better =
                    (text != self.format_attribute(id, base)).then(|| (value > base) == attribute.high_is_good());
                Some(InfoAttribute { id, name, text, better })
            })
            .collect();
        Info { mutated_from, place, attributes }
    }

    /// A type and its published variations, by the name of their meta group, in the order EVE lists them.
    pub fn variations(&self, type_id: i32) -> Vec<(String, Vec<i32>)> {
        let Some(found) = self.sde.get_type(type_id) else { return Vec::new() };
        let parent = match found.variation_parent_type_id() {
            0 => type_id,
            parent => parent,
        };
        let mut types: Vec<_> = self
            .sde
            .types()
            .filter(|one| one.id() == parent || one.variation_parent_type_id() == parent)
            .filter(|one| one.published() || one.id() == type_id)
            .collect();
        types.sort_by_cached_key(|one| (self.meta(one.id()), sort_key(one.name())));

        let mut groups: Vec<(i32, Vec<i32>)> = Vec::new();
        for one in types {
            match groups.iter_mut().find(|(group, _)| *group == one.meta_group_id()) {
                Some((_, types)) => types.push(one.id()),
                None => groups.push((one.meta_group_id(), vec![one.id()])),
            }
        }
        let names = self.sde.root().meta_groups();
        let name = |id| names.and_then(|names| names.iter().find(|group| group.id() == id)?.name().into());
        groups.into_iter().map(|(id, types)| (name(id).unwrap_or("Other").to_owned(), types)).collect()
    }
}

impl Simulation {
    /// Swaps a fitted module, implant or booster for another type that goes in its slot, keeping its state, and its
    /// charge when the new one takes it.
    pub fn with_swapped(&self, at: usize, type_id: i32) -> Option<Fit> {
        let before = self.fit().items.get(at)?;
        let swappable = matches!(
            before.slot,
            Slot::High(_)
                | Slot::Medium(_)
                | Slot::Low(_)
                | Slot::Rig(_)
                | Slot::Service(_)
                | Slot::Implant(_)
                | Slot::Booster(_)
        );
        if before.type_id == type_id || !swappable {
            return None;
        }
        let mut fit = self.with_type(type_id, Some(before.slot))?;
        let item = fit.items.get_mut(at)?;
        item.state = before.state;
        let kept = before.charge.as_ref().filter(|charge| self.game().accepts_charge(type_id, charge.type_id));
        if let Some(charge) = kept {
            item.charge = Some(charge.clone());
        }
        Some(fit)
    }
}
