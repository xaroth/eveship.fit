//! Show Info of real items. Downloads the SDE the first time.

use std::path::Path;
use std::sync::Arc;

use fitting::{Game, Info, Place, Simulation, Slot, Subject};

const FIT: &str = "[Rifter, Test]

Damage Control II

1MN Afterburner II

200mm AutoCannon II, Republic Fleet EMP S
";

fn open() -> Arc<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let assets = assets::Assets::load(&dir).unwrap();
    Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
}

fn attribute<'a>(info: &'a Info, name: &str) -> (&'a str, Option<bool>) {
    let found = info.attributes.iter().find(|one| one.name == name);
    let found = found.unwrap_or_else(|| panic!("no {name} in {:?}", info.attributes));
    (&found.text, found.better)
}

#[test]
fn tells_about_a_type() {
    let game = open();
    let skills = Arc::new(game.all_skills());
    let fit = game.import(FIT, game.all_skills()).unwrap();
    let simulation = Simulation::new(game.clone(), fit, skills);
    let id = |name: &str| game.import(&format!("[Rifter, x]\n\n{name}\n"), game.all_skills()).unwrap().items[0].type_id;
    let at = |type_id| simulation.fit().items.iter().position(|item| item.type_id == type_id).unwrap();

    let ship = simulation.fit().ship.type_id;
    let hull = game.info(ship, Subject::Hull, Some(&simulation));
    assert_eq!(hull.place, Place::Hull);
    let alone = game.info(ship, Subject::Type, Some(&simulation));
    assert_eq!(alone.place, Place::NotFitted);
    assert!(alone.attributes.iter().all(|one| one.better.is_none()));
    assert_eq!(attribute(&alone, "CPU Output").0, "130 tf");
    assert_eq!(attribute(&hull, "CPU Output"), ("162.5 tf", Some(true)));

    let gun = id("200mm AutoCannon II");
    let fitted = game.info(gun, Subject::Item(at(gun)), Some(&simulation));
    assert_eq!(fitted.place, Place::Fitted(Slot::High(0)));
    let charge = simulation.fit().items[at(gun)].charge.as_ref().unwrap().type_id;
    let loaded = game.info(charge, Subject::Item(at(gun)), Some(&simulation));
    assert_eq!(loaded.place, Place::Loaded(Slot::High(0)));
    assert_eq!(attribute(&loaded, "Used with (Launcher Group)").0, "Projectile Weapon");

    let variations = game.variations(gun);
    assert_eq!(variations[0].0, "Tech I");
    assert!(variations.iter().any(|(name, types)| name == "Tech II" && types.contains(&gun)));

    let swapped = simulation.with_swapped(at(gun), id("200mm AutoCannon I")).unwrap();
    let item = &swapped.items[at(gun)];
    assert_eq!((item.slot, item.charge.is_some()), (Slot::High(0), true));
    assert!(simulation.with_swapped(at(gun), gun).is_none());
}
