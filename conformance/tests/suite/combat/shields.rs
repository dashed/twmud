//! What somebody gets by a shield of theirs from whom they strike: `DamageTrivia` in fight.c.

use conformance::combat::number::ACT_ISNPC;
use conformance::combat::{Body, Server};
use rules::flags::MoreAffectFlags;
use rules::life::{self, Life};
use rules::position::Position;

use super::program;

/// `SKILL_PULSE`: an energy pulse strikes for whoever sent it.
const PULSE: i64 = 337;
const LEVEL: i64 = 20;

/// Somebody of level 20 with this shield strikes somebody else. Each draw is the same choice.
fn strikes(
    server: &mut Server,
    shield: MoreAffectFlags,
    choice: i64,
    be: &[(usize, &str, i64)],
) -> [Body; 2] {
    for request in ["new", "room 0 0", "character 0", "character 0"] {
        server.set(request);
    }
    for who in 0..2 {
        for (what, value) in [
            ("body", ACT_ISNPC),
            ("level_2", LEVEL),
            ("max_hit", 200),
            ("hit", 200),
        ] {
            server.set(format_args!("be {who} {what} {value}"));
        }
    }
    server.set(format_args!("be 0 affected2 {}", shield.0));
    for (who, what, value) in be {
        server.set(format_args!("be {who} {what} {value}"));
    }
    server.set(format_args!("choices{}", format!(" {choice}").repeat(40)));
    let seen = server.does(format_args!("damage 0 1 10 {PULSE}")).seen;
    [0, 1].map(|who| seen.body(who).clone())
}

/// Somebody lies there wounded, and their energy pulse goes on. With what their shield of vampires
/// takes they get up from the first hit point on. With 0 they are stunned, and not incapacitated any
/// more: the next hour helps them.
#[test]
fn life_from_a_shield_lifts_whoever_lies_there() {
    let mut server = Server::new(program());
    let body = life::Body {
        paralysed: false,
        mounted: false,
    };
    let mut lay = [0; 3];
    // Half of 20 dice with 3 sides: 10, 11 and 12 hit points.
    for (choice, gives) in [(82, 10), (2, 11), (127, 12)] {
        for had in [-10, -9, -6, -5, -3, -2, 0, 1] {
            let (before, _) = Life::new(1, body).with(had, body);
            let be = [
                (0, "hit", i64::from(had)),
                (0, "position", before.position() as i64),
            ];
            let [now, _] = strikes(&mut server, MoreAffectFlags::VAMPSHIELD, choice, &be);
            let (after, _) = before.healed(gives, 200, body);
            assert_eq!(now.hit, i64::from(had + gives));
            // Whoever is up fights whom they struck.
            let position = match after.position() {
                Position::Standing => Position::Fighting,
                down => down,
            };
            assert_eq!(now.position, position as i64, "{had} and {gives}");
            lay[now.hit.clamp(0, 2) as usize] += 1;
        }
    }
    assert!(!lay.contains(&0), "0, 1 and more: {lay:?}");
}

/// A shield of mana takes it from whom it strikes, and one of movement does the same, but never more
/// than there is, and nothing of less than nothing. Whoever has the shield loses nothing by it.
#[test]
fn a_shield_takes_nothing_of_less_than_nothing() {
    // Of 20 dice with 3 sides the sum is so much above the least, and with one side there is but one.
    const CHOICE: i64 = 2;
    let mut server = Server::new(program());
    let mut stops = 0;
    for (shield, what, strength) in [
        (MoreAffectFlags::MANASHIELD, "mana", LEVEL + CHOICE),
        (MoreAffectFlags::MOVESHIELD, "move", LEVEL),
    ] {
        for left in [i64::from(i16::MIN), -20_000, -1, 0, 1, 10, 30, 90] {
            for had in [-50, 0, 40, 198] {
                let be = [(0, what, had), (1, what, left)];
                let now = strikes(&mut server, shield, CHOICE, &be);
                let [(has, most), (is_left, _)] = now.map(|is| match what {
                    "mana" => (is.mana, is.most_mana),
                    _ => (is.movement, is.most_movement),
                });
                let taken = left.clamp(0, strength);
                assert_eq!(is_left, left - taken, "{what}: {left} and {had}");
                let gets = if taken > 0 {
                    most.min(had + taken / 2)
                } else {
                    had
                };
                assert_eq!(has, gets, "{what}: {left} and {had}");
                stops += usize::from(taken > 0 && has == most);
            }
        }
    }
    assert!(stops > 0, "nobody gets as much as they can have");
}
