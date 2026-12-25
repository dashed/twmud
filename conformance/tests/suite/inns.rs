//! Whoever leaves with the help of a receptionist (`recept.c`), in the whole game: they have a room and
//! have paid for it, or they are still here with their gold.

use std::fs;

use conformance::compile::Build;
use conformance::save::Save;
use conformance::session::both::NEXT_PAGE;
use conformance::session::{Game, state};

use crate::save_trace::SAVE;

const GUEST: &str = "mirabel";
/// Where the corpses of the dead wait: no inn, but the only room with a price, 30 percent of what a thing
/// costs for a day.
const MORGUE: i64 = 3032;
const RECEPTIONIST: i64 = 3005;
/// "A diamond necklace", which costs 1,000 a day and is not limited.
const NECKLACE: i64 = 16070;
const GOLD: i32 = 5000;
const PRICE: i32 = 300;
/// `HOUSED`: no rent is due when they come back.
const HOUSED: i16 = 4;
const FAILED: &str = "!!! SAVE FAILED !!! You get no room, and pay nothing.";
const TO_BED: &str = "helps you into your chamber.";

/// Their gold, whether they are checked in, and what they pay for each day.
type Account = (i32, bool, i32);

fn in_the_file(game: &Game) -> Account {
    let path = format!("players.d/{}/{GUEST}", &GUEST[..1]);
    let save = Save::decode(&fs::read(game.lib().join(path)).unwrap()).unwrap();
    let is_checked_in = save.delete_flag & HOUSED != 0;
    (save.points.gold, is_checked_in, save.rent_cost)
}

/// Whichever step of the save is refused, whoever wants a room stays, reads so, and has paid nothing. When
/// nothing is refused they have paid once.
#[test]
fn whoever_is_not_saved_has_no_room_and_pays_nothing() {
    let mut game = Game::recorded(Build::Normal, GUEST);
    game.start_again(1);
    let [god, guest] = ["zorbane", GUEST].map(|name| {
        let who = game.make(name);
        game.types(who, "1");
        game.see(&format!("place {name} {MORGUE}"));
        who
    });
    game.see("set zorbane trust 9");
    game.see(&format!("set {GUEST} gold {GOLD}"));
    game.see(&format!("empties {GUEST}"));
    for line in [
        format!("load mob {RECEPTIONIST}"),
        format!("load obj {NECKLACE}"),
        format!("give necklace {GUEST}"),
    ] {
        game.types(god, &line);
    }
    // Whoever has given something waits a little.
    game.see("run 20");

    let here = (GOLD, false, 0);
    for (line, gone) in [
        ("rent", (GOLD, false, PRICE)),
        ("checkin", (GOLD - PRICE, true, 0)),
    ] {
        game.types(guest, "save");
        assert_eq!(in_the_file(&game), here, "{line}");
        let mut steps = Vec::new();
        for operation in 1.. {
            let (refused, seen) = game.refused(operation, |game| {
                game.send(guest, line);
                game.see("pulse")
            });
            let [reads, other] = [guest, god].map(|client| seen.clients[&client].text());
            let price = format!("It will cost you {PRICE} coins per day");
            assert!(reads.contains(&price), "{line}: {reads}");
            let Some(refused) = refused else {
                assert_eq!(seen.clients[&guest].state, Some(state::MENU), "{reads}");
                assert!(reads.contains(TO_BED) && !reads.contains(FAILED), "{reads}");
                assert!(other.contains("private chamber"), "{other}");
                break;
            };
            assert!(reads.contains(FAILED), "{line}, {refused}: {reads}");
            assert!(!reads.contains(TO_BED), "{line}, {refused}: {reads}");
            assert!(!other.contains("chamber"), "{line}, {refused}: {other}");
            let has = game.ask(&format!("fields {GUEST}"));
            let gold = format!("gold {GOLD}");
            assert!(has.contains(&gold), "{line}, {refused}: {has:?}");
            let is = game.types(god, &format!("stat {GUEST}")).text();
            if is.contains(NEXT_PAGE) {
                game.types(god, "q");
            }
            assert!(is.contains("Name : Mirabel"), "{is}");
            assert!(!is.contains("HOUSED"), "{line}, {refused}: {is}");

            // Only when the last step fails the new save is there. The next one has what is so.
            steps.push(refused["op"].as_str().unwrap().to_owned());
            let is_there = steps.len() == SAVE.len();
            let expected = if is_there { gone } else { here };
            assert_eq!(in_the_file(&game), expected, "{line}, {refused}");
            game.types(guest, "save");
            assert_eq!(in_the_file(&game), here, "{line}, {refused}");
        }
        assert_eq!(steps, SAVE, "{line}");
        assert_eq!(in_the_file(&game), gone, "{line}");

        // They come back, and it was less than an hour.
        game.types(guest, "1");
        game.see(&format!("place {GUEST} {MORGUE}"));
    }
    game.end();
}
