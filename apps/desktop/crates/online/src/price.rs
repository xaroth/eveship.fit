use std::collections::{BTreeSet, HashMap};

use esf_dogma_engine::{Fit, Slot};

/// One type in a fit's price, with how many of it the fit has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceItem {
    pub type_id: i32,
    pub quantity: u32,
    /// In ISK, for one.
    pub price: Option<f64>,
}

impl PriceItem {
    fn total(&self) -> f64 {
        self.price.unwrap_or(0.0) * f64::from(self.quantity)
    }
}

/// How a preview would change the price; cheaper is better.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Better,
    Worse,
}

/// What a fit costs: its ship, items, and the charges filling its modules.
#[derive(Debug, PartialEq)]
pub struct FitPrice {
    /// In ISK.
    pub value: f64,
    pub change: Option<Change>,
    /// What `value` adds up, one entry per type; most expensive first, unpriced last.
    pub items: Vec<PriceItem>,
    /// The types to ask zKillboard for, in order.
    pub unpriced: Vec<i32>,
}

/// The price of the `shown` fit, and how it differs from the `current` one.
///
/// A type costs what ESI's `market` says, else what `zkillboard` says; that gives nothing for a type not asked
/// for yet, such as [`ZKillboard::cached`](crate::ZKillboard::cached). `charges_per_load` gets a module and a charge.
pub fn fit_price(
    shown: &Fit,
    current: &Fit,
    charges_per_load: impl Fn(i32, i32) -> u32,
    market: &HashMap<i32, f64>,
    zkillboard: impl Fn(i32) -> Option<Option<f64>>,
) -> FitPrice {
    let mut unpriced = BTreeSet::new();
    let mut price_of = |type_id| {
        market.get(&type_id).copied().or_else(|| {
            zkillboard(type_id).unwrap_or_else(|| {
                unpriced.insert(type_id);
                None
            })
        })
    };
    let total = |items: &[PriceItem]| items.iter().map(PriceItem::total).sum::<f64>();

    let before = price_items(current, &charges_per_load, &mut price_of);
    let items = price_items(shown, &charges_per_load, &mut price_of);
    let (value, before_value) = (total(&items), total(&before));
    // A change that rests on a price still to come says nothing.
    let guessed = items
        .iter()
        .any(|item| unpriced.contains(&item.type_id) && !before.iter().any(|known| known.type_id == item.type_id));
    let change = (!guessed && value != before_value).then_some(if value < before_value {
        Change::Better
    } else {
        Change::Worse
    });

    FitPrice { value, change, items, unpriced: unpriced.into_iter().collect() }
}

fn price_items(
    fit: &Fit,
    charges_per_load: impl Fn(i32, i32) -> u32,
    mut price: impl FnMut(i32) -> Option<f64>,
) -> Vec<PriceItem> {
    let mut quantities = vec![(fit.ship.type_id, 1)];
    let mut add = |type_id, quantity| {
        if quantity == 0 {
            return;
        }
        match quantities.iter_mut().find(|(listed, _)| *listed == type_id) {
            Some((_, listed)) => *listed += quantity,
            None => quantities.push((type_id, quantity)),
        }
    };

    for item in &fit.items {
        if matches!(item.slot, Slot::Implant(_) | Slot::Booster(_)) {
            continue;
        }
        add(item.mutation.as_ref().map_or(item.type_id, |mutation| mutation.base), item.quantity);
        if let Some(charge) = &item.charge {
            add(charge.type_id, charges_per_load(item.type_id, charge.type_id));
        }
    }

    let mut items: Vec<PriceItem> = quantities
        .into_iter()
        .map(|(type_id, quantity)| PriceItem { type_id, quantity, price: price(type_id) })
        .collect();
    let rank = |item: &PriceItem| if item.price.is_some() { item.total() } else { -1.0 };
    items.sort_by(|a, b| rank(b).total_cmp(&rank(a)));
    items
}

#[cfg(test)]
mod tests {
    use esf_dogma_engine::{Charge, FitItem, Mutation, State};
    use serde_json::json;

    use super::*;

