//! The mutation tests of the website, against the same SDE.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use fitting::{Fit, Game, MutationRoll, RollKind, Simulation, Slot, State, empty_fit, is_same, parse_item_link};

fn game() -> Arc<Game> {
    static GAME: OnceLock<Arc<Game>> = OnceLock::new();
    GAME.get_or_init(open).clone()
}

fn open() -> Arc<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let assets = assets::Assets::load(&dir).unwrap();
    Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
}

/// The type ID by exact English name.
fn id(name: &str) -> i32 {
    // The text parser is the only public lookup by name.
    let game = game();
    let fit = game.import(&format!("[Rifter, id]\n\n\n\n\n\n{name} x1"), game.all_skills()).unwrap();
    fit.items[0].type_id
}

fn attribute(name: &str) -> i32 {
    let game = game();
    let text = format!("Large Shield Extender II\nGravid Large Shield Extender Mutaplasmid\n{name} 1");
    let base = game.parse_mutation_text("Large Shield Extender II\nGravid Large Shield Extender Mutaplasmid").unwrap();
    let with = game.parse_mutation_text(&text).unwrap();
    *with.attributes.iter().find(|(id, value)| base.attributes[id] != **value).unwrap().0
}

fn simulate(fit: Fit) -> Simulation {
    let game = game();
    let skills = Arc::new(game.all_skills());
    Simulation::new(game, fit, skills)
}

fn hull(ship: &str) -> Simulation {
    simulate(empty_fit(id(ship)))
}

fn edit(simulation: &Simulation, change: impl FnOnce(&Simulation) -> Option<Fit>) -> Simulation {
    simulation.of(change(simulation).unwrap())
}

const EXTENDER: &str = "Large Shield Extender II";
const GRAVID: &str = "Gravid Large Shield Extender Mutaplasmid";

fn roll(kind: RollKind) -> MutationRoll {
    game().roll_mutation(id(EXTENDER), id(GRAVID), kind)
}

fn drake() -> Simulation {
    edit(&hull("Drake"), |fit| fit.with_type(id(EXTENDER), None))
}

fn shield(simulation: &Simulation) -> f64 {
    simulation.ship("shieldCapacity").unwrap()
}

#[test]
fn ranges_a_mutaplasmid_around_the_base() {
    let game = game();
    let ranges = game.mutation_ranges(id(EXTENDER), id(GRAVID));
    let range = ranges.iter().find(|range| range.attribute_id == attribute("capacityBonus")).unwrap();
    assert_eq!((range.base, range.high_is_good), (2600.0, true));
    assert!((range.min - 2340.0).abs() < 0.01 && (range.max - 3120.0).abs() < 0.01);

    let (best, worst) = (roll(RollKind::Best), roll(RollKind::Worst));
    assert!(best.attributes[&attribute("capacityBonus")] > worst.attributes[&attribute("capacityBonus")]);
    assert!(best.attributes[&attribute("cpu")] < worst.attributes[&attribute("cpu")]);
    let random = roll(RollKind::Random);
    assert!(game.roll_fits(&random));
    assert_eq!(random.attributes.len(), ranges.len());
    assert_ne!(random, roll(RollKind::Random));
}

#[test]
fn mutates_and_turns_back_a_module() {
    let plain = drake();
    let base = attribute("cpu");
    let mut partial = roll(RollKind::Base);
    partial.attributes = [(attribute("capacityBonus"), 3000.0)].into();

    let mutated = edit(&plain, |fit| fit.with_mutation(0, Some(&partial)));
    let item = &mutated.fit().items[0];
    assert_eq!(item.type_id, id("Large Abyssal Shield Extender"));
    let mutation = item.mutation.as_ref().unwrap();
    assert_eq!(mutation.base, id(EXTENDER));
    assert_eq!(mutation.attributes[&base], roll(RollKind::Base).attributes[&base]);
    assert!((shield(&mutated) - shield(&plain) - 500.0).abs() < 1.0);
    assert!(mutated.with_mutation(0, Some(&partial)).is_none());

    let back = edit(&mutated, |fit| fit.with_mutation(0, None));
    assert!(is_same(back.fit(), plain.fit()));
}

