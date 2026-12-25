//! The strength of a monster who puts on a weapon: `raw_equip` with `GiveMinStrToWield` in the
//! server itself (`drive/effects.c`).

use conformance::effects::Server;

use super::steps::program;

/// A dwarven guard with their two-handed axe, which weighs 20 and makes them stronger by 2, and
/// Grognitz with the Crystal Blade. No spell that comes and goes takes the weapon from them.
#[test]
fn whoever_is_armed_stays_strong_enough() {
    let mut server = Server::new(program());
    for (weight, by, strong) in [(20, 2, 20), (24, 2, 24), (20, 0, 20), (7, 1, 16)] {
        server.ask("monster 0 0 0 0 0");
        let mut points = |request: &str| server.ask(request).numbers[0];
        assert_eq!(points(&format!("wear 16 5 0 {weight} 1 {by}")), strong);
        assert_eq!(
            points("effect 59 5 3 1 0 0 0 0 0"),
            strong + 3 - i64::from(strong == 16)
        );
        assert_eq!(points("end 0"), strong, "{weight} {by}");
    }
}
