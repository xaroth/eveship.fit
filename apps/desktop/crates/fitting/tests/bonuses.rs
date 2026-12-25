//! The bonuses of real ships. Downloads the SDE the first time.

use std::path::Path;

use fitting::{BonusSection, Game, Texts};

fn shown(sections: &[BonusSection]) -> Vec<String> {
    sections
        .iter()
        .flat_map(|section| {
            let bonuses = section.bonuses.iter().map(|bonus| {
                let text: String = bonus.text.iter().map(|span| span.text.as_str()).collect();
                format!("{} {text}", bonus.value)
            });
            std::iter::once(section.title.clone()).chain(bonuses)
        })
        .collect()
}

#[test]
fn lists_the_bonuses_of_a_ship() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/eve-data");
    let assets = assets::Assets::load(&dir).unwrap();
    let game = Game::new(assets.sde().unwrap(), assets.names().unwrap()).unwrap();
    let texts = Texts::new(assets.texts().unwrap()).unwrap();
    let rifter = texts.bonuses(&game, 587);
    assert_eq!(
        shown(&rifter),
        [
            "Minmatar Frigate bonuses (per skill level):",
            "7.5% bonus to Small Projectile Turret rate of fire",
            "10% bonus to Small Projectile Turret falloff",
        ]
    );
    assert!(rifter[0].bonuses[0].text.iter().any(|span| span.bold));
    assert!(texts.bonuses(&game, 34).is_empty());
}