#[test]
fn ignores_a_roll_of_something_else() {
    let game = game();
    let fit = drake();
    let other = game.roll_mutation(id("Large Shield Extender I"), id(GRAVID), RollKind::Best);
    assert!(fit.with_mutation(0, Some(&other)).is_none());
    let wrong = MutationRoll { base: id("Damage Control II"), mutaplasmid: id(GRAVID), attributes: [].into() };
    assert!(fit.with_mutation(0, Some(&wrong)).is_none());
}

#[test]
fn a_roll_survives_links_and_text() {
    let game = game();
    let best = edit(&drake(), |fit| fit.with_mutation(0, Some(&roll(RollKind::Best))));
    for text in [game.to_link(best.fit()).unwrap(), game.to_esf(best.fit()).unwrap()] {
        let loaded = simulate(game.import(&text, game.all_skills()).unwrap());
        assert!((shield(&loaded) - shield(&best)).abs() < 0.01);
    }
}

#[test]
fn fits_mutated_in_one_go() {
    let empty = hull("Drake");
    let (fit, at) = empty.with_mutated(&roll(RollKind::Best), None).unwrap();
    assert_eq!(fit.items[at].type_id, id("Large Abyssal Shield Extender"));
    let slot = fit.items[at].slot;
    let onto_plain = drake().with_mutated(&roll(RollKind::Best), Some(slot)).unwrap().0;
    assert!(is_same(&fit, &onto_plain));
    let wrong = MutationRoll { mutaplasmid: id("Rifter"), ..roll(RollKind::Best) };
    assert!(empty.with_mutated(&wrong, None).is_none());
}

#[test]
fn knows_what_can_be_mutated() {
    let game = game();
    assert!(game.can_mutate(id(EXTENDER)));
    assert!(game.can_mutate(id("Hobgoblin II")));
    assert!(!game.can_mutate(id("200mm AutoCannon II")));

    let mutaplasmids = game.mutaplasmids_of(id(EXTENDER));
    let names: Vec<_> = mutaplasmids.iter().map(|&one| game.type_name(one).unwrap()).collect();
    assert_eq!(names[0], "Decayed Large Shield Extender Mutaplasmid");
    assert_eq!(*names.last().unwrap(), "Glorified Unstable Large Shield Extender Mutaplasmid");
}

#[test]
fn finds_the_narrowest_mutaplasmid_of_a_roll() {
    let game = game();
    let roll_of = |kind| {
        let fit = edit(&drake(), |fit| fit.with_mutation(0, Some(&roll(kind))));
        game.mutation_roll_of(&fit.fit().items[0]).unwrap()
    };
    assert_eq!(roll_of(RollKind::Base).mutaplasmid, id("Decayed Large Shield Extender Mutaplasmid"));
    let best = roll_of(RollKind::Best);
    assert_eq!(best.mutaplasmid, id(GRAVID));
    assert!((best.attributes[&attribute("capacityBonus")] - 3120.0).abs() < 0.01);
    assert!(game.mutation_roll_of(&drake().fit().items[0]).is_none());

    let decayed = game.with_mutaplasmid(&best, id("Decayed Large Shield Extender Mutaplasmid"));
    assert!(game.roll_fits(&decayed) && !game.roll_fits(&MutationRoll { mutaplasmid: decayed.mutaplasmid, ..best }));
}

#[test]
fn reads_item_links() {
    let link = "<url=showinfo:47808//1043219876543>Large Abyssal Shield Extender</url>";
    for text in [link, "47808 1043219876543", "47808/1043219876543"] {
        assert_eq!(parse_item_link(text), Some((47808, 1043219876543)));
    }
    for text in ["[Drake, Shield]", "47808", "587:2"] {
        assert_eq!(parse_item_link(text), None);
    }
}

