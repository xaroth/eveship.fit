//! Fighters in their tubes and bay, on a Thanatos.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use fitting::{FighterKind, Game, Simulation, Slot, Usage, empty_fit};

const THANATOS: i32 = 23911;
const TEMPLAR: i32 = 40556;
const DROMI: i32 = 40347;
const DRONE_DAMAGE_AMPLIFIER: i32 = 4405;
const CAPACITOR_POWER_RELAY: i32 = 1447;
const HOBGOBLIN: i32 = 2456;

fn game() -> Arc<Game> {
    static GAME: OnceLock<Arc<Game>> = OnceLock::new();
    GAME.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
        let assets = assets::Assets::load(&dir).unwrap();
        Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
    })
    .clone()
}

fn thanatos() -> Simulation {
    let game = game();
    let character = Arc::new(game.all_skills());
    Simulation::new(game, empty_fit(THANATOS), character)
}

fn then(simulation: Simulation, change: impl FnOnce(&Simulation) -> Option<fitting::Fit>) -> Simulation {
    simulation.of(change(&simulation).unwrap())
}

fn launch(simulation: Simulation, type_id: i32) -> Simulation {
    then(simulation, |one| one.with_type(type_id, None))
}

fn stored(simulation: &Simulation, bay: Slot, type_id: i32) -> u32 {
    simulation.stacks(bay).iter().filter(|stack| stack.type_id == type_id).map(|stack| stack.quantity).sum()
}

#[test]
fn launches_into_the_first_free_tube_until_the_kind_is_full() {
    let mut simulation = thanatos();
    let light = simulation.tubes_of(FighterKind::Light).total as u8;
    assert!(light > 0 && light <= simulation.tubes());
    for index in 0..light {
        assert!(simulation.squadron(index).is_none());
        simulation = launch(simulation, TEMPLAR);
        let squadron = simulation.squadron(index).unwrap();
        assert_eq!((squadron.type_id, squadron.quantity), (TEMPLAR, squadron.size));
    }
    assert_eq!(simulation.tubes_of(FighterKind::Light), Usage { used: light.into(), total: light.into() });
    assert!(simulation.stacks(Slot::FighterBay).is_empty(), "the tubes are not the bay");

    let size = simulation.squadron(0).unwrap().size;
    simulation = launch(simulation, TEMPLAR);
    assert_eq!(stored(&simulation, Slot::FighterBay, TEMPLAR), size);
    assert!(!simulation.tube_takes(TEMPLAR, light));
    assert!(simulation.with_type(TEMPLAR, Some(Slot::FighterTube(light))).is_none());
    assert!(simulation.tube_takes(DROMI, light));
}

#[test]
fn resizes_unloads_and_moves_squadrons() {
    let simulation = launch(thanatos(), TEMPLAR);
    let size = simulation.squadron(0).unwrap().size;

    let smaller = then(simulation, |one| one.with_squadron_size(0, 2));
    assert_eq!(smaller.squadron(0).unwrap().quantity, 2);
    let full = then(smaller, |one| one.with_squadron_size(0, size + 5));
    assert_eq!(full.squadron(0).unwrap().quantity, size);
    assert!(then(launch(thanatos(), TEMPLAR), |one| one.with_squadron_size(0, 0)).squadron(0).is_none());

    let moved = then(full, |one| one.with_moved(Slot::FighterTube(0), Slot::FighterTube(2), false));
    assert!(moved.squadron(0).is_none());
    assert_eq!(moved.squadron(2).unwrap().quantity, size);
    assert!(moved.with_moved(Slot::FighterTube(2), Slot::FighterTube(moved.tubes()), false).is_none());

    let swapped = then(launch(moved, DROMI), |one| one.with_moved(Slot::FighterTube(0), Slot::FighterTube(2), true));
    assert_eq!(swapped.squadron(0).unwrap().type_id, TEMPLAR);
    assert_eq!(swapped.squadron(2).unwrap().type_id, DROMI);

    let unloaded = then(swapped, |one| one.with_unloaded(0));
    assert!(unloaded.squadron(0).is_none());
    assert_eq!(stored(&unloaded, Slot::FighterBay, TEMPLAR), size);
}

#[test]
fn launches_no_more_from_the_bay_than_it_has() {
    let bay = then(thanatos(), |one| one.with_type(TEMPLAR, Some(Slot::FighterBay)));
    let bay = then(bay, |one| one.with_quantity(Slot::FighterBay, TEMPLAR, 2));
    let launched = then(bay, |one| one.with_type_from(Slot::FighterBay, TEMPLAR, None));
    assert_eq!(launched.squadron(0).unwrap().quantity, 2);
    assert_eq!(stored(&launched, Slot::FighterBay, TEMPLAR), 0);
    assert!(launched.with_type_from(Slot::FighterBay, TEMPLAR, None).is_none());
}

#[test]
fn moves_from_the_cargo_and_back() {
    let cargo = then(thanatos(), |one| one.with_type(DRONE_DAMAGE_AMPLIFIER, Some(Slot::Cargo)));
    let fitted = then(cargo, |one| one.with_type(CAPACITOR_POWER_RELAY, Some(Slot::Low(0))));
    let swapped = then(fitted, |one| one.with_type_from(Slot::Cargo, DRONE_DAMAGE_AMPLIFIER, Some(Slot::Low(0))));
    assert_eq!(swapped.content(Slot::Low(0)).unwrap().type_id, DRONE_DAMAGE_AMPLIFIER);
    assert_eq!(stored(&swapped, Slot::Cargo, DRONE_DAMAGE_AMPLIFIER), 0);
    assert_eq!(stored(&swapped, Slot::Cargo, CAPACITOR_POWER_RELAY), 1);

    let drones = then(thanatos(), |one| one.with_type(HOBGOBLIN, None));
    let drones = then(drones, |one| one.with_type(HOBGOBLIN, None));
    let moved = then(drones, |one| one.with_type_from(Slot::DroneBay, HOBGOBLIN, Some(Slot::Cargo)));
    assert_eq!(stored(&moved, Slot::DroneBay, HOBGOBLIN), 1);
    assert_eq!(stored(&moved, Slot::Cargo, HOBGOBLIN), 1);
}
