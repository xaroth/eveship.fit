//! Compares with what eveship.fit shows for the same fit. Downloads the SDE the first time.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use fitting::format::{Rounding, clock, number};
use fitting::{
    DamageProfile, Fit, Game, ImportError, Key, Node, Rack, Refusal, Simulation, Slot, State, Tab, Usage, empty_fit,
    is_same,
};

const RIFTER: &str = include_str!("rifter.eft");

fn game() -> Arc<Game> {
    static GAME: OnceLock<Arc<Game>> = OnceLock::new();
    GAME.get_or_init(open).clone()
}

fn open() -> Arc<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let assets = assets::Assets::load(&dir).unwrap();
    Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
}

fn fly(game: &Arc<Game>, text: &str) -> Simulation {
    let fit = game.import(text, game.all_skills()).unwrap();
    Simulation::new(game.clone(), fit, Arc::new(game.all_skills()))
}

fn rifter(game: &Arc<Game>) -> Simulation {
    fly(game, RIFTER)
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
    let violations = simulation.violations();
    assert_eq!(violations.errors.len() + violations.notices.len(), 1);
}

#[test]
fn cycles_through_the_states_a_module_can_reach() {
    let mut simulation = rifter(&game());
    let mut state = |rack: Rack, back| {
        let slot = Rack::slot(rack, 0);
        simulation = simulation.of(simulation.with_next_state(slot, back).unwrap());
        simulation.content(slot).unwrap().state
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
    assert_eq!(ship("https://eveship.fit/?fit=killmail:1/ab"), Err(ImportError::Killmail("1/ab".into())));
    assert!(matches!(ship("hello"), Err(ImportError::Invalid(_))));
}

#[test]
fn starts_a_tactical_destroyer_in_its_defense_mode() {
    let game = game();
    let svipul = game.import("[Svipul, Test]", game.all_skills()).unwrap();
    let modes = game.modes(svipul.ship.type_id);
    let names: Vec<_> = modes.iter().map(|&mode| game.type_name(mode).unwrap()).collect();
    assert_eq!(names, ["Svipul Defense Mode", "Svipul Sharpshooter Mode", "Svipul Propulsion Mode"]);
    assert_eq!(fly(&game, "[Svipul, Test]").fit().ship.mode, Some(modes[0]));
}

const RIFTER_HULL: i32 = 587;

fn find(game: &Game, tab: Tab, name: &str) -> i32 {
    fn first(nodes: &[Node]) -> Option<i32> {
        nodes.iter().find_map(|node| match node {
            Node::Branch(branch) => first(&branch.nodes),
            Node::Type(one) => Some(*one),
        })
    }
    first(&game.market_search(tab, &|one| game.type_name(one) == Some(name))).unwrap()
}

/// The shape of a tree, two levels deep.
fn labels(game: &Game, nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .map(|node| match node {
            Node::Branch(branch) => branch.label.clone(),
            Node::Type(one) => game.type_name(*one).unwrap().to_owned(),
        })
        .collect()
}

#[test]
fn lists_the_groups_the_website_lists() {
    let game = game();
    let all = |_| true;
    let modules = labels(&game, &game.market_tree(Tab::Modules, &all));
    assert_eq!(modules.len(), 18);
    assert_eq!(modules[..3], ["Compressors", "Drone Upgrades", "Drones"]);
    let charges = labels(&game, &game.market_tree(Tab::Charges, &all));
    assert_eq!(charges[0], "Command Burst Charges");
    assert_eq!(charges.last().unwrap(), "Special Edition Festival Assets");
    let implants = labels(&game, &game.market_tree(Tab::Implants, &all));
    assert_eq!(implants, ["Booster", "Implants", "Cerebral Accelerators"]);

    let hulls = game.hulls(&|hull| game.type_name(hull).unwrap().contains("Rifter"));
    assert_eq!(labels(&game, &hulls), ["Frigate"]);
    let Node::Branch(frigates) = &hulls[0] else { panic!() };
    assert_eq!(labels(&game, &frigates.nodes), ["Minmatar [1]"]);

    let slots = game.implant_slots(&all);
    assert_eq!(labels(&game, &slots)[0], "Implant Slot 1");
    assert!(matches!(&slots[0], Node::Branch(branch) if branch.key == Key::Slot(Slot::Implant(1))));
}

#[test]
fn finds_modules_with_folders_after_the_others() {
    let game = game();
    let gyros = game.market_search(Tab::Modules, &|one| {
        game.type_name(one).is_some_and(|name| name.to_lowercase().contains("gyro"))
    });
    let labels = labels(&game, &gyros);
    assert_eq!(labels[labels.len() - 2..], ["Faction & Storyline", "Officer"]);
}

/// Applies an edit that has to change something.
fn edit(simulation: &Simulation, change: impl FnOnce(&Simulation) -> Option<Fit>) -> Simulation {
    simulation.of(change(simulation).unwrap())
}

#[test]
fn fits_modules_where_eve_does() {
    let game = game();
    let hull = Simulation::new(game.clone(), empty_fit(RIFTER_HULL), Arc::new(game.all_skills()));
    let gun = find(&game, Tab::Modules, "200mm AutoCannon II");
    let ammo = find(&game, Tab::Charges, "Republic Fleet EMP S");
    assert_eq!(hull.refusal(ammo), Some(Refusal::NoModule));

    let fit = edit(&hull, |fit| fit.with_type(gun, None));
    let fit = edit(&fit, |fit| fit.with_type(gun, None));
    let fit = edit(&fit, |fit| fit.with_type(ammo, None));
    for slot in [Slot::High(0), Slot::High(1)] {
        let content = fit.content(slot).unwrap();
        assert_eq!((content.type_id, content.charge), (gun, Some(ammo)));
    }
    assert_eq!(fit.charged_modules(), [gun]);
    // Into another rack it does not go.
    assert!(fit.with_type(gun, Some(Slot::Low(0))).is_none());

    let moved = edit(&fit, |fit| fit.with_moved(Slot::High(1), Slot::High(3), false));
    assert!(moved.content(Slot::High(1)).is_none() && moved.content(Slot::High(3)).is_some());
    let unfit = edit(&moved, |fit| fit.with_unfit_to_cargo(Slot::High(3)));
    assert_eq!(unfit.stacks(Slot::Cargo).len(), 1);
    let emptied = edit(&unfit, |fit| fit.with_empty_bay(Slot::Cargo));
    let one = edit(&hull, |fit| fit.with_type(gun, None));
    assert!(is_same(emptied.fit(), edit(&one, |fit| fit.with_type(ammo, None)).fit()));
}

#[test]
fn refuses_what_the_hull_cannot_take() {
    let game = game();
    let fit = rifter(&game);
    let gun = find(&game, Tab::Modules, "200mm AutoCannon II");
    assert_eq!(fit.refusal(gun).map(|_| ()), fit.with_type(gun, None).is_none().then_some(()));
    let drone = find(&game, Tab::Modules, "Warrior II");
    assert!(matches!(fit.refusal(drone), Some(Refusal::Hull(_))));
    assert_eq!(fit.refusal(drone).unwrap().to_string(), "Hull cannot fit this drone type");
}

#[test]
fn launches_drones_while_there_is_room() {
    let game = game();
    let vexor = fly(&game, "[Vexor, Test]");
    let drone = find(&game, Tab::Modules, "Hammerhead II");
    let mut fit = edit(&vexor, |fit| fit.with_type(drone, None));
    fit = edit(&fit, |fit| fit.with_quantity(Slot::DroneBay, drone, 7));
    let [stack] = fit.stacks(Slot::DroneBay)[..] else { panic!() };
    assert_eq!((stack.quantity, stack.active, stack.room), (7, 5, 0));
    fit = edit(&fit, |fit| fit.with_active_drones(drone, 2));
    assert_eq!(fit.stacks(Slot::DroneBay)[0].active, 2);
}

#[test]
fn writes_fits_it_can_read_again() {
    let game = game();
    let fit = rifter(&game);
    // The formats each have their own order of racks.
    let sorted = |fit: &Simulation| {
        let mut fit = fit.fit().clone();
        fit.items.sort_by_key(|item| format!("{:?}", item.slot));
        fit
    };
    for text in [game.to_eft(fit.fit()), game.to_esf(fit.fit()), game.to_link(fit.fit())].map(Option::unwrap) {
        assert!(is_same(&sorted(&fly(&game, &text)), &sorted(&fit)), "{text}");
    }
}

#[test]
fn takes_the_damage_of_a_profile() {
    let game = game();
    let fit = game.import(RIFTER, game.all_skills()).unwrap();
    let em = DamageProfile { em: 1.0, explosive: 0.0, kinetic: 0.0, thermal: 0.0 };
    let under = Simulation::under(game.clone(), fit, Arc::new(game.all_skills()), Some(em));
    let ehp = |simulation: &Simulation| number(simulation.ship("ehp").unwrap(), 0, Rounding::Down);
    assert_ne!(ehp(&under), ehp(&rifter(&game)));
    // What follows from it is under the same, and the fit does not have it.
    assert_eq!(ehp(&under.of(under.fit().clone())), ehp(&under));
    assert_eq!(under.fit().environment.damage_profile, DamageProfile::default());
}