#[test]
fn reads_what_pyfa_copies() {
    let game = game();
    let sink = "Entropic Radiation Sink II\nGravid Entropic Radiation Sink Mutaplasmid\ncpu 27.876000337600708, \
                damageMultiplier 1.1440403131908177, speedMultiplier 0.9305765089869499, \
                dpsIncreaseTurrets 1.2293887736713343";
    let read = game.parse_mutation_text(sink).unwrap();
    assert_eq!(read.base, id("Entropic Radiation Sink II"));
    assert_eq!(read.mutaplasmid, id("Gravid Entropic Radiation Sink Mutaplasmid"));
    let mut values: Vec<f64> = read.attributes.values().copied().collect();
    values.sort_by(f64::total_cmp);
    assert_eq!(values, [0.9305765089869499, 1.1440403131908177, 27.876000337600708]);

    let section = format!("[1] {EXTENDER}\n  {GRAVID}\n  cpu 40");
    let read = game.parse_mutation_text(&section).unwrap();
    assert_eq!(read.attributes[&attribute("cpu")], 40.0);
    assert_eq!(read.attributes[&attribute("capacityBonus")], 2600.0);

    assert_eq!(game.parse_mutation_text(EXTENDER), None);
    assert_eq!(game.parse_mutation_text(&format!("{EXTENDER}\nRifter")), None);
}

#[test]
fn mutates_an_item_in_the_cargo() {
    let extender = id(EXTENDER);
    let mut fit = hull("Drake");
    for _ in 0..2 {
        fit = edit(&fit, |fit| fit.with_type(extender, Some(Slot::Cargo)));
    }
    let (mutated, at) = fit.with_bay_item_mutation(0, Some(&roll(RollKind::Best))).unwrap();
    assert_eq!(at, 1);
    assert_eq!(mutated.items.iter().map(|item| item.quantity).collect::<Vec<_>>(), [1, 1]);

    let (back, at) = fit.of(mutated).with_bay_item_mutation(1, None).unwrap();
    assert_eq!(at, 0);
    assert!(is_same(&back, fit.fit()));
    assert!(fit.with_bay_item_mutation(0, None).is_none());
}

const HOBGOBLIN: &str = "Hobgoblin II";
const FIREPOWER: &str = "Exigent Light Drone Firepower Mutaplasmid";

fn drone(kind: RollKind) -> MutationRoll {
    game().roll_mutation(id(HOBGOBLIN), id(FIREPOWER), kind)
}

fn vexor(count: usize) -> Simulation {
    let mut fit = hull("Vexor");
    for _ in 0..count {
        fit = edit(&fit, |fit| fit.with_type(id(HOBGOBLIN), None));
    }
    fit
}

fn mutated(count: usize) -> Simulation {
    edit(&vexor(count), |fit| fit.with_drones_mutation(&[0], Some(&drone(RollKind::Base))))
}

fn rolls(simulation: &Simulation) -> Vec<MutationRoll> {
    game().mutated_drones(simulation.fit(), id(HOBGOBLIN)).unwrap().rolls
}

fn set(simulation: &Simulation, kinds: &[RollKind]) -> Simulation {
    let new: Vec<_> = kinds.iter().map(|&kind| drone(kind)).collect();
    edit(simulation, |fit| fit.with_mutated_drones(id(HOBGOBLIN), &new))
}

fn bay(simulation: &Simulation) -> Vec<(u32, State)> {
    simulation.fit().items.iter().map(|item| (item.quantity, item.state)).collect()
}

use RollKind::{Base, Best, Worst};

#[test]
fn gives_every_drone_its_own_roll() {
    let fit = mutated(3);
    assert_eq!(rolls(&fit).len(), 3);
    let split = set(&fit, &[Base, Best, Base]);
    assert_eq!(bay(&split), [(1, State::Active); 3]);
    assert_eq!(rolls(&split)[0], rolls(&fit)[0]);
    assert!(split.with_mutated_drones(id(HOBGOBLIN), &rolls(&split)).is_none());

    let stacked = set(&split, &[Best, Best, Best]);
    assert_eq!(bay(&stacked), [(3, State::Active)]);

    let damage = |kind| set(&mutated(1), &[kind]).ship("damagePerSecondWithoutReload").unwrap();
    assert!(damage(Best) > damage(Worst));
}

