//! Compares with what eveship.fit shows for the same fit. Downloads the SDE the first time.

use std::path::Path;
use std::sync::Arc;

use fitting::format::{Rounding, clock, number};
use fitting::{Game, ImportError, Rack, Simulation, State, Usage};

const RIFTER: &str = include_str!("rifter.eft");

fn game() -> Arc<Game> {
    let assets = assets::Assets::load(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data").as_path());
    let assets = assets.unwrap();
    Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
}

fn rifter(game: &Arc<Game>) -> Simulation {
    Simulation::new(game.clone(), game.import(RIFTER, game.all_skills()).unwrap())
}

#[test]
fn calculates_what_the_website_shows() {
    let simulation = rifter(&game());
    let shown = |name: &str, decimals| number(simulation.ship(name).unwrap(), decimals, Rounding::Nearest);
    assert_eq!(shown("damagePerSecondWithoutReload", 1), "196.7");
    assert_eq!(shown("damagePerSecondWithReload", 1), "185.5");
    assert_eq!(shown("damageAlpha", 0), "271");
    assert_eq!(number(simulation.ship("ehp").unwrap(), 0, Rounding::Down), "2,955");
    assert_eq!(shown("maxVelocity", 1), "1,193.3");
    assert_eq!(shown("alignTime", 2), "4.69");
    assert_eq!(clock(simulation.ship("capacitorDepletesIn").unwrap(), Rounding::Down), "00:00:58");
    assert_eq!(simulation.turrets(), Usage { used: 3.0, total: 3.0 });
    assert_eq!(simulation.launchers(), Usage { used: 0.0, total: 2.0 });
    assert_eq!(simulation.violations(), 1);
}

#[test]
fn cycles_through_the_states_a_module_can_reach() {
    let mut simulation = rifter(&game());
    let mut state = |rack, back| {
        simulation.cycle_state(rack, 0, back);
        simulation.slot(rack, 0).unwrap().state
    };
    assert_eq!(
        [(); 4].map(|()| state(Rack::High, false)),
        [State::Overload, State::Offline, State::Online, State::Active]
    );
    assert_eq!(state(Rack::High, true), State::Online);
    // A damage control is passive.
    assert_eq!([(); 2].map(|()| state(Rack::Low, false)), [State::Offline, State::Online]);
}

#[test]
fn reads_links_and_other_languages() {
    let game = game();
    let ship = |text: &str| game.import(text, game.all_skills()).map(|fit| fit.ship.type_id);
    assert_eq!(ship("https://eveship.fit/?fit=dna:587:2873;1::"), Ok(587));
    assert_eq!(ship("https://eveship.fit/?fit=killmail:1/ab"), Err(ImportError::Killmail));
    assert!(matches!(ship("hello"), Err(ImportError::Invalid(_))));
}

#[test]
fn starts_a_tactical_destroyer_in_its_defense_mode() {
    let game = game();
    let svipul = game.import("[Svipul, Test]", game.all_skills()).unwrap();
    let modes = game.modes(svipul.ship.type_id);
    let names: Vec<_> = modes.iter().map(|&mode| game.type_name(mode).unwrap()).collect();
    assert_eq!(names, ["Svipul Defense Mode", "Svipul Sharpshooter Mode", "Svipul Propulsion Mode"]);
    assert_eq!(Simulation::new(game, svipul).fit().ship.mode, Some(modes[0]));
}
