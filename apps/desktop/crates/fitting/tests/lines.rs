//! The tooltip lines of real items. Downloads the SDE the first time.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use fitting::{Game, Line, Simulation};

const FIT: &str = "[Vexor, Test]

[Empty Low slot]

Stasis Webifier II
Medium Armor Repairer II

200mm AutoCannon II, Republic Fleet EMP S
Rocket Launcher II, Scourge Rage Rocket

Hammerhead II x5
";

fn game() -> Arc<Game> {
    static GAME: OnceLock<Arc<Game>> = OnceLock::new();
    GAME.get_or_init(open).clone()
}

fn open() -> Arc<Game> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let assets = assets::Assets::load(&dir).unwrap();
    Arc::new(Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap())
}

fn fly(text: &str) -> Simulation {
    let game = game();
    let fit = game.import(text, game.all_skills()).unwrap();
    Simulation::new(game.clone(), fit, Arc::new(game.all_skills()))
}

fn index(simulation: &Simulation, name: &str) -> usize {
    let game = simulation.game();
    simulation.fit().items.iter().position(|item| game.type_name(item.type_id) == Some(name)).unwrap()
}

fn text(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| match line {
            Line::Text { icon, rows } => format!("{icon}: {}", rows.join(" / ")),
            Line::Values { title, icon, values } => {
                let values: Vec<_> = values.iter().map(|(icon, value)| format!("{icon} {value}")).collect();
                let title = title.as_deref().unwrap_or_default();
                format!("{title} [{}] {}", icon.unwrap_or_default(), values.join(", "))
            }
            Line::Bonuses { title, bonuses } => format!("{title} {bonuses:?}"),
            Line::Heading(text) | Line::Info(text) => text.clone(),
        })
        .collect()
}

#[test]
fn writes_the_lines_of_modules() {
    let fit = fly(FIT);
    let lines = |name| text(&fit.module_lines(index(&fit, name)));
    assert_eq!(
        lines("200mm AutoCannon II"),
        [
            "maxRange: Falloff range within 7,200 m / Optimal range within 750 m",
            "damageMultiplier: Damage Per Second 28.0",
            "Damage caused",
            " [] emDamage 57 HP, kineticDamage 6 HP, explosiveDamage 13 HP",
            "trackingSpeed: Turret Tracking: 393.75",
        ]
    );
    assert_eq!(
        lines("Rocket Launcher II"),
        [
            "maxRange: Max flight range / 8,438 m",
            "launcherHardPointModifier: Damage Per Second 25.6",
            "kineticDamage: 71 HP Kinetic damage",
        ]
    );
    assert_eq!(lines("Medium Armor Repairer II"), ["armorDamageAmount: 368 HP repaired per 9s"]);
    assert_eq!(
        lines("Stasis Webifier II"),
        ["maxRange: Range within 10 km", "speedFactor: Reduces target ship's velocity by 60%"]
    );
}

#[test]
fn writes_the_lines_of_drones() {
    let fit = fly(FIT);
    assert_eq!(
        text(&fit.drone_lines(index(&fit, "Hammerhead II"))),
        [
            "maxRange: Range within 8,250 m / Optimal range within 5,250 m",
            "damageMultiplier: Damage Per Second 47.5",
            "thermalDamage: 32 HP Thermal damage",
            "trackingSpeed: Turret Tracking: 0.70",
            "droneBandwidthUsed: Bandwidth Needed 10 Mbit/sec",
        ]
    );
}

#[test]
fn writes_the_lines_of_fighters() {
    let fit = fly("[Thanatos, Test]\n\nFirbolg II x9\n");
    assert_eq!(
        text(&fit.fighter_lines(index(&fit, "Firbolg II"))),
        [
            "damageMultiplier: Blaster Cannon - Damage Per Second 385.2",
            "maxRange: Falloff range within 11 km / Optimal range within 6,000 m",
            "damageMultiplier: Heavy Rocket Salvo - Damage Per Second 251.9",
            "maxRange: Optimal range within 13 km",
            "maxTargetRange: Maximum Targeting Range: 70 km",
            "scanResolution: Scan Resolution: 800.0 mm",
            "signatureRadius: Signature Radius: 110.0 m",
        ]
    );
}
