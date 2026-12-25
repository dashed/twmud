//! What somebody reads and gets in a shop, in the whole game.

use conformance::compile::Build;
use conformance::session::Game;

use crate::sweep::KNOWN_UNDEFINED;

/// Laron, who deals in magic: a scroll of identify is 2,300 coins, and they give 15 in 100 of what
/// something costs.
const MAGIC: i32 = 3033;
/// The armorer of the first city, who gives 30 in 100, and had 15,000 coins at first.
const ARMOR: i32 = 3020;

/// A god and a mortal, who are in this room.
fn two(game: &mut Game, room: i32) -> [u32; 2] {
    game.start_again(1);
    let clients = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} {room}"));
        client
    });
    game.see("set zorbane trust 10");
    clients
}

fn found(game: &Game) -> Vec<String> {
    let mut reports = game.sanitizer_reports();
    reports.retain(|report| !KNOWN_UNDEFINED.iter().any(|file| report.starts_with(file)));
    reports
}

/// What somebody carries, by their own `gold`.
fn gold(game: &mut Game, client: u32) -> i64 {
    let read = game.types(client, "gold").text();
    let has = read.split_once("You carry ");
    let (_, has) = has.unwrap_or_else(|| panic!("{read:?}"));
    has.split(' ').next().unwrap().parse().unwrap()
}

/// They type this, and read all of `reads` and nothing of `never`.
fn types(game: &mut Game, client: u32, line: &str, reads: &[&str], never: &[&str]) {
    let read = game.types(client, line).text();
    for text in reads {
        assert!(read.contains(text), "{line}: no {text:?} in {read:?}");
    }
    for text in never {
        assert!(!read.contains(text), "{line}: {text:?} in {read:?}");
    }
}

