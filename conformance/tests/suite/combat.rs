//! A fight, in the server's own fight.c (`drive/combat.c`), and with typed commands on a whole
//! server (`combat/played.rs`).

mod played;

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::number::{ACT_ISNPC, ITEM_WEAPON};
use conformance::combat::{Answer, Server};
use conformance::compile::{Build, driver};

/// Memory that is not the server's own any more ends it.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("combat", Build::Sanitize))
}

// ---- What patch 0122 mended ----------------------------------------------------------------

const EAST: i64 = 1;
const WEST: i64 = 3;

/// Two archers, 0 and 1, in a room, and in the room east of it two monsters, 2 and 3, that see
/// them and survive an arrow.
fn two_archers() -> Server {
    let mut server = Server::new(program());
    for request in ["room 0 0", "room 0 0", "exit 0 1 1 0", "exit 1 3 0 0"] {
        server.set(request);
    }
    for who in 0..4 {
        server.set(format_args!("character {}", who / 2));
        if who >= 2 {
            server.set(format_args!("be {who} body {ACT_ISNPC}"));
            server.set(format_args!("be {who} hit 500"));
            server.set(format_args!("be {who} max_hit 500"));
            server.set(format_args!("be {who} sees {}", WEST + 1));
        }
    }
    server
}

/// Whoever is shot at misses nothing: they charge the archer, whether or not the arrow hits.
fn shoot(server: &mut Server, archer: usize, monster: usize) -> Answer {
    let seen = server.does("see").seen;
    server.set(format_args!("item {ITEM_WEAPON} 0 1 4 12 0 1 1"));
    let arrow = seen.items.len();
    server.does(format_args!("shot {archer} {monster} {arrow} {EAST} 1"))
}

#[test]
fn a_monster_charges_the_last_who_shot_at_it() {
    let mut server = two_archers();
    assert_eq!(shoot(&mut server, 0, 2).seen.charging, [Some(2)]);
    let both = shoot(&mut server, 1, 2).seen;
    assert_eq!(both.charging, [Some(2)]);
    assert_eq!(both.body(2).charges, Some(1));
    // The archer is in the other room: nothing is in the way, but nobody moves here.
    let round = server.does("round");
    assert_eq!(round.parts("hunt"), [[2, 1]]);
    assert_eq!(round.seen.charging, []);
    assert_eq!(round.seen.body(2).charges, None);
}

#[test]
fn who_is_gone_is_not_charged_and_does_not_charge() {
    // The one who charges leaves before the round; and on the way, as when what they meet kills
    // them, with another one behind them in the list.
    let mut server = two_archers();
    shoot(&mut server, 0, 2);
    shoot(&mut server, 0, 3);
    assert_eq!(server.does("leave 3").seen.charging, [Some(2)]);
    assert_eq!(server.does("round").parts("hunt"), [[2, 0]]);

    for (gone, hunted) in [(3, vec![[2, 0]]), (2, vec![[3, 0]]), (0, vec![])] {
        let mut server = two_archers();
        shoot(&mut server, 0, 2);
        assert_eq!(shoot(&mut server, 0, 3).seen.charging, [Some(3), Some(2)]);
        // The events of a round are: may 3 go, 3 goes, and so on.
        server.set("be 3 clear 1");
        server.set(format_args!("then 1 gone {gone}"));
        let round = server.does("round");
        assert_eq!(round.parts("move"), [[3, WEST + 1]]);
        assert_eq!(round.parts("hunt"), hunted, "{gone} goes");
        assert_eq!(round.seen.charging, []);
    }

    // The one who is charged leaves before the round.
    let mut server = two_archers();
    shoot(&mut server, 0, 2);
    let gone = server.does("leave 0").seen;
    assert_eq!(gone.charging, []);
    assert_eq!(gone.body(2).charges, None);
}
