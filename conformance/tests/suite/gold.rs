//! What becomes of gold, in the whole game.

use conformance::compile::Build;
use conformance::session::{Game, hex};

/// Whoever is given gold has a program for it, and the server made a pile of coins for that. It ended
/// itself when there were none to make it of.
#[test]
fn a_gift_of_nothing_ends_no_server() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set zorbane trust 9");
    game.see("set mirabel gold 0");
    // What the player reads of it, and the god who stands beside them.
    let types = |game: &mut Game, line: &str| {
        game.send(player, line);
        let seen = game.see("pulse");
        [player, god].map(|client| seen.clients[&client].text())
    };
    // Monsters of the first city, as they are in the files.
    for (number, name) in [(3065, "beggar"), (3072, "guard"), (3061, "janitor")] {
        let line = hex(format!("load mob {number}").as_bytes());
        game.see(&format!("do zorbane {line}"));
        let [read, seen] = types(&mut game, &format!("give 0 coins {name}"));
        assert!(read.contains("Ok."), "{name}: {read:?}");
        assert!(!seen.contains("gives some gold"), "{name}: {seen:?}");
    }
    // One coin is a gift, and it goes to them.
    game.see("set mirabel gold 1");
    let [read, seen] = types(&mut game, "give 1 coins beggar");
    assert!(read.contains("Ok."), "{read:?}");
    assert!(seen.contains("gives some gold to"), "{seen:?}");
    let [read, _] = types(&mut game, "gold");
    assert!(read.contains("You carry 0 gold"), "{read:?}");
    game.end();
}

/// Whoever wanted to drop coins read that they cannot do that yet.
#[test]
fn coins_can_be_dropped() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [one, other] = ["mirabel", "corvin"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set mirabel gold 10");
    game.see("set corvin gold 0");
    for (line, answer, left) in [
        ("drop 4 coins", "OK.", 6),
        ("drop 7 coins", "You haven't got that many coins!", 6),
        ("drop 0 coins", "OK.", 6),
        ("drop -5 coins", "You do not have that item.", 6),
        ("drop 1 coin", "OK.", 5),
        ("drop 2 swords", "Sorry, you can't do that (yet)...", 5),
    ] {
        let read = game.types(one, line).text();
        assert!(read.contains(answer), "{line}: {read:?}");
        let read = game.types(one, "gold").text();
        assert!(read.contains(&format!("You carry {left} gold")), "{read:?}");
    }
    for (line, coins) in [("get coin", 1), ("get coins", 4)] {
        let read = game.types(other, line).text();
        assert!(
            read.contains(&format!("There was {coins} coins.")),
            "{read:?}"
        );
    }
    let read = game.types(other, "get coins").text();
    assert!(!read.contains("There was"), "{read:?}");
    let read = game.types(other, "gold").text();
    assert!(read.contains("You carry 5 gold"), "{read:?}");
    game.end();
}

/// Of ten coins among three, one was gone. Whoever could not carry any more was named to all who came
/// after them, in the place of what these got. And without a number, what was in the memory was split.
#[test]
fn what_does_not_divide_stays_with_whoever_splits() {
    const MEMBERS: [&str; 3] = ["mirabel", "corvin", "tamsin"];
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let clients = MEMBERS.map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    for follower in &clients[1..] {
        game.types(*follower, "follow mirabel");
    }
    for name in ["mirabel", "corvin", "tamsin"] {
        game.types(clients[0], &format!("group {name}"));
    }
    // What each has, then what is typed, and then what each reads and has.
    let mut splits = |line: &str, before: [i64; 3]| {
        for (name, gold) in MEMBERS.iter().zip(before) {
            game.see(&format!("set {name} gold {gold}"));
        }
        game.send(clients[0], line);
        let seen = game.see("pulse");
        let read = clients.map(|client| seen.clients[&client].text());
        let after = clients.map(|client| {
            let text = game.types(client, "gold").text();
            let (_, gold) = text.split_once("You carry ").expect("what they carry");
            gold.split(' ').next().unwrap().parse::<i64>().unwrap()
        });
        assert_eq!(
            after.iter().sum::<i64>(),
            before.iter().sum::<i64>(),
            "{line}"
        );
        (read, after)
    };

    let (read, after) = splits("split 10", [10, 0, 0]);
    assert_eq!(after, [4, 3, 3]);
    assert!(read[0].contains("You split 10 coins."), "{read:?}");
    for text in &read[1..] {
        assert!(
            text.contains("Mirabel splits 10 coins.\n\rYou receive 3 of them."),
            "{read:?}"
        );
    }

    // Tamsin came last into the group, and is asked first.
    let (read, after) = splits("split 10", [10, 0, 2_000_000]);
    assert_eq!(after, [7, 3, 2_000_000]);
    assert!(
        read[0].contains("Tamsin can not possibly carry any more coins!"),
        "{read:?}"
    );
    assert!(read[1].contains("You receive 3 of them."), "{read:?}");
    assert!(
        read[2].contains("You can not possibly carry any more coins!"),
        "{read:?}"
    );

    for line in ["split", "split all", "split -5", "split 11"] {
        let (read, after) = splits(line, [10, 0, 0]);
        assert_eq!(after, [10, 0, 0], "{line}");
        assert!(
            read[0].contains("You can't split more than you have !"),
            "{line}: {read:?}"
        );
    }
    game.end();
}