#[test]
fn launches_mutated_drones_in_order() {
    let fit = set(&mutated(3), &[Best, Worst, Worst]);
    let one = edit(&fit, |fit| fit.with_active_mutated_drones(id(HOBGOBLIN), 1));
    assert_eq!(rolls(&one), rolls(&fit));
    assert_eq!(bay(&one), [(1, State::Active), (2, State::Offline)]);
}

#[test]
fn copies_the_last_roll_for_new_drones() {
    let fit = set(&mutated(2), &[Best, Worst]);
    let four = edit(&fit, |fit| fit.with_mutated_drone_quantity(id(HOBGOBLIN), 4));
    assert_eq!(rolls(&four).len(), 4);
    assert_eq!(rolls(&four)[3], rolls(&four)[1]);
    let one = edit(&four, |fit| fit.with_mutated_drone_quantity(id(HOBGOBLIN), 1));
    assert_eq!(rolls(&one), rolls(&fit)[..1]);

    let idle = edit(&set(&mutated(3), &[Best, Worst, Base]), |fit| fit.with_active_mutated_drones(id(HOBGOBLIN), 1));
    let grown = edit(&idle, |fit| fit.with_mutated_drone_quantity(id(HOBGOBLIN), 4));
    assert_eq!(game().mutated_drones(grown.fit(), id(HOBGOBLIN)).unwrap().active, 2);
    assert_eq!(rolls(&grown)[1], rolls(&idle)[2]);
    assert_eq!(rolls(&grown)[2], rolls(&idle)[1]);
}

#[test]
fn keeps_a_mutaplasmid_that_can_roll_each_drone() {
    let durability = id("Exigent Light Drone Durability Mutaplasmid");
    let new = [drone(Best), game().roll_mutation(id(HOBGOBLIN), durability, Best)];
    let fit = edit(&mutated(2), |fit| fit.with_mutated_drones(id(HOBGOBLIN), &new));
    let found: Vec<_> = rolls(&fit).iter().map(|roll| roll.mutaplasmid).collect();
    assert_eq!(found, [id(FIREPOWER), durability]);
}

#[test]
fn adds_mutated_drones_next_to_plain_ones() {
    assert!(hull("Rifter").with_mutated(&drone(Best), None).is_none());

    let (fit, at) = vexor(2).with_mutated(&drone(Best), None).unwrap();
    assert_eq!(at, 1);
    assert_eq!((fit.items[0].type_id, fit.items[0].quantity), (id(HOBGOBLIN), 2));

    // Equal rolls in two stacks stay as they are.
    let twice = edit(&hull("Vexor"), |fit| fit.with_mutated(&drone(Best), None).map(|(fit, _)| fit));
    let twice = edit(&twice, |fit| fit.with_mutated(&drone(Best), None).map(|(fit, _)| fit));
    assert!(twice.with_mutated_drones(id(HOBGOBLIN), &rolls(&twice)).is_none());
}

#[test]
fn turns_mutated_drones_back() {
    let fit = set(&mutated(2), &[Best, Worst]);
    let refs = game().mutated_drones(fit.fit(), id(HOBGOBLIN)).unwrap().refs;
    let plain = edit(&fit, |fit| fit.with_drones_mutation(&refs, None));
    assert!(plain.fit().items.iter().all(|item| item.type_id == id(HOBGOBLIN) && item.mutation.is_none()));
}

