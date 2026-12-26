//! Replays `replay.jsonl`, which `../../../replay` makes with `packages/fitting`, and compares fit and numbers after
//! every step. Downloads the SDE it was made with the first time.

use std::path::Path;
use std::sync::Arc;

use fitting::{FighterKind, Fit, Game, MutationRoll, Rack, Simulation, Slot, State, Usage, is_same};
use serde::Deserialize;
use serde_json::{Value, json};

const REPLAY: &str = include_str!("replay.jsonl");

#[derive(Deserialize)]
struct Versions {
    sde: String,
    engine: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Record {
    Case { case: String, eft: String, state: Value },
    Step { edit: Edit, changed: bool, state: Value },
}

#[derive(Deserialize)]
struct Roll {
    base: i32,
    mutaplasmid: i32,
    attributes: std::collections::BTreeMap<String, f64>,
}

impl Roll {
    fn get(&self) -> MutationRoll {
        let attributes = self.attributes.iter().map(|(id, &value)| (id.parse().unwrap(), value)).collect();
        MutationRoll { base: self.base, mutaplasmid: self.mutaplasmid, attributes }
    }
}

#[derive(Debug, Deserialize)]
struct Bay {
    r#type: String,
}

impl Bay {
    fn slot(&self) -> Slot {
        match self.r#type.as_str() {
            "cargo" => Slot::Cargo,
            "drone_bay" => Slot::DroneBay,
            "fighter_bay" => Slot::FighterBay,
            other => panic!("{other} is not a bay"),
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Edit {
    Fit { type_id: i32, target: Option<Slot> },
    FitFrom { bay: Bay, type_id: i32, target: Option<Slot> },
    FitBayItem { at: usize, target: Option<Slot>, keep: bool },
    CopyToBay { slot: Slot, bay: Bay },
    Move { from: Slot, to: Slot, copy: bool },
    SetState { slot: Slot, state: State },
    UnloadCharge { slot: Slot },
    Remove { slot: Slot },
    UnfitToCargo { slot: Slot },
    Unload { tube: u8 },
    SquadronSize { tube: u8, quantity: u32 },
    ItemQuantity { at: usize, quantity: u32 },
    Strip { keep: bool },
    EmptyBay { bay: Bay },
    RemoveRow { bay: Bay, type_id: i32 },
    Quantity { bay: Bay, type_id: i32, quantity: u32 },
    ActiveDrones { type_id: i32, count: u32 },
    SetName { name: String },
    SetMode { mode: i32 },
    Swap { at: usize, type_id: i32 },
    Mutate { at: usize, roll: Option<Roll> },
    MutateBayItem { at: usize, roll: Option<Roll> },
    FitMutated { roll: Roll, target: Option<Slot> },
    MutateDrones { refs: Vec<usize>, roll: Option<Roll> },
    MutatedDrones { base: i32, rolls: Vec<Roll> },
    ActiveMutatedDrones { base: i32, count: usize },
    MutatedDroneQuantity { base: i32, count: usize },
}

impl Edit {
    fn apply(&self, on: &Simulation) -> Option<Fit> {
        match self {
            &Self::Fit { type_id, target } => on.with_type(type_id, target),
            Self::FitFrom { bay, type_id, target } => on.with_type_from(bay.slot(), *type_id, *target),
            &Self::FitBayItem { at, target, keep } => on.with_bay_item(at, target, keep),
            Self::CopyToBay { slot, bay } => on.with_copied_to_bay(*slot, bay.slot()),
            &Self::Move { from, to, copy } => on.with_moved(from, to, copy),
            &Self::SetState { slot, state } => on.with_state(slot, state),
            &Self::UnloadCharge { slot } => on.without_charge(slot),
            &Self::Remove { slot } => on.without(slot),
            &Self::UnfitToCargo { slot } => on.with_unfit_to_cargo(slot),
            &Self::Unload { tube } => on.with_unloaded(tube),
            &Self::SquadronSize { tube, quantity } => on.with_squadron_size(tube, quantity),
            &Self::ItemQuantity { at, quantity } => on.with_item_quantity(at, quantity),
            &Self::Strip { keep } => on.with_stripped(keep),
            Self::EmptyBay { bay } => on.with_empty_bay(bay.slot()),
            Self::RemoveRow { bay, type_id } => on.without_in_bay(bay.slot(), *type_id),
            Self::Quantity { bay, type_id, quantity } => on.with_quantity(bay.slot(), *type_id, *quantity),
            &Self::ActiveDrones { type_id, count } => on.with_active_drones(type_id, count),
            Self::SetName { name } => Some(on.with_name(name)),
            &Self::SetMode { mode } => Some(on.with_mode(mode)),
            &Self::Swap { at, type_id } => on.with_swapped(at, type_id),
            Self::Mutate { at, roll } => on.with_mutation(*at, roll.as_ref().map(Roll::get).as_ref()),
            Self::MutateBayItem { at, roll } => {
                on.with_bay_item_mutation(*at, roll.as_ref().map(Roll::get).as_ref()).map(|(fit, _)| fit)
            }
            Self::FitMutated { roll, target } => on.with_mutated(&roll.get(), *target).map(|(fit, _)| fit),
            Self::MutateDrones { refs, roll } => on.with_drones_mutation(refs, roll.as_ref().map(Roll::get).as_ref()),
            Self::MutatedDrones { base, rolls } => {
                on.with_mutated_drones(*base, &rolls.iter().map(Roll::get).collect::<Vec<_>>())
            }
            &Self::ActiveMutatedDrones { base, count } => on.with_active_mutated_drones(base, count),
            &Self::MutatedDroneQuantity { base, count } => on.with_mutated_drone_quantity(base, count),
        }
    }
}

/// The numbers of `expected`, as this side calculates them.
fn state(simulation: &Simulation, expected: &Value) -> Value {
    let names = expected["ship"].as_object().unwrap().keys();
    let ship = names.map(|name| (name.clone(), json!(simulation.ship(name)))).collect::<serde_json::Map<_, _>>();
    let usage = |Usage { used, total }| json!([used, total]);
    let racks = [
        ("high", Rack::High),
        ("medium", Rack::Medium),
        ("low", Rack::Low),
        ("rig", Rack::Rig),
        ("subsystem", Rack::Subsystem),
        ("service", Rack::Service),
    ];
    let slots = racks.map(|(name, rack)| (name.to_owned(), json!(simulation.slots(rack))));
    let states: Vec<_> = simulation
        .fit()
        .items
        .iter()
        .map(|item| match item.slot {
            Slot::Cargo | Slot::DroneBay | Slot::FighterBay => None,
            slot => simulation.content(slot).map(|content| json!([content.state, content.max_state])),
        })
        .collect();
    let violations = simulation.violations();
    json!({
        "ship": ship,
        "slots": slots.into_iter().collect::<serde_json::Map<_, _>>(),
        "usage": {
            "turrets": usage(simulation.turrets()),
            "launchers": usage(simulation.launchers()),
            "cargo": usage(simulation.cargo()),
            "drone_bay": usage(simulation.drone_bay()),
            "fighter_bay": usage(simulation.fighter_bay()),
            "light": usage(simulation.tubes_of(FighterKind::Light)),
            "support": usage(simulation.tubes_of(FighterKind::Support)),
            "heavy": usage(simulation.tubes_of(FighterKind::Heavy)),
        },
        "tubes": simulation.tubes(),
        "fuel": simulation.fuel(),
        "violations": violations.errors.len() + violations.notices.len() + violations.skills.len(),
        "states": states,
    })
}

/// Where two states differ; numbers may be off by what floating point does.
fn differences(path: &str, website: &Value, desktop: &Value, found: &mut Vec<String>) {
    let same = match (website, desktop) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-9 * a.abs().max(1.0)
        }
        (Value::Object(a), Value::Object(b)) if a.len() == b.len() => {
            for (key, one) in a {
                differences(&format!("{path}.{key}"), one, &b[key], found);
            }
            true
        }
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            for (index, (one, other)) in a.iter().zip(b).enumerate() {
                differences(&format!("{path}.{index}"), one, other, found);
            }
            true
        }
        (a, b) => a == b,
    };
    if !same {
        found.push(format!("{path}: website {website}, desktop {desktop}"));
    }
}