/// They named the price of the last one, and one of 0 coins when there was none.
#[test]
fn a_keeper_names_the_price_of_all() {
    let mut game = Game::start(Build::Sanitize);
    let [god, player] = two(&mut game, MAGIC);
    // Their hands are free: a newcomer can carry ten things.
    game.see("empties mirabel");
    game.see("set mirabel gold 10000");
    let scrolls = "'That'll be 6900 coins, please.'";
    types(&mut game, player, "buy 3*identify", &[scrolls], &[]);
    assert_eq!(gold(&mut game, player), 10_000 - 6900);
    // There is gold for one more, and that one is paid.
    let (no_more, one) = ("'You can't afford it!'", "'That'll be 2300 coins, please.'");
    types(&mut game, player, "buy 2*identify", &[no_more, one], &[]);
    assert_eq!(gold(&mut game, player), 800);
    types(&mut game, player, "buy identify", &[no_more], &["please"]);
    assert_eq!(gold(&mut game, player), 800);

    // Of two wands the first is worth nothing and goes away unseen, and the other one is too heavy.
    for line in [
        "load obj 3053",
        "fiddle invisibility weight 9000",
        "sell invisibility",
        "load obj 400",
        "fiddle death val3 0",
    ] {
        game.types(god, line);
    }
    types(
        &mut game,
        god,
        "sell death",
        &["'You'll get 0 coins for it!'"],
        &[],
    );
    game.see("set mirabel gold 1000000");
    let heavy = "wand : You can't carry that much weight.";
    types(
        &mut game,
        player,
        "buy 2*wand",
        &[heavy],
        &["please", "You buy", "death :"],
    );
    types(&mut game, player, "list", &["wand of invisibility"], &[]);
    let gone = "'Sorry, I haven't got exactly that item.'";
    types(&mut game, player, "buy death", &[gone], &[]);
    assert_eq!(gold(&mut game, player), 1_000_000);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The baker of the Python Castle says the name of the customer last, and it was the first word that
/// named who was told.
#[test]
fn a_keeper_speaks_to_the_customer() {
    const BAKER: i32 = 11_019;
    let mut game = Game::start(Build::Sanitize);
    let [god, player] = two(&mut game, BAKER);
    game.see("set mirabel gold 0");
    let none = "tells you 'I`m afraid we're right out of that, Mirabel'";
    types(&mut game, player, "buy nothing", &[none], &[]);
    let none = "tells you 'We never have that at this hour, Mirabel'";
    types(&mut game, player, "sell nothing", &[none], &[]);
    types(&mut game, player, "value nothing", &[none], &[]);
    let plenty = "tells you 'I'm sorry, but I already have plenty to sell, Mirabel'";
    types(&mut game, player, "sell bag", &[plenty], &[]);
    let no_gold = "tells you 'I'm afraid I can't take credit, Mirabel'";
    let sold = game.types(player, "list").text();
    let goods = sold
        .lines()
        .find_map(|line| line.split_once(" for "))
        .unwrap();
    let last = goods.0.rsplit(' ').next().unwrap();
    types(&mut game, player, &format!("buy {last}"), &[no_gold], &[]);

    // The armorer says it to somebody whom they cannot see. Laron would.
    for name in ["zorbane", "mirabel"] {
        game.see(&format!("place {name} 373"));
    }
    for line in [
        "load obj 3053",
        "hold invisibility",
        "use invisibility mirabel",
    ] {
        game.types(god, line);
    }
    types(&mut game, player, "affect", &["INVISIBLE"], &[]);
    game.see(&format!("place mirabel {ARMOR}"));
    let what = "tells you 'what do you want to buy??'";
    types(&mut game, player, "buy", &[what], &[]);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// They promised the price of a whole thing for one that is half gone.
#[test]
fn a_keeper_pays_what_they_promised() {
    let mut game = Game::start(Build::Sanitize);
    let [_, player] = two(&mut game, MAGIC);
    let mut sells = |room: i32, kind: i32, name: &str, changes: &[&str], coins: i64| {
        for who in ["zorbane", "mirabel"] {
            game.see(&format!("place {who} {room}"));
        }
        game.see("set mirabel gold 0");
        // The god makes it as it shall be, and hands it over.
        let god = 1;
        game.types(god, &format!("load obj {kind}"));
        for change in changes {
            game.types(god, &format!("fiddle {name} {change}"));
        }
        game.types(god, &format!("give {name} mirabel"));
        let promise = format!("'I'll give you {coins} gold coins for that!'");
        types(
            &mut game,
            player,
            &format!("value {name}"),
            &[&promise],
            &[],
        );
        let gives = format!("'You'll get {coins} coins for it!'");
        types(&mut game, player, &format!("sell {name}"), &[&gives], &[]);
        assert_eq!(gold(&mut game, player), coins, "{kind} {changes:?}");
    };
    // A staff of sleep has 10 charges at most and is worth 4,000 coins.
    sells(
        MAGIC,
        3054,
        "sleep",
        &["value 4000", "val2 10", "val3 10"],
        600,
    );
    sells(
        MAGIC,
        3054,
        "sleep",
        &["value 4000", "val2 10", "val3 5"],
        300,
    );
    sells(
        MAGIC,
        3054,
        "sleep",
        &["value 4000", "val2 10", "val3 0"],
        0,
    );
    // A shield with half of its armor class, and a ring that has none and counts as nothing.
    sells(
        ARMOR,
        3042,
        "shield",
        &["value 1000", "val1 4", "val2 8"],
        150,
    );
    sells(ARMOR, 9207, "protection", &["value 1000"], 0);
    // More than the keeper has: nothing is sold, and nobody says so.
    game.types(1, "load obj 3042");
    game.types(1, "fiddle shield value 2000000");
    game.types(1, "give shield mirabel");
    let none = "The shopkeeper now has";
    types(
        &mut game,
        player,
        "sell shield",
        &["tells you '"],
        &[none, "'You'll get"],
    );
    types(&mut game, player, "inventory", &["shield"], &[]);
    assert_eq!(gold(&mut game, player), 0);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// Whoever is trusted enough buys without the gold, and had less than nothing afterwards.
#[test]
fn a_god_pays_what_they_have() {
    let mut game = Game::start(Build::Sanitize);
    let [god, _] = two(&mut game, MAGIC);
    for (has, paid) in [(0, 0), (100, 100), (3000, 2300)] {
        game.see(&format!("set zorbane gold {has}"));
        let price = format!("'That'll be {paid} coins, please.'");
        types(
            &mut game,
            god,
            "buy identify",
            &["You buy a scroll", &price],
            &[],
        );
        assert_eq!(gold(&mut game, god), has - paid);
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The armorer has studded jackets for 150 coins, and somebody sold one that is worth 20. Whoever
/// bought that had enough with 20, got a new one, and paid 150.
#[test]
fn what_is_used_has_its_own_price() {
    let mut game = Game::start(Build::Sanitize);
    let [god, player] = two(&mut game, ARMOR);
    game.see("empties mirabel");
    for line in ["load obj 3044", "load obj 3044", "fiddle jacket value 20"] {
        game.types(god, line);
    }
    for _ in 0..2 {
        game.types(god, "give jacket mirabel");
    }
    // The second one: of the first the keeper has another, and would throw it away.
    types(
        &mut game,
        player,
        "sell 2.jacket",
        &["The shopkeeper now has"],
        &[],
    );
    game.see("set mirabel gold 30");
    let price = "'That'll be 20 coins, please.'";
    types(
        &mut game,
        player,
        "list",
        &["jacket for 20 gold coins"],
        &[],
    );
    types(&mut game, player, "buy jacket", &["You buy", price], &[]);
    assert_eq!(gold(&mut game, player), 10);
    // They have the used one, and only new ones are left.
    types(
        &mut game,
        player,
        "list",
        &["jacket for 150 gold coins"],
        &["jacket for 20"],
    );
    types(
        &mut game,
        player,
        "buy jacket",
        &["'You can't afford it!'"],
        &["You buy"],
    );
    assert_eq!(gold(&mut game, player), 10);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// Of a name with a count before it only the first word was left, and Laron has a scroll of identify
/// before that of recall.
#[test]
fn a_count_goes_with_the_whole_name() {
    let mut game = Game::start(Build::Sanitize);
    let [_, player] = two(&mut game, MAGIC);
    game.see("empties mirabel");
    game.see("set mirabel gold 100000");
    let two_of_them = [
        "You buy a scroll of recall",
        "'That'll be 7358 coins, please.'",
    ];
    let buy = "buy 2*scroll recall";
    types(&mut game, player, buy, &two_of_them, &["identify"]);
    // What they get last is the first thing that they carry.
    types(&mut game, player, "buy identify", &["You buy"], &[]);
    let (identify, recall) = ("a scroll of identify", "a scroll of recall");
    // It says nothing when there are as many as they want.
    types(
        &mut game,
        player,
        "junk 2*scroll recall",
        &[],
        &["You don't have"],
    );
    types(&mut game, player, "inventory", &[identify], &[recall]);

    types(&mut game, player, buy, &two_of_them, &["identify"]);
    types(&mut game, player, "buy identify", &["You buy"], &[]);
    let dropped = ["You drop a scroll of recall."];
    types(
        &mut game,
        player,
        "drop 2* scroll recall",
        &dropped,
        &["identify"],
    );
    types(&mut game, player, "inventory", &[identify], &[recall]);
    // Nobody forgets a word that fits nothing, with a count or without.
    for line in ["buy scroll please", "buy 2*scroll please"] {
        let no_such = "'Sorry, I haven't got exactly that item.'";
        types(&mut game, player, line, &[no_such], &["You buy"]);
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}