#[test]
fn different_rolls_survive_links_and_text() {
    let game = game();
    let fit = set(&mutated(3), &[Best, Best, Worst]);
    for text in [game.to_link(fit.fit()).unwrap(), game.to_esf(fit.fit()).unwrap()] {
        let loaded = simulate(game.import(&text, game.all_skills()).unwrap());
        assert_eq!(loaded.fit().items.iter().map(|item| item.quantity).collect::<Vec<_>>(), [2, 1]);
        for (read, written) in rolls(&loaded).iter().zip(rolls(&fit)) {
            assert_eq!(read.attributes.len(), written.attributes.len());
            for (id, value) in &read.attributes {
                assert!((value - written.attributes[id]).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn keeps_mutated_drones_apart_from_plain_ones() {
    let hobgoblin = id(HOBGOBLIN);
    let (fit, _) = vexor(2).with_mutated(&drone(Best), None).unwrap();
    let fit = simulate(fit);
    let rows: Vec<_> = fit.stacks(Slot::DroneBay).iter().map(|row| (row.quantity, row.mutated_from)).collect();
    assert_eq!(rows, [(2, None), (1, Some(hobgoblin))]);
    assert_eq!(fit.stacks(Slot::DroneBay)[1].room, fit.stacks(Slot::DroneBay)[0].room);

    assert!(fit.with_quantity(Slot::DroneBay, fit.stacks(Slot::DroneBay)[1].type_id, 3).is_none());
    let more = edit(&fit, |fit| fit.with_quantity(Slot::DroneBay, hobgoblin, 3));
    assert_eq!(rolls(&more).len(), 1);
    let off = edit(&more, |fit| fit.with_active_drones(hobgoblin, 0));
    assert_eq!(game().mutated_drones(off.fit(), hobgoblin).unwrap().active, 1);
    let removed = edit(&off, |fit| fit.without_in_bay(Slot::DroneBay, hobgoblin));
    assert_eq!(rolls(&removed), rolls(&fit));
}

#[test]
fn moves_a_mutated_item_out_of_a_bay_with_its_roll() {
    let extender = id(EXTENDER);
    let fit = edit(&hull("Drake"), |fit| fit.with_type(extender, Some(Slot::Cargo)));
    let (cargo, at) = fit.with_bay_item_mutation(0, Some(&roll(RollKind::Best))).unwrap();
    let cargo = simulate(cargo);
    assert_eq!(cargo.stacks(Slot::Cargo)[0].mutated_from, Some(extender));

    let fitted = edit(&cargo, |fit| fit.with_bay_item(at, None, false));
    let [item] = &fitted.fit().items[..] else { panic!() };
    assert_eq!((item.slot, item.mutation.is_some()), (Slot::Medium(0), true));

    // What it replaces goes into the cargo.
    let full = edit(&cargo, |fit| fit.with_type(extender, Some(Slot::Medium(0))));
    let swapped = edit(&full, |fit| fit.with_bay_item(at, Some(Slot::Medium(0)), false));
    assert_eq!(swapped.stacks(Slot::Cargo)[0].mutated_from, None);
    assert!(cargo.with_bay_item(at, Some(Slot::Low(0)), false).is_none());

    let none = edit(&cargo, |fit| fit.with_item_quantity(at, 0));
    assert!(none.fit().items.is_empty());

    let drones = edit(&hull("Vexor"), |fit| fit.with_type(id(HOBGOBLIN), Some(Slot::Cargo)));
    let (stored, at) = drones.with_bay_item_mutation(0, Some(&drone(Best))).unwrap();
    let launched = edit(&simulate(stored), |fit| fit.with_bay_item(at, None, false));
    assert_eq!(bay(&launched), [(1, State::Active)]);
    assert_eq!(rolls(&launched).len(), 1);
}

#[test]
fn copies_a_mutated_item_and_keeps_the_original() {
    let fit = edit(&drake(), |fit| fit.with_mutation(0, Some(&roll(RollKind::Best))));
    let copied = edit(&fit, |fit| fit.with_copied_to_bay(Slot::Medium(0), Slot::Cargo));
    let at = copied.fit().items.iter().position(|item| item.slot == Slot::Cargo).unwrap();
    let both = edit(&copied, |fit| fit.with_bay_item(at, Some(Slot::Medium(1)), true));
    let items = &both.fit().items;
    assert_eq!(items.len(), 3);
    let rolled: Vec<_> = items.iter().filter_map(|item| Some(&item.mutation.as_ref()?.attributes)).collect();
    assert!(rolled.len() == 3 && rolled.iter().all(|&one| one == rolled[0]));
}
