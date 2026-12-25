//! The forger and the shops of the clans, in the whole C++ server.

use conformance::compile::Build;
use conformance::session::Game;

use crate::ends::{god, mortal};
use crate::shops::found;

const FORGER: u32 = 9;
/// The donation shop of a clan.
const SHOP: u32 = 10622;

/// Two swords of the world, with four effects each: a claymore and one that slays ten.
const SWORDS: [u32; 2] = [3181, 3182];

/// All that both swords have but one would be seven effects, and a weapon has room for five. The sixth went
/// over what is behind them: the number of the monster whose corpse something is.
#[test]
fn a_forged_weapon_has_no_sixth_effect() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see(&format!("place zorbane {FORGER}"));
    for sword in SWORDS {
        // Without `full` chance leaves out some of the effects.
        let read = game.types(god, &format!("load obj full {sword}")).text();
        assert!(read.contains("You now have"), "{read:?}");
    }
    let read = game.types(god, "forge claymore ten").text();
    assert!(read.contains("has been successfully crafted!"), "{read:?}");
    let pages = ["stat katana", "", ""].map(|line| game.types(god, line).text());
    let read = pages.concat();
    assert!(read.contains("Zorbane's forged Katana"), "{read:?}");
    assert_eq!(read.matches(" By ").count(), 5, "{read:?}");
    assert_eq!(game.ask("items"), Vec::<String>::new());
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The list of the stores ends with the twelfth clan.
#[test]
fn the_clan_behind_the_last_has_no_store() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let mira = mortal(&mut game);
    game.see(&format!("place mira {SHOP}"));
    for (clan, reads) in [
        (12, "Your clan keep is holding the following items:"),
        (13, "Your clan number is invalid."),
        (14, "Your clan number is invalid."),
    ] {
        game.ask(&format!("opens {clan}"));
        game.types(god, &format!("@set gnumber mira {clan}"));
        let read = game.types(mira, "list").text();
        assert!(read.contains(reads), "{clan}: {read:?}");
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}