fn compare(simulation: &Simulation, mut website: Value) -> Vec<String> {
    let fit = website.as_object_mut().unwrap().remove("fit").unwrap();
    // Through `Fit`, so that both leave out the same defaults.
    let written = |fit: &Fit| serde_json::to_value(fit).unwrap();
    let fit = written(&serde_json::from_value(fit).unwrap());
    let mut found = Vec::new();
    differences("fit", &fit, &written(simulation.fit()), &mut found);
    differences("state", &website, &state(simulation, &website), &mut found);
    found
}

fn game(versions: &Versions) -> Arc<Game> {
    let lock = include_str!("../../../Cargo.lock");
    let engine = format!("name = \"esf-dogma-engine\"\nversion = \"{}\"", versions.engine);
    assert!(
        lock.contains(&engine),
        "replay.jsonl is of dogma engine {}, Cargo.lock has another; see docs/desktop.md to make it again",
        versions.engine
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data/replay");
    let (sde, names) = assets::pinned_sde(&dir, &versions.sde)
        .unwrap_or_else(|error| panic!("replay.jsonl is of SDE {}, which is not to be had: {error:#}", versions.sde));
    Arc::new(Game::new(sde, names).unwrap())
}

#[test]
fn does_what_the_website_does() {
    let mut lines = REPLAY.lines();
    let versions: Versions = serde_json::from_str(lines.next().unwrap()).unwrap();
    let game = game(&versions);
    let skills = Arc::new(game.all_skills());

    let mut failures = Vec::new();
    let mut current: Option<(String, usize, Simulation)> = None;
    for line in lines {
        match serde_json::from_str(line).unwrap_or_else(|error| {
            let value: Value = serde_json::from_str(line).unwrap();
            panic!("{error}: {:?} {}", serde_json::from_value::<Edit>(value["edit"].clone()).err(), value["edit"])
        }) {
            Record::Case { case, eft, state } => {
                let fit = game.import(&eft, game.all_skills()).unwrap();
                let simulation = Simulation::new(game.clone(), fit, skills.clone());
                failures.extend(compare(&simulation, state).into_iter().map(|one| format!("{case}, import: {one}")));
                current = Some((case, 0, simulation));
            }
            Record::Step { edit, changed, state } => {
                let (case, step, simulation) = current.as_mut().unwrap();
                *step += 1;
                // The same fit again is not an edit, as in the history.
                let next = edit.apply(simulation).map(|fit| simulation.of(fit));
                let next = next.filter(|next| !is_same(next.fit(), simulation.fit()));
                let mut found = compare(next.as_ref().unwrap_or(simulation), state.clone());
                if next.is_some() != changed {
                    found.insert(0, format!("changes the fit: website {changed}, desktop {}", !changed));
                }
                if !found.is_empty() {
                    failures.extend(found.into_iter().map(|one| format!("{case}, step {step}: {one}")));
                    // Carry on from what the website has, to find more than the first difference.
                    *simulation = simulation.of(serde_json::from_value(state["fit"].clone()).unwrap());
                } else if let Some(next) = next {
                    *simulation = next;
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences, with SDE {} and dogma engine {}:\n{}",
        failures.len(),
        versions.sde,
        versions.engine,
        failures.join("\n")
    );
}