    const SHIP: i32 = 1;
    const LAUNCHER: i32 = 2;
    const MISSILE: i32 = 3;
    const DRONE: i32 = 4;

    fn fit(items: serde_json::Value) -> Fit {
        serde_json::from_value(json!({ "ship": { "type_id": SHIP }, "items": items })).unwrap()
    }

    fn item(type_id: i32, slot: Slot, quantity: u32) -> FitItem {
        let mut item: FitItem = serde_json::from_value(json!({
            "type_id": type_id, "slot": { "type": "cargo" }, "state": "active",
        }))
        .unwrap();
        (item.slot, item.quantity, item.state) = (slot, quantity, State::Active);
        item
    }

    fn price(fit: &Fit, market: &[(i32, f64)]) -> FitPrice {
        let market = market.iter().copied().collect();
        fit_price(fit, fit, |_, _| 30, &market, |_| None)
    }

    #[test]
    fn adds_up_the_types_most_expensive_first() {
        let mut caracal = fit(json!([]));
        for index in 0..2 {
            let mut launcher = item(LAUNCHER, Slot::High(index), 1);
            launcher.charge = Some(Charge { type_id: MISSILE });
            caracal.items.push(launcher);
        }
        caracal.items.push(item(DRONE, Slot::DroneBay, 5));

        let priced = price(&caracal, &[(SHIP, 10_000_000.0), (LAUNCHER, 100_000.0), (MISSILE, 1_000.0)]);
        let items: Vec<_> = priced.items.iter().map(|item| (item.type_id, item.quantity, item.price)).collect();
        assert_eq!(
            items,
            [
                (SHIP, 1, Some(10_000_000.0)),
                (LAUNCHER, 2, Some(100_000.0)),
                (MISSILE, 60, Some(1_000.0)),
                (DRONE, 5, None),
            ]
        );
        assert_eq!(priced.value, 10_260_000.0);
        assert_eq!(priced.unpriced, [DRONE]);
    }

    #[test]
    fn counts_the_base_of_a_mutated_item_and_no_implants_or_boosters() {
        let mut mutated = item(52227, Slot::Low(0), 1);
        mutated.mutation = Some(serde_json::from_value::<Mutation>(json!({ "base": 7, "attributes": {} })).unwrap());
        let mut caracal = fit(json!([]));
        caracal.items = vec![mutated, item(8, Slot::Implant(0), 1), item(9, Slot::Booster(0), 1)];

        let priced = price(&caracal, &[(SHIP, 10.0), (7, 1.0), (8, 100.0), (9, 100.0), (52227, 100.0)]);
        assert_eq!(priced.value, 11.0);
        assert!(priced.unpriced.is_empty());
    }

    #[test]
    fn asks_zkillboard_for_what_the_market_lacks() {
        let empty = fit(json!([]));
        let priced = fit_price(&empty, &empty, |_, _| 0, &HashMap::new(), |_| Some(Some(5.0)));
        assert_eq!((priced.value, priced.unpriced), (5.0, vec![]));
        // One zKillboard has no price for is not asked for again.
        let priced = fit_price(&empty, &empty, |_, _| 0, &HashMap::new(), |_| Some(None));
        assert_eq!((priced.value, priced.unpriced), (0.0, vec![]));
    }

    #[test]
    fn tells_how_a_preview_changes_the_price() {
        let bare = fit(json!([]));
        let mut armed = fit(json!([]));
        armed.items.push(item(DRONE, Slot::DroneBay, 1));
        let change = |shown, current, market: &[(i32, f64)]| {
            let market = market.iter().copied().collect();
            fit_price(shown, current, |_, _| 0, &market, |_| None).change
        };
        let market = [(SHIP, 10.0), (DRONE, 1.0)];

        assert_eq!(change(&armed, &bare, &market), Some(Change::Worse));
        assert_eq!(change(&bare, &armed, &market), Some(Change::Better));
        assert_eq!(change(&bare, &bare, &market), None);
        assert_eq!(change(&armed, &bare, &[(SHIP, 10.0)]), None);
    }
}
