//! What a connection is in the middle of, from the greeting to the menu and back, and who
//! controls which body.

// ephyra passes a reference to the generated type, which is a Vec here.
#![allow(clippy::ptr_arg)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use conformance::compile::{self, Build};
use conformance::session::both::{Both, COLOR, COMPACT, CONTINUOUS, DENIED, Step};
use conformance::session::{Client, Game, PASSWORD, hex, state, unhex};
use conformance::spock::{agrees, differs};
use ephyra::gens;
use game::session::{
    Addresses, At, CLASSES, Choice, Door, Name, Newcomers, NotRenamed, RACES, Sessions, Size,
};

use crate::{cover, reaches, spock_test};

/// What the server sends before every answer to a line that is not a command.
const ECHO_ON: &[u8] = b"\xff\xfc\x01\r\n\0";

/// Somebody at the menu begins a description of themselves.
fn describing(game: &mut Game) -> u32 {
    game.start_again(1);
    let client = game.make("zorbane");
    assert_eq!(game.types(client, "2").state, Some(state::DESCRIBING));
    client
}

/// Somebody in the game writes a text of at most so many bytes.
fn writing(game: &mut Game, most: usize) -> u32 {
    game.start_again(1);
    let client = game.make("zorbane");
    assert_eq!(game.types(client, "1").state, Some(state::PLAYING));
    game.see(&format!("write zorbane {most}"));
    client
}

// ---- The rig ----

/// Two servers that begin with the same number go the same way, whenever they are started. Now and then
/// a thing of a newcomer gets a name by chance, by the generator that begins with the clock.
#[test]
fn a_server_goes_the_same_way_at_any_time() {
    let things = |mut game: Game| {
        game.start_again(1);
        let has = ('a'..='x').map(|letter| {
            let client = game.make(&format!("mirabel{letter}"));
            game.types(client, "1");
            game.types(client, "inventory").text()
        });
        let has: Vec<String> = has.collect();
        game.end();
        has
    };
    let first = Game::start(Build::Normal);
    // The clock of the machine shows another second then.
    std::thread::sleep(std::time::Duration::from_millis(1_100));
    let second = Game::start(Build::Normal);
    let first = things(first);
    let kinds: BTreeSet<_> = first.iter().collect();
    assert!(kinds.len() > 1, "nothing comes by chance: {kinds:?}");
    assert_eq!(things(second), first);
}

// ---- compat/0100 ----

/// Each of these ended the server, or used memory that was not its own.
#[test]
fn nobody_crashes_the_game_from_the_line_editor() {
    let mut game = Game::start(Build::Sanitize);
    let before = game.sanitizer_reports();

    // compat/0101: the paper that somebody writes on is gone.
    game.start_again(1);
    let client = game.make("zorbane");
    game.types(client, "1");
    game.see("give zorbane 16"); // a quill
    game.see("give zorbane 18"); // a parchment
    game.types(client, "write parchment with quill");
    assert_eq!(game.types(client, "dear").text(), "02] ");
    game.see(&format!("do zorbane {}", hex(b"junk parchment")));
    let answer = game.types(client, "friend").text();
    assert!(
        answer.contains("You have nothing left to write on."),
        "{answer}"
    );

    let client = describing(&mut game);
    let answer = game.types(client, ".m").text();
    assert!(answer.contains("Used: [0]"), "{answer}");

    let client = describing(&mut game);
    for line in ["one", "two", "three", "four", "five"] {
        game.types(client, line);
    }
    let answer = game.types(client, ".d 5 2").text();
    assert_eq!(answer, "\n\r0 line(s) deleted.\n\r06] ");

    let client = describing(&mut game);
    game.types(client, "a");
    let long = "x".repeat(60);
    let mut answers = (0..6).map(|_| game.types(client, &format!(".i 1 {long}")).text());
    assert_eq!(answers.next().unwrap(), "\n\rLine inserted...\n\r03] ");
    assert_eq!(answers.last().unwrap(), "\n\rString too long.\n\r05] ");
    // 3 lines of 62 and one of 3: 51 are left.
    let answer = game.types(client, &format!(".r 4 {}", &long[..53])).text();
    assert_eq!(answer, "\n\rString too long.\n\r05] ");
    let answer = game.types(client, &format!(".r 4 {}", &long[..52])).text();
    assert_eq!(answer, "\n\r1 line(s) replaced.\n\r05] ");
    let answer = game.types(client, "b").text();
    assert!(
        answer.starts_with("String too long - Truncated.\n\r"),
        "{answer}"
    );

    let client = writing(&mut game, 2048);
    for _ in 0..600 {
        game.types(client, "");
    }
    let answer = game.types(client, ".l 598").text();
    assert!(answer.contains("598] \n\r"), "{answer}");
    game.types(client, ".i 1 first");
    let answer = game.types(client, ".d 600 601").text();
    assert!(answer.contains("2 line(s) deleted."), "{answer}");

    // A page, and the one after it; and a page of more than 4096 bytes.
    let client = writing(&mut game, 10_000);
    let line = "y".repeat(254);
    for _ in 0..30 {
        game.types(client, &line);
    }
    let answer = game.types(client, ".v 7").text();
    assert_eq!(answer.matches(&line).count(), 1, "{answer}");
    let mut pages = game.types(client, ".p").text();
    for _ in 0..2 {
        pages += &game.types(client, "").text();
    }
    let lines = pages.matches(&line[..200]).count();
    assert!((29..=31).contains(&lines), "{lines} of 30 lines: {pages}");

    assert_eq!(game.sanitizer_reports(), before);
    game.end();
}

/// `help lineeditor`, command by command.
#[test]
fn the_line_editor_does_what_its_help_says() {
    let mut both = Both::new(Game::start(Build::Normal));
    let deleted = "\n\r1 line(s) deleted.\n\r";
    let replaced = "\n\r1 line(s) replaced.\n\r";
    let inserted = "\n\rLine inserted...\n\r";
    let all = "one\n\rtwo\n\rthree\n\rfour\n\r";
    for (command, answer, text) in [
        (".l", " 1] one\n\r 2] two\n\r 3] three\n\r 4] four\n\r", all),
        (".l 2", " 2] two\n\r", all),
        (".l 2 3", " 2] two\n\r 3] three\n\r", all),
        (".l 3 9", " 3] three\n\r 4] four\n\r", all),
        (".l 3 2", "", all),
        (".v 4", "four\n\r", all),
        (".v 2 3", "two\n\rthree\n\r", all),
        (".p 4", "four\n\r", all),
        (".p 2 3", "two\n\rthree\n\r", all),
        (".d", deleted, "one\n\rtwo\n\rthree\n\r"),
        (".d 2", deleted, "one\n\rthree\n\rfour\n\r"),
        (".d 2 3", "\n\r2 line(s) deleted.\n\r", "one\n\rfour\n\r"),
        (
            ".i 3 x y",
            inserted,
            "one\n\rtwo\n\rx y\n\rthree\n\rfour\n\r",
        ),
        (".i x y", inserted, "one\n\rtwo\n\rthree\n\rx y\n\rfour\n\r"),
        (
            ".i 2 3 x",
            inserted,
            "one\n\r3 x\n\rtwo\n\rthree\n\rfour\n\r",
        ),
        (".i 2", inserted, "one\n\r\n\rtwo\n\rthree\n\rfour\n\r"),
        (".r 3 x y", replaced, "one\n\rtwo\n\rx y\n\rfour\n\r"),
        (".r x y", replaced, "one\n\rtwo\n\rthree\n\rx y\n\r"),
        (".r 2 3 x", replaced, "one\n\r3 x\n\rthree\n\rfour\n\r"),
        (".r 2", replaced, "one\n\r\n\rthree\n\rfour\n\r"),
    ] {
        both.start_again(1);
        let client = comes_new(&mut both, "zorbane", &["x"]);
        assert_eq!(both.at(client), Some(At::Menu));
        let types = |both: &mut Both, line: &str| {
            both.send(client, line.as_bytes());
            both.pulse();
        };
        types(&mut both, "2");
        assert_eq!(both.at(client), Some(At::Describing));
        for line in ["one", "two", "three", "four", command] {
            types(&mut both, line);
        }
        let said = both.seen.clients[&client].text();
        let prompt = format!("{:02}] ", text.matches("\n\r").count() + 1);
        assert_eq!(said, format!("{answer}{prompt}"), "{command}");
        types(&mut both, ".v");
        let shown = both.seen.clients[&client].text();
        assert_eq!(shown, format!("{text}{prompt}"), "{command}");

        types(&mut both, ".s");
        assert_eq!(both.at(client), Some(At::Menu));
        both.compare_saves(&["zorbane"]);
        let saved = unhex(&both.saved("zorbane")["description"]);
        assert_eq!(saved, text.as_bytes(), "{command}");
    }
    both.game.end();
}

// ---- compat/0101 ----

const BOARD: i64 = 399;

#[test]
fn who_dies_while_writing_or_reading_is_done_with_it() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let story = unhex(game.ask("texts")[2].strip_prefix("story ").unwrap());

    let writer = game.make("zorbane");
    game.types(writer, "1");
    game.see(&format!("place zorbane {BOARD}"));
    game.types(writer, "write hello");
    assert_eq!(game.types(writer, "line").text(), "02] ");
    game.see("kill zorbane");
    game.see("pulse");
    let menu = game.types(writer, "3");
    assert_eq!(menu.state, Some(state::MENU));
    assert!(menu.got == [ECHO_ON, &story].concat(), "{}", menu.text());

    let other = game.make("melkorin");
    game.types(other, "1");
    game.see(&format!("place melkorin {BOARD}"));
    let answer = game.types(other, "write foo").text();
    assert!(answer.contains("Write your message."), "{answer}");
    game.types(other, "@");
    let answer = game.types(other, "read 1").text();
    assert!(
        answer.contains("line\n\r"),
        "what was written stays: {answer}"
    );
    assert!(!answer.contains("3\n\r"), "{answer}");

    // The same for whoever has more pages to read.
    game.types(writer, "1");
    game.see(&format!(
        "page zorbane {}",
        hex("a line\n\r".repeat(50).as_bytes())
    ));
    game.see("kill zorbane");
    game.types(writer, "1");
    let answer = game.types(writer, "say hi").text();
    assert!(answer.contains("You say 'hi'"), "{answer}");
    game.end();
}

// ---- compat/0121 ----

/// One god writes on something, and another one takes it away: what the one types, and the other.
const GONE: [(&[&str], &str); 9] = [
    (&["load mob 1", "string char herald long"], "purge herald"),
    (
        &["load obj 18", "drop parchment", "string obj parchment long"],
        "purge parchment",
    ),
    (
        &[
            "load obj 18",
            "drop parchment",
            "string obj parchment description note",
        ],
        "purge parchment",
    ),
    (
        &[
            "load obj 18",
            "drop parchment",
            "string obj parchment description note",
        ],
        "string obj parchment delete-description note",
    ),
    (
        &["goto 3005", "rsave 3005 3005 area", "edit desc"],
        "rload 3005 3005 area",
    ),
    (
        &["goto 3005", "rsave 3005 3005 area", "edit extra sign"],
        "rload 3005 3005 area",
    ),
    (&["edit exit n 3005", "edit exdsc n"], "edit exit n -1"),
    (&["edit desc"], "edit desc A new description"),
    (&["edit extra sign"], "edit extra SIGN"),
];

/// Beginners who die look around where they wake up. A thing on the floor is shown as a text of a
/// page, which takes the place of what they were reading; without one they read on.
#[test]
fn whoever_wakes_up_elsewhere_may_read_on() {
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let client = both.connect("10.0.0.1");
    both.pulse();
    for line in [
        "zorbane", "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "", "", "1",
    ] {
        both.send(client, line.as_bytes());
        both.pulse();
    }
    let name = Name::saved(b"Zorbane".to_vec());
    let pages = "a line\n\r".repeat(100);
    for thing in [false, true] {
        both.page(&name, pages.as_bytes());
        both.write(&name, 24);
        both.pulse();
        both.take_out(&name, "kill");
        both.pulse();
        let reads_on = both.seen.clients[&client].text().ends_with("to exit ***");
        assert_eq!(reads_on, !thing);
        // Out of the text that they read, and out of the one that they write.
        for line in ["q", "@"] {
            both.send(client, line.as_bytes());
            both.pulse();
        }
        let drops = hex(b"drop shield");
        both.game.ask("give Zorbane 1100");
        both.game.ask(&format!("do Zorbane {drops}"));
        both.game.see("pulse");
    }
    both.game.end();
}

/// Whoever has typed a line and hung up is heard once more. The answer finds that nobody is there,
/// and ends the connection in that pulse, but what they have written is still theirs. A line that is
/// only added to it is answered with a prompt alone, which ends nothing.
#[test]
fn the_last_line_of_whoever_hangs_up_is_written() {
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let client = both.connect("10.0.0.1");
    both.pulse();
    for line in [
        "zorbane", "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "", "", "1",
    ] {
        both.send(client, line.as_bytes());
        both.pulse();
    }
    let name = Name::saved(b"Zorbane".to_vec());
    both.write(&name, 100);
    for line in ["one", "two"] {
        both.send(client, line.as_bytes());
        both.pulse();
    }
    both.send(client, b".l");
    both.hang_up(client);
    both.pulse();
    assert!(!both.controlled(&name), "{}", both.story());
    assert_eq!(both.bodies(), [name]);
    let written = both.game.ask(&format!("written {client}"));
    assert_eq!(written, [format!("text {}", hex(b"one\n\rtwo\n\r"))]);
    both.game.end();
}

#[test]
fn a_god_stops_writing_on_what_goes_away() {
    let mut game = Game::start(Build::Sanitize);
    let reports = game.sanitizer_reports();
    for (before, takes) in GONE {
        game.start_again(1);
        let [writer, other] = ["melkorin", "zorbane"].map(|name| {
            let client = game.make(name);
            game.types(client, "1");
            game.see(&format!("set {name} trust 9"));
            game.see(&format!("set {name} level 60"));
            client
        });
        let mut answer = String::new();
        for line in before {
            answer = game.types(writer, line).text();
        }
        assert!(answer.ends_with("01] "), "{before:?}: {answer}");
        assert_eq!(game.types(writer, "one").text(), "02] ");
        game.send(other, takes);
        let seen = game.see("pulse");
        let told = seen.clients[&writer].text();
        assert!(
            told.contains("You have nothing left to write on."),
            "{takes}: {told}, and the other reads {}",
            seen.clients[&other].text()
        );
        let answer = game.types(writer, "say hi").text();
        assert!(answer.contains("You say 'hi'"), "{takes}: {answer}");
    }
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

// ---- compat/0178 ----

const ADDRESS: &str = "10.0.0.7";

/// Somebody who has played before logs in from [`ADDRESS`], up to the menu or into their body.
fn comes_back(game: &mut Game, name: &str) -> u32 {
    let (client, _) = game.connect(ADDRESS);
    game.see("pulse");
    for line in [name, PASSWORD, ""] {
        game.types(client, line);
    }
    client
}

/// They make a character, and have played or not. Their link is lost.
fn makes(game: &mut Game, name: &str, plays: bool) {
    let client = game.make(name);
    if plays {
        assert_eq!(game.types(client, "1").state, Some(state::PLAYING));
    }
    game.see(&format!("hangup {client}"));
    game.see("pulse");
}

fn makes_a_god(game: &mut Game, name: &str) -> u32 {
    let god = game.make(name);
    game.types(god, "1");
    game.see(&format!("set {name} trust 9"));
    game.see(&format!("set {name} level 60"));
    god
}

fn enters(game: &mut Game, name: &str) -> u32 {
    let client = comes_back(game, name);
    assert_eq!(
        game.types(client, "1").state,
        Some(state::PLAYING),
        "{name}"
    );
    client
}

/// The server keeps a list of who comes from the same address, and looks there for everybody from
/// that address when somebody enters. Whoever is not in it ended the server. So whoever gets a new
/// name while their link is lost has to stay in it.
#[test]
fn a_new_name_is_known_at_the_same_address() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let god = makes_a_god(&mut game, "melkorin");
    makes(&mut game, "korbath", true);
    game.see("gone korbath");
    makes(&mut game, "zorbane", true);
    let told = game.types(god, "string char zorbane name azure").text();
    assert!(told.contains("changed the name of a player"), "{told}");
    let client = comes_back(&mut game, "azure");
    assert!(game.types(client, "say hi").text().contains("You say 'hi'"));
    enters(&mut game, "korbath");
    // All were made at the address of the god.
    let all = ["azure", "korbath", "melkorin"];
    assert_eq!(together(&game, "azure"), all);
    game.end();
}

/// Who is in the same group of that list as `name`, in order. Everybody is in one group only.
fn together(game: &Game, name: &str) -> Vec<String> {
    let list = std::fs::read_to_string(game.lib().join("trackchar.list")).unwrap();
    let mut groups: Vec<Vec<String>> = Vec::new();
    for line in list.lines() {
        match line.split(' ').next().unwrap() {
            "---" => groups.push(Vec::new()),
            word if word.starts_with(['*', '$']) => {}
            word => groups.last_mut().unwrap().push(word.to_ascii_lowercase()),
        }
    }
    let mut with: Vec<_> = groups
        .into_iter()
        .filter(|group| group.iter().any(|one| one == name))
        .collect();
    assert_eq!(with.len(), 1, "groups with {name}: {with:?}");
    let mut group = with.remove(0);
    group.sort();
    group
}

// ---- compat/0218 ----

/// Whom a god loads who has never entered the game was not in the list either. All who play through
/// the web come from one address, so here are several of them, in the list and not.
#[test]
fn whoever_is_loaded_is_known_at_the_same_address() {
    let mut game = Game::start(Build::Sanitize);
    let reports = game.sanitizer_reports();
    game.start_again(1);
    let god = makes_a_god(&mut game, "melkorin");
    for (name, plays) in [
        ("korbath", true),
        ("azure", true),
        ("zorbane", false),
        ("quillon", false),
    ] {
        makes(&mut game, name, plays);
        if plays {
            game.see(&format!("gone {name}"));
        }
    }
    enters(&mut game, "azure");
    for name in ["zorbane", "quillon"] {
        game.types(god, &format!("load player {name}"));
        let client = comes_back(&mut game, name);
        assert_eq!(game.types(client, "look").state, Some(state::PLAYING));
    }
    enters(&mut game, "korbath");
    let new = game.make("wendel");
    assert_eq!(game.types(new, "1").state, Some(state::PLAYING));
    // Those who have played were made at the address of the god, and so was the last one.
    let all = [
        "azure", "korbath", "melkorin", "quillon", "wendel", "zorbane",
    ];
    assert_eq!(together(&game, "zorbane"), all);
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

// ---- compat/0224 ----

/// Four who have played and are not in the game, each in a group of their own: korbath and azure,
/// korbath and zorbane, azure and quillon are not the same people, a god has said.
fn four_groups() -> (Game, u32) {
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let god = makes_a_god(&mut game, "melkorin");
    for name in ["korbath", "azure", "zorbane", "quillon"] {
        makes(&mut game, name, true);
        game.types(god, &format!("find !disconnect {name}"));
        game.see(&format!("gone {name}"));
    }
    for (one, other) in [
        ("korbath", "azure"),
        ("korbath", "zorbane"),
        ("azure", "quillon"),
    ] {
        game.types(god, &format!("find !ignore {one} {other}"));
    }
    assert_eq!(ignored(&mut game, god, "azure"), ["korbath", "quillon"]);
    (game, god)
}

/// The groups that this one is not the same people as, each by the last who came into it.
fn ignored(game: &mut Game, god: u32, name: &str) -> Vec<String> {
    let told = game.types(god, &format!("find {name}")).text();
    let lines = told.lines().map(str::trim);
    let mut names: Vec<_> = lines
        .filter_map(|line| line.strip_prefix('-')?.strip_suffix("'s group"))
        .map(str::to_ascii_lowercase)
        .collect();
    names.sort();
    names
}

/// Whoever ignored a group ignores the one that it has become a part of.
#[test]
fn a_group_that_joins_another_is_still_ignored() {
    let (mut game, god) = four_groups();
    let reports = game.sanitizer_reports();
    enters(&mut game, "quillon");
    enters(&mut game, "korbath");
    assert_eq!(together(&game, "korbath"), ["korbath", "quillon"]);
    assert_eq!(ignored(&mut game, god, "korbath"), ["azure", "zorbane"]);
    for other in ["azure", "zorbane"] {
        assert_eq!(ignored(&mut game, god, other).len(), 1, "{other}");
    }
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

/// The last of a group is deleted, and nobody ignores it any more. The others stay ignored.
#[test]
fn a_group_without_anybody_is_forgotten() {
    let (mut game, god) = four_groups();
    let reports = game.sanitizer_reports();
    let client = comes_back(&mut game, "korbath");
    for line in ["5", "y"] {
        game.types(client, line);
    }
    assert_eq!(ignored(&mut game, god, "azure"), ["quillon"]);
    assert_eq!(ignored(&mut game, god, "zorbane"), [""; 0]);
    assert_eq!(ignored(&mut game, god, "quillon"), ["azure"]);
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

#[test]
fn a_name_that_nobody_has_ignores_nobody() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let god = makes_a_god(&mut game, "melkorin");
    let told = game.types(god, "find !ignore qwerl all").text();
    assert!(told.contains("Couldn't find either qwerl"), "{told}");
    game.end();
}

/// The first in the list has no save any more, and nothing is known of them. The next one is not in
/// their group, and the server starts.
#[test]
fn a_list_with_somebody_who_is_gone_is_read() {
    let mut game = Game::start(Build::Sanitize);
    let reports = game.sanitizer_reports();
    game.start_again(1);
    makes(&mut game, "korbath", true);
    let list = game.lib().join("trackchar.list");
    let known = "---\nKorbath 1 0 1000000000 10.0.0.1\n**\n";
    for lost in [
        "---\nNobody 0 0 0 \n**\n",
        "---\nNobody 0 0 0 \n---\nNeither 0 0 0 \n",
    ] {
        for text in [format!("{lost}{known}$\n"), format!("{known}{lost}$\n")] {
            std::fs::write(&list, &text).unwrap();
            game.crash();
            makes(&mut game, "azure", true);
            assert_eq!(together(&game, "korbath"), ["korbath"], "{text}");
            let list = std::fs::read_to_string(&list).unwrap();
            assert!(
                !list.contains("Nobody") && !list.contains("Neither"),
                "{list}"
            );
            assert!(
                list.contains("Korbath 1 0 1000000000 10.0.0.1\n**\n"),
                "{list}"
            );
            game.see("gone azure");
            let client = comes_back(&mut game, "azure");
            for line in ["5", "y"] {
                game.types(client, line);
            }
        }
    }
    assert_eq!(game.sanitizer_reports(), reports);
    game.end();
}

// ---- compat/0132 ----

/// They log in with this password on both servers. Whether that lets them in.
fn both_let_in(both: &mut Both, name: &Name, typed: &str) -> (u32, bool) {
    let client = both.connect("10.0.0.2");
    both.pulse();
    for line in [name.as_bytes(), typed.as_bytes()] {
        both.send(client, line);
        both.pulse();
    }
    (client, both.at(client) == Some(At::News))
}

/// Every kind of hash that can be in a save, with the right password and with a wrong one. The
/// server makes only the first, and `chpwd` keeps ten letters of it.
#[test]
fn a_password_opens_only_its_own_hash() {
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let client = both.connect("10.0.0.1");
    both.pulse();
    for line in [
        "zorbane", "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "",
    ] {
        both.send(client, line.as_bytes());
        both.pulse();
    }
    both.hang_up(client);
    both.pulse();
    let name = Name::saved(b"Zorbane".to_vec());

    let mut of = |salt: &str| both.game.crypt(PASSWORD.as_bytes(), salt.as_bytes());
    let made = of("Zo");
    assert_eq!(made.len(), 13);
    let newer = [
        "$1$abcdefgh$",
        "$6$abcdefgh$",
        "$2b$05$abcdefghijklmnopqrstuu",
    ]
    .map(&mut of);
    let mut hashes = vec![(made.clone(), true)];
    let cut = |length: usize| (made[..length].to_vec(), length >= 10);
    hashes.extend([0, 1, 2, 9, 10, 12].map(cut));
    hashes.push(([b"!!", &made[2..]].concat(), false));
    hashes.push((b"*0".to_vec(), false));
    hashes.extend(newer.map(|hash| (hash, false)));
    for (hash, has_one) in hashes {
        for (typed, right) in [(PASSWORD, true), ("another", false)] {
            let shown = String::from_utf8_lossy(&hash).into_owned();
            // From the login, and from somebody who has the character at the menu.
            both.rehash(&name, &hash);
            let (client, is_in) = both_let_in(&mut both, &name, typed);
            assert_eq!(is_in, has_one && right, "{typed} for {shown:?}");
            both.hang_up(client);
            both.pulse();

            both.rehash(&name, &made);
            let (first, is_in) = both_let_in(&mut both, &name, PASSWORD);
            assert!(is_in);
            both.rehash(&name, &hash);
            let (second, is_in) = both_let_in(&mut both, &name, typed);
            assert_eq!(is_in, has_one && right, "{typed} for {shown:?} of another");
            assert_eq!(both.at(first).is_none(), is_in);
            for client in [first, second] {
                if both.at(client).is_some() {
                    both.hang_up(client);
                }
            }
            both.pulse();
        }
    }
    both.game.end();
}

#[test]
fn a_new_password_from_a_god_opens_the_save() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    for name in ["zorbane", "melkorin"] {
        let client = game.make(name);
        game.types(client, "1");
    }
    let [player, god] = [1, 2];
    game.see("set melkorin trust 9");
    game.see("set melkorin level 60");
    game.types(player, "quit");
    game.ask(&format!("hangup {player}"));
    game.see("pulse");
    const REFUSED: &str = "The password could not be changed.";
    let hash = game.saved("zorbane")["hash"].clone();
    // No new file can be made where this is.
    let in_the_way = game.lib().join("players.d/z/zorbane.tmp");
    fs::create_dir(&in_the_way).unwrap();
    let said = game.types(god, "chpwd zorbane lost").text();
    assert!(said.contains(REFUSED), "{said}");
    assert_eq!(game.saved("zorbane")["hash"], hash);
    fs::remove_dir(&in_the_way).unwrap();
    let said = game.types(god, "chpwd zorbane another").text();
    assert!(!said.contains(REFUSED), "{said}");
    assert_eq!(game.saved("zorbane")["hash"].len(), 10);
    for (typed, opens) in [(PASSWORD, false), ("another", true)] {
        let (client, _) = game.connect("10.0.0.2");
        game.see("pulse");
        game.types(client, "zorbane");
        let answer = game.types(client, typed).text();
        assert_eq!(answer.contains("Wrong password."), !opens, "{answer}");
        game.ask(&format!("hangup {client}"));
        game.see("pulse");
    }
    game.end();
}

// ---- compat/0102 ----

/// Somebody connects and types this name and password.
fn log_in(game: &mut Game, name: &str) -> (u32, Client) {
    let (client, _) = game.connect("10.0.0.2");
    game.see("pulse");
    game.types(client, name);
    (client, game.types(client, PASSWORD))
}

#[test]
fn whom_a_god_turns_away_stays_away() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let victim = game.make("zorbane");
    game.types(victim, "1");
    let god = game.make("melkorin");
    game.types(god, "1");
    game.see("set melkorin trust 9");
    game.see("set melkorin level 60");

    game.send(god, "deny zorbane");
    let seen = game.see("pulse");
    assert_eq!(seen.clients[&victim].state, None);
    let answer = seen.clients[&victim].text();
    assert!(
        answer.contains("You have been Denied Access. Bye."),
        "{answer}"
    );
    let denied = "\n\rYou have been denied access.\n\r";
    let (_, answer) = log_in(&mut game, "zorbane");
    assert_eq!(
        (answer.state, answer.got),
        (None, [ECHO_ON, denied.as_bytes()].concat())
    );
    // Without a body it is the save that says so.
    game.see("gone zorbane");
    let (client, _) = log_in(&mut game, "zorbane");
    game.types(client, "");
    let answer = game.types(client, "1");
    assert_eq!(
        (answer.state, answer.got),
        (None, [ECHO_ON, denied.as_bytes()].concat())
    );

    let victim = game.make("korbath");
    game.types(victim, "1");
    game.types(god, "meteor korbath");
    let mut seen = game.see("pulse");
    for _ in 0..12 {
        seen = game.see("hour");
    }
    assert!(seen.bodies.iter().all(|body| body.name != "Korbath"));
    assert_eq!(game.saved("korbath").len(), 0);
    game.end();
}

// ---- compat/0103 ----

#[test]
fn nobody_is_led_into_a_dead_end_at_the_login() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    // A name of one letter, twice: to make it, and to come back.
    let client = game.make("q");
    assert_eq!(game.types(client, "1").state, Some(state::PLAYING));
    assert_eq!(
        game.saved("q")["hash"],
        game.ask("hash 736563726574 5151")[0]
    );
    game.see("hangup 1");
    game.see("pulse");
    let (client, answer) = log_in(&mut game, "q");
    assert_eq!(answer.state, Some(state::PLAYING));

    // Choice 6 is for whoever was saved in the world and not at an inn.
    game.see("gone q");
    game.types(client, "0");
    let elsewhere = |game: &mut Game| {
        let (client, _) = log_in(game, "q");
        game.types(client, "");
        game.types(client, "6");
        (client, game.types(client, "1"))
    };
    let (client, answer) = elsewhere(&mut game);
    assert_eq!(answer.state, Some(state::PLAYING), "{}", answer.text());
    game.see("place q 3008");
    game.see("pulse");
    assert_eq!(game.types(client, "rent").state, Some(state::MENU));
    game.types(client, "0");
    let (_, answer) = elsewhere(&mut game);
    assert_eq!(answer.state, Some(state::MENU));
    assert!(
        answer
            .text()
            .contains("only valid when you have been auto-saved")
    );

    // Who types a name that somebody is making a character with.
    let (client, _) = game.connect("10.0.0.1");
    game.see("pulse");
    game.types(client, "zorbane");
    for (password, told) in [
        ("foo", "Illegal password.  Please contact an imp.\n\r"),
        ("", "Sorry zero length password is illegal.\n\r"),
    ] {
        let (other, _) = game.connect("10.0.0.2");
        game.see("pulse");
        game.types(other, "zorbane");
        let answer = game.types(other, password);
        let got = [ECHO_ON, told.as_bytes()].concat();
        assert_eq!((answer.state, answer.got), (None, got));
    }

    // Who has asked the gods for the last time to be let in.
    game.ask("door newcomers 1");
    for line in ["y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "", ""] {
        assert!(game.types(client, line).state.is_some());
    }
    let answer = game.types(client, "");
    assert_eq!(answer.state, None);
    assert!(answer.text().ends_with("Goodbye."), "{}", answer.text());
    game.end();
}

/// Somebody takes over a character while another connection has no name: its player said no when
/// asked whether the name is right, or cannot come in, or waits to take over a character that
/// somebody is still making.
#[test]
fn whoever_takes_over_can_be_beside_somebody_without_a_name() {
    let mut game = Game::start(Build::Normal);
    for (seed, nameless) in ["says no", "is refused", "takes over"].iter().enumerate() {
        game.start_again(seed as u64);
        let old = game.make("zorbane");
        for client in [2, 3] {
            game.connect("10.0.0.2");
            game.see("pulse");
            match *nameless {
                "says no" => {
                    game.types(client, "korbath");
                    assert_eq!(game.types(client, "n").state, Some(state::NAME));
                }
                "is refused" => {
                    game.ask("door locked 1");
                    assert_eq!(game.types(client, "korbath").state, Some(state::REFUSED));
                }
                _ => {
                    game.types(client, "korbath");
                }
            }
        }
        let (client, _) = game.connect("10.0.0.3");
        game.see("pulse");
        game.types(client, "zorbane");
        game.send(client, &format!("{PASSWORD}\n"));
        let seen = game.see("pulse");
        assert_eq!(seen.clients[&client].state, Some(state::NEWS), "{nameless}");
        assert_eq!(seen.clients[&old].state, None, "{nameless}");
        for client in [2, 3] {
            assert!(seen.clients[&client].state.is_some(), "{nameless}");
        }
    }
    game.end();
}

// ---- game::session ----

/// No connections here. For a connection in Both, the session itself is handed the
/// greeting read by the C++ driver. Here both servers have to choose it and read it.
#[test]
fn greetings_follow_the_files() {
    let mut game = Game::start(Build::Normal);
    let lib = game.lib();
    let dir = lib.join("greeting");
    if dir.exists() {
        fs::rename(&dir, lib.join("old-greetings")).unwrap();
    }
    fs::create_dir(&dir).unwrap();
    let first = dir.join("1");
    let second = dir.join("2");
    fs::write(&first, b"Welcome!\n\n").unwrap();
    fs::write(&second, b"The other one.\n").unwrap();

    let files = server::files::Files::of(&lib);
    let mut order = game::world::template::Greetings::default();
    let mut compare = || {
        let reply = game.ask("greeting");
        let there = unhex(reply[0].strip_prefix("greeting ").unwrap());
        let (here, _) = files.greet(&mut order);
        assert!(here.as_bytes() == there, "the next greeting differs");
    };
    compare();
    fs::write(&second, b"Tonight!\nTomorrow").unwrap();
    compare();
    fs::write(&first, b"A change.\n").unwrap();
    compare(); // no third one
    fs::remove_file(&second).unwrap();
    fs::remove_file(&first).unwrap();
    compare(); // neither the second nor the first
    let long = vec![b'x'; 8 * 4096];
    fs::write(&second, &long).unwrap();
    compare(); // the second one is tried again, with room for part of it
    fs::write(&first, &long).unwrap();
    compare(); // too long on returning to the first, which leaves it empty
    game.end();
}

/// Entry by entry, in the same order: what each race asks for, changes and can be, and what each
/// class asks for.
#[test]
fn the_tables_of_new_characters_are_the_servers() {
    let mut game = Game::start(Build::Normal);
    let theirs = game.ask("making");
    game.end();
    let words =
        |numbers: &[i32]| -> String { numbers.iter().map(|number| format!(" {number}")).collect() };
    let mut ours = Vec::new();
    for race in &RACES {
        let rolls: Vec<i32> = race.rolls.iter().flat_map(|(a, b)| [*a, *b]).collect();
        let sizes = race.sizes.iter().flat_map(|Size(a, b, c)| [*a, *b, *c]);
        ours.push(format!(
            "race {} {}{}{} {}{}",
            race.number,
            hex(race.name.as_bytes()),
            words(&rolls),
            words(&race.changes),
            race.alignments,
            words(&sizes.collect::<Vec<_>>()),
        ));
        for Choice(name, classes) in race.classes {
            ours.push(format!("may-be {} {}", classes.0, hex(name.as_bytes())));
        }
    }
    for needs in &CLASSES {
        ours.push(format!("class {}{} {}", needs.0, words(&needs.1), needs.2));
    }
    assert_eq!(ours, theirs);
}

/// The players of a history, and what they know.
struct Players {
    both: Both,
    /// The password that opens each character.
    opens: BTreeMap<String, &'static str>,
    /// The client of a god.
    gods: Option<u32>,
    /// What each client has typed as a name, and as a new password.
    typed: BTreeMap<u32, (String, &'static str)>,
}

const NAMES: [&str; 4] = ["zorbane", "MELKORIN", "q", "korbathxyzabcdef"];
const PASSWORDS: [&str; 3] = ["secret", "a", "tenletters"];
/// What fits nowhere in particular, or somewhere by chance.
const ODD: [&str; 24] = [
    "",
    " ",
    "y",
    "N",
    "?",
    "r",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "99",
    "4294967297",
    "1.5",
    ".",
    "elevenchars",
    "GET / HTTP/1.1",
    "ann",
    "Zorbane",
    "zorbane2",
    "seventeenletterss",
];
const WRITTEN: [&str; 20] = [
    "a line",
    "",
    "more@",
    "@",
    ".l",
    ".l 2",
    ".p",
    ".v 1 2",
    ".d",
    ".d 1",
    ".i 1 first",
    ".r 2 other",
    ".m",
    ".s",
    ".x",
    ".h",
    ".h 1 2",
    ".H 1 2 3 rent",
    ".? 0 2 rent",
    "twenty letters of it, and as many again, and then as many as before to fill it",
];
/// A room with a receptionist.
const INN: i64 = 3008;
const GODLY: [&str; 12] = [
    "auth NAME yes",
    "auth NAME no",
    "auth NAME wait  a bit",
    "auth all yes",
    "auth all no",
    "auth all ask",
    "auth all ask",
    "auth list",
    "deny NAME",
    "load player NAME",
    "load player NAME",
    "quit",
];
const HOSTS: [&str; 3] = ["10.0.0.1", "10.0.0.2", "192.168.7.7"];

/// What leads on, and nothing odd.
const STRAIGHT_ON: u8 = 255;

/// One step of a history: what happens, to whom, and two numbers more.
type Act = (u8, u8, u8, u8);

impl Players {
    fn new(both: Both) -> Players {
        Players {
            both,
            opens: BTreeMap::new(),
            gods: None,
            typed: BTreeMap::new(),
        }
    }

    /// A new world, and up to two characters that are made and led into it.
    fn start_again(&mut self, seed: u64) {
        self.both.start_again(seed);
        let nobody_yet = seed % 6 == 4;
        self.both.starts_with(Door {
            locked: false,
            lawful: false,
            // Then they are let in without being asked for.
            newcomers: if nobody_yet {
                Newcomers::Asked
            } else {
                Newcomers::Welcome
            },
            passwords: seed % 6 != 5,
            nobody_yet,
        });
        self.opens.clear();
        self.typed.clear();
        self.gods = None;
        for made in 0..(seed % 3) as u8 {
            self.both.connect(HOSTS[0]);
            self.pulse();
            let client = u32::from(made) + 1;
            for _ in 0..20 {
                if matches!(self.both.at(client), Some(At::Playing) | None) {
                    break;
                }
                let line = self.line(client, STRAIGHT_ON, made);
                self.both.send(client, &line);
                self.pulse();
            }
        }
        if seed % 5 < 2
            && let Some(first) = self.both.bodies().first()
        {
            self.both.make_god(first);
            self.gods = self.both.controller(first);
        }
    }

    /// What this client types: mostly what leads on.
    fn line(&mut self, client: u32, a: u8, b: u8) -> Vec<u8> {
        let pick = |from: &[&'static str]| from[usize::from(b) % from.len()];
        let typed = self.typed.entry(client).or_default();
        let line: &str = match self.both.at(client) {
            Some(At::Describing) => pick(&WRITTEN),
            _ if a < 40 => pick(&ODD),
            Some(At::Name) => pick(&NAMES),
            // Some never know the password.
            Some(At::Password) if client % 4 == 3 || a < 70 => "wrong",
            Some(At::Password | At::TakeOver) => {
                let name = typed.0.to_ascii_lowercase();
                self.opens.get(&name).copied().unwrap_or("wrong")
            }
            Some(At::NewName | At::Deleting) => "y",
            Some(At::NewPassword | At::ChangePassword) => pick(&PASSWORDS),
            Some(At::Retype | At::RetypeChange) => typed.1,
            Some(At::Race | At::Class | At::Behavior) => pick(&["1", "2", "3", "4", "5"]),
            Some(At::Sex) => pick(&["m", "F"]),
            Some(At::Menu) => pick(&["1", "1", "1", "2", "3", "4", "5", "5", "6", "6", "0"]),
            Some(At::City) => pick(&["1", "2", "1", "3"]),
            Some(At::Playing) if self.gods == Some(client) => {
                let name = NAMES[usize::from(a) % NAMES.len()].to_ascii_lowercase();
                let line = pick(&GODLY).replace("NAME", &name);
                // One who turns themselves out is no use any more.
                let own = line == format!("deny {}", typed.0.to_ascii_lowercase());
                return if own { Vec::new() } else { line.into_bytes() };
            }
            Some(At::Playing) => pick(&["say hi", "quit", "", "look", ".l", ".h 1 2", "@"]),
            Some(At::Approval | At::News | At::Refused) | None => "",
        };
        line.as_bytes().to_vec()
    }

    fn act(&mut self, (what, who, a, b): Act) {
        let clients = self.both.clients();
        let client = clients
            .get(usize::from(who) % clients.len().max(1))
            .copied();
        let bodies = self.both.bodies();
        let body = bodies.get(usize::from(who) % bodies.len().max(1));
        match what {
            0..25 => {
                let host = HOSTS[usize::from(a) % HOSTS.len()];
                let client = self.both.connect(host);
                if b % 4 == 0 {
                    self.pulse();
                    self.both.speaks_gmcp(client);
                }
            }
            25..210 => {
                let Some(client) = client else { return };
                let line = self.line(client, a, b);
                self.both.send(client, &line);
                // Now and then somebody else does something in the same pulse.
                if what < 50 {
                    return;
                }
            }
            210..220 => {
                let Some(client) = client else { return };
                self.both.hang_up(client);
                cover(self.both.waits(client), "gone with a line");
            }
            220..222 => {
                if let Some(body) = body.filter(|body| self.both.controlled(body)) {
                    self.both.tear(body);
                }
            }
            222..225 => {
                let Some(body) = body else { return };
                self.both
                    .take_out(body, if a < 128 { "kill" } else { "gone" });
            }
            225..232 => {
                let Some(body) = body.filter(|body| self.both.controlled(body)) else {
                    return;
                };
                if a < 128 {
                    let lines = "$CRa line of it\n\r".repeat(usize::from(b));
                    self.both.page(body, lines.as_bytes());
                    cover(true, "has pages to read");
                } else {
                    self.both.write(body, usize::from(b) * 2);
                    cover(true, "writes in the game");
                }
            }
            232..236 => {
                let Some(body) = body else { return };
                let Some(client) = self.both.controller(body) else {
                    return;
                };
                // They heal while they are away, but not if they only wait at the menu.
                self.both.place(body, INN);
                self.both.hurt(body);
                self.both.send(client, b"rent");
                self.pulse();
                self.both.wait(3600);
                self.pulse();
                if a < 128 {
                    self.comes_again(client);
                } else {
                    self.both.send(client, b"1");
                }
            }
            236..238 => {
                let Some(body) = body else { return };
                // Until everybody has read what happened to them under the old name.
                self.pulse();
                self.pulse();
                let new = NAMES[usize::from(a) % NAMES.len()];
                self.is_renamed(body, new);
            }
            238..240 => {
                let Some(body) = body else { return };
                let of = [COLOR, COMPACT, CONTINUOUS, DENIED, 0, COLOR | COMPACT];
                self.both.set_flags(body, of[usize::from(a) % of.len()]);
            }
            240..244 => {
                // Rather that of somebody at the menu, who will want to play.
                let clients = self.both.clients().into_iter();
                let mut at_menu = clients.filter(|client| self.both.at(*client) == Some(At::Menu));
                let client = at_menu.next_back();
                let name = match client {
                    Some(client) => self.typed[&client].0.clone(),
                    None => NAMES[usize::from(who) % NAMES.len()].to_owned(),
                };
                self.both.spoil(&name);
                if let Some(client) = client {
                    self.both.send(client, b"1");
                }
            }
            244..250 => {
                self.both.lock(a % 4 == 3);
                let all = [Newcomers::Welcome, Newcomers::Asked, Newcomers::Refused];
                self.both.authorize_all(all[usize::from(b) % 3]);
                if a < 128 {
                    self.somebody_comes(b);
                }
            }
            250 => self.both.ban("192.168"),
            251..=253 => {
                let Some(body) = body else { return };
                let client = self.both.controller(body);
                self.both.protect(body, a < 192);
                if let Some(client) = client.filter(|_| b < 128) {
                    self.both.send(client, b"quit");
                    self.pulse();
                    self.both.send(client, b"5");
                }
            }
            254.. => {
                // Where others see it, one loses their link, or somebody takes them over.
                let Some(body) = body else { return };
                let Some(client) = self.both.controller(body) else {
                    return;
                };
                for body in &bodies {
                    self.both.place(body, INN);
                }
                if a < 128 {
                    self.both.hang_up(client);
                } else {
                    let name = String::from_utf8_lossy(body.as_bytes()).into_owned();
                    self.logs_in(&name);
                }
            }
        }
        self.pulse();
    }

    /// Whoever plays goes on under the new name, and whoever was asked for the password to the old
    /// one finds nobody there.
    fn is_renamed(&mut self, body: &Name, new: &str) {
        let old = String::from_utf8_lossy(body.as_bytes()).to_ascii_lowercase();
        if !self.both.bodies().contains(body) || !self.both.rename(body, new) {
            cover(true, "keeps the name");
            return;
        }
        let new = new.to_ascii_lowercase();
        if old == new {
            return;
        }
        let renamed = Name::saved(new.clone().into_bytes());
        cover(true, "has another name");
        cover(
            !self.both.controlled(&renamed),
            "has another name without a link",
        );
        if let Some(client) = self.both.controller(&renamed) {
            self.typed.entry(client).or_default().0.clone_from(&new);
        }
        if let Some(password) = self.opens.remove(&old) {
            self.opens.insert(new, password);
        }
    }

    /// Somebody at the door as it is now, up to the menu or for as long as they are let in.
    fn somebody_comes(&mut self, name: u8) {
        let client = self.both.connect(HOSTS[0]);
        self.pulse();
        for _ in 0..12 {
            if matches!(self.both.at(client), Some(At::Menu | At::Playing) | None) {
                return;
            }
            let line = self.line(client, STRAIGHT_ON, name);
            self.both.send(client, &line);
            self.pulse();
        }
    }

    /// Whoever is at the menu goes, and logs in and plays again.
    fn comes_again(&mut self, client: u32) {
        if self.both.at(client) != Some(At::Menu) {
            return;
        }
        let name = self.typed[&client].0.clone();
        self.both.hang_up(client);
        self.pulse();
        let client = self.logs_in(&name);
        for line in ["", "1"] {
            self.both.send(client, line.as_bytes());
            self.pulse();
        }
    }

    /// Somebody new, with the right name and password.
    fn logs_in(&mut self, name: &str) -> u32 {
        let password = self.opens.get(&name.to_ascii_lowercase()).copied();
        let client = self.both.connect(HOSTS[0]);
        self.pulse();
        for line in [name, password.unwrap_or("")] {
            self.both.send(client, line.as_bytes());
            self.pulse();
        }
        client
    }

    fn pulse(&mut self) {
        self.both.pulse();
        self.both.compare_saves(&NAMES);
        for step in std::mem::take(&mut self.both.steps) {
            self.note(&step);
        }
        for event in self.both.events() {
            cover(true, *event);
        }
    }

    /// What it means for what the players know that this line was answered.
    fn note(&mut self, step: &Step) {
        let (before, after) = (step.before, step.after);
        let line = String::from_utf8(step.line.clone()).unwrap();
        let line = line.trim_start();
        let typed = self.typed.entry(step.client).or_default();
        let name = typed.0.to_ascii_lowercase();
        if let Some(at) = after {
            cover(true, format!("{at:?}"));
        }
        if before.is_none() {
            cover(true, "a line of a connection that is gone");
        }
        let door = self.both.door();
        match (before, after) {
            (Some(At::Name), Some(At::News | At::Playing)) => cover(true, "a name is enough"),
            (Some(At::Name), Some(At::Refused)) => {
                let new = !line.contains('/') && !self.both.has_save(line);
                cover(door.locked && new, "the lock keeps a newcomer out");
            }
            (Some(At::News), Some(At::Refused) | None) => {
                cover(door.locked, "the lock keeps a player out");
            }
            (Some(At::Menu), Some(At::Menu)) => cover(line == "5", "may not be deleted"),
            _ => (),
        }
        match (before, after) {
            (Some(At::Name), _) => line.clone_into(&mut typed.0),
            (Some(At::NewPassword | At::ChangePassword), _) => {
                let known = PASSWORDS.iter().chain(&ODD).find(|p| **p == line);
                typed.1 = known.copied().unwrap_or("");
            }
            (Some(At::Approval), Some(At::News)) => {
                let first = door.nobody_yet && door.newcomers != Newcomers::Welcome;
                cover(first, "nobody was there yet");
                self.opens.insert(name, typed.1);
            }
            (Some(At::RetypeChange), Some(At::Menu)) => {
                cover(true, "another password");
                self.opens.insert(name, typed.1);
            }
            (Some(At::TakeOver), Some(At::Playing)) => cover(true, "takes over a body"),
            (Some(At::TakeOver), Some(At::News)) => cover(true, "takes over a login"),
            (Some(At::Password), Some(At::Playing)) => cover(true, "back to a body"),
            (Some(At::Deleting), None) => cover(true, "deleted"),
            (Some(At::Password), Some(At::Refused)) => cover(true, "too many wrong passwords"),
            (Some(At::Menu), None) if line == "1" => cover(true, "is not let in"),
            (Some(At::City), Some(At::Playing)) => cover(true, "starts elsewhere"),
            (Some(At::Menu), Some(At::Playing)) => {
                let mut bodies = self.both.seen.bodies.iter();
                let body = bodies.find(|body| body.by == Some(step.client));
                cover(
                    body.is_some_and(|body| body.room == INN),
                    "starts at an inn",
                );
            }
            _ => (),
        }
    }
}

/// What a history gets to.
const OUTCOMES: [&str; 46] = [
    "has another name",
    "has another name without a link",
    "keeps the name",
    "gone with a line",
    "a line of a connection that is gone",
    "has pages to read",
    "writes in the game",
    "another password",
    "takes over a body",
    "takes over a login",
    "back to a body",
    "deleted",
    "too many wrong passwords",
    "is not let in",
    "starts elsewhere",
    "starts at an inn",
    "recovers in a rented room",
    "does not recover at the menu",
    "others read of a lost link",
    "others read of a takeover",
    "asks for help while writing",
    "may not be deleted",
    "a name is enough",
    "nobody was there yet",
    "the lock keeps a newcomer out",
    "the lock keeps a player out",
    // The stages.
    "Name",
    "Password",
    "TakeOver",
    "NewName",
    "NewPassword",
    "Retype",
    "Race",
    "Sex",
    "Class",
    "Behavior",
    "Approval",
    "News",
    "Menu",
    "Describing",
    "ChangePassword",
    "RetypeChange",
    "Deleting",
    "City",
    "Playing",
    "Refused",
];

/// Somebody new comes to the menu, and types these lines there.
fn comes_new(both: &mut Both, name: &str, more: &[&str]) -> u32 {
    comes_new_from("10.0.0.1", both, name, more)
}

fn comes_new_from(host: &str, both: &mut Both, name: &str, more: &[&str]) -> u32 {
    let client = both.connect(host);
    both.pulse();
    let new = ["y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", ""];
    for line in [&[name], &new[..], more].concat() {
        both.send(client, line.as_bytes());
        both.pulse();
    }
    client
}

/// Somebody whom a god loads before they have ever played can die. Then the gold that they were made
/// with goes to their bank, as with everybody who dies. Where beginners are, they keep it.
#[test]
fn whoever_dies_before_they_have_played_has_their_gold_in_the_bank() {
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let god = comes_new(&mut both, "melkorin", &["1"]);
    both.make_god(&Name::saved(b"Melkorin".to_vec()));
    let player = comes_new(&mut both, "zorbane", &[]);
    assert_eq!(both.at(player), Some(At::Menu));
    both.hang_up(player);
    both.pulse();
    let made: i32 = both.saved("zorbane")["gold"].parse().unwrap();
    assert!((15_000..=25_000).contains(&made));
    both.compare_saves(&["zorbane"]);

    let say = |both: &mut Both, line: &str| {
        both.send(god, line.as_bytes());
        both.pulse();
    };
    say(&mut both, "load player zorbane");
    both.compare_saves(&["zorbane"]);
    let name = Name::saved(b"Zorbane".to_vec());
    both.take_out(&name, "kill");
    assert_eq!(both.saved("zorbane")["gold"], made.to_string());
    both.place(&name, INN);
    both.take_out(&name, "kill");
    let dead = both.saved("zorbane");
    assert_eq!(
        (&dead["gold"], &dead["bank"]),
        (&"0".into(), &made.to_string())
    );
    both.compare_saves(&["zorbane"]);
}

/// Whoever has pages left to read can be made to read everything at once, by a god who has them type
/// `continuous`. The next text comes whole, and then the pages go on.
#[test]
fn a_whole_text_leaves_the_pages_of_another() {
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let client = comes_new(&mut both, "zorbane", &["3", "1"]);
    assert_eq!(both.at(client), Some(At::Playing));
    let name = Name::saved(b"Zorbane".to_vec());
    let text = |line: &str, lines| line.repeat(lines).into_bytes();
    both.page(&name, &text("one\n\r", 60));
    both.pulse();
    let count = |both: &Both, word: &str| both.seen.clients[&client].text().matches(word).count();
    assert_eq!(count(&both, "one"), 22);
    both.set_flags(&name, CONTINUOUS);
    both.page(&name, &text("two\n\r", 60));
    both.pulse();
    assert_eq!(count(&both, "two"), 60);
    assert_eq!(count(&both, "one"), 0);
    for lines in [21, 17] {
        both.send(client, b"");
        both.pulse();
        assert_eq!(count(&both, "one"), lines);
        assert_eq!(count(&both, "two"), 0);
    }
    both.send(client, b"look");
    both.pulse();
}

/// Every way for a connection in the game to end, with everything that can wait for it then, and with
/// a word to them behind it in the same pulse. What waits is lost, and nothing comes after the end.
/// Whoever only leaves the world still reads all of it.
#[test]
fn what_waits_is_lost_when_a_connection_ends() {
    type Waits = fn(&mut Both, &Name, u32);
    const PAGE: &[u8] = b"a page\n\r";
    // A text of this, and whether it is there before the pulse, and not the answer to a line.
    let waits: [(&str, bool, Waits); 7] = [
        ("", true, |_, _, _| ()),
        ("one", true, |both, name, _| {
            both.page(name, b"one\n\rtwo\n\r")
        }),
        ("a page", true, |both, name, _| {
            both.page(name, &PAGE.repeat(60))
        }),
        // They have read the first page, and one is left.
        ("", true, |both, name, _| {
            both.page(name, &PAGE.repeat(30));
            both.pulse();
        }),
        ("a page", false, |both, name, client| {
            both.page(name, &PAGE.repeat(60));
            both.pulse();
            both.send(client, b"");
        }),
        ("", false, |both, name, client| {
            both.write(name, 100);
            both.pulse();
            both.send(client, b"a word");
        }),
        ("You are", false, |both, _, client| {
            both.send(client, b"score")
        }),
    ];
    let mut both = Both::new(Game::start(Build::Normal));
    let [name, god_is, first_is] =
        ["Zorbane", "Melkorin", "Korbath"].map(|name| Name::saved(name.as_bytes().to_vec()));
    // The line of the newest connection is carried out first, and that of the oldest last.
    for god_is_newer in [false, true] {
        for (text, is_there, wait) in waits {
            for end in ["denied", "taken over", "hangs up", "leaves"] {
                both.start_again(1);
                let first = comes_new(&mut both, "korbath", &["1"]);
                both.make_god(&first_is);
                let [mut god, mut client] = [0; 2];
                for is_god in [!god_is_newer, god_is_newer] {
                    if is_god {
                        god = comes_new(&mut both, "melkorin", &["1"]);
                        both.make_god(&god_is);
                    } else {
                        client = comes_new(&mut both, "zorbane", &["1"]);
                    }
                }
                let other = both.connect("10.0.0.1");
                both.pulse();
                both.send(other, b"zorbane");
                both.pulse();
                assert_eq!(both.at(other), Some(At::TakeOver));

                wait(&mut both, &name, client);
                match end {
                    "denied" => both.send(god, b"deny zorbane"),
                    "taken over" => both.send(other, PASSWORD.as_bytes()),
                    "hangs up" => both.hang_up(client),
                    _ => both.take_out(&name, "gone"),
                }
                both.send(first, b"tell zorbane behind it");
                both.pulse();
                if end == "hangs up" && both.at(client).is_some() {
                    // A line of a text that somebody writes has no answer that finds them gone.
                    both.pulse();
                }
                let read = both.seen.clients[&client].text();
                let what = format!("{text:?}, {end}, {god_is_newer}: {read:?}");
                if end == "leaves" {
                    assert_eq!(both.at(client), Some(At::Menu), "{what}");
                    assert!(!is_there || read.contains(text), "{what}");
                } else {
                    assert_eq!(both.at(client), None, "{what}");
                    assert!(text.is_empty() || !read.contains(text), "{what}");
                    assert!(!read.contains("behind it"), "{what}");
                }
                let read = both.seen.clients[&other].text();
                assert_eq!(
                    read.contains("behind it"),
                    end == "taken over",
                    "{what}, {read:?}"
                );
            }
        }
    }
    both.game.end();
}

/// Whoever the login turns away reads what still waits, and then why.
#[test]
fn whoever_is_turned_away_reads_what_waits() {
    let mut both = Both::new(Game::start(Build::Normal));
    for god_is_newer in [false, true] {
        for last in ["wait  a bit", "yes", "no"] {
            both.start_again(1);
            let mut god = comes_new(&mut both, "melkorin", &["1"]);
            both.make_god(&Name::saved(b"Melkorin".to_vec()));
            both.send(god, b"auth all ask");
            both.pulse();
            let client = comes_new(&mut both, "zorbane", &[]);
            assert_eq!(both.at(client), Some(At::Approval));
            if god_is_newer {
                both.hang_up(god);
                both.pulse();
                god = both.connect("10.0.0.1");
                both.pulse();
                for line in ["melkorin", PASSWORD] {
                    both.send(god, line.as_bytes());
                    both.pulse();
                }
                assert_eq!(both.at(god), Some(At::Playing));
            }
            let mut read = String::new();
            for _ in 0..9 {
                if both.at(client) != Some(At::Approval) {
                    break;
                }
                both.send(god, format!("auth zorbane {last}").as_bytes());
                both.send(client, b"");
                both.pulse();
                read = both.seen.clients[&client].text();
            }
            assert_ne!(both.at(client), Some(At::Approval), "{last}: {read:?}");
            if last.starts_with("wait") {
                assert_eq!(both.at(client), None);
                assert!(read.ends_with("Goodbye."), "{read:?}");
                // What the god of the older connection says comes after the end.
                assert_eq!(read.contains("a bit"), god_is_newer, "{read:?}");
            }
        }
    }
    both.game.end();
}

/// Everything that a god can do to the connections of others, on both servers. In the histories
/// some of it comes up too rarely.
#[test]
fn gods_do_the_same_to_others() {
    const NEW: [&str; 8] = ["y", PASSWORD, PASSWORD, "1", "m", "1", "1", ""];
    let mut both = Both::new(Game::start(Build::Normal));
    both.start_again(1);
    let mut deeds = BTreeSet::new();
    let mut say = |both: &mut Both, client: u32, lines: &[&str]| {
        for line in lines {
            both.send(client, line.as_bytes());
            both.pulse();
            deeds.extend(both.by_gods.iter().copied());
        }
    };
    let comes = |both: &mut Both| {
        let client = both.connect("10.0.0.1");
        both.pulse();
        client
    };
    let [god_is, name] = [&b"Melkorin"[..], b"Zorbane"].map(|name| Name::saved(name.to_vec()));

    let god = comes(&mut both);
    say(&mut both, god, &["melkorin"]);
    say(&mut both, god, &NEW);
    say(&mut both, god, &["", "1"]);
    assert_eq!(both.at(god), Some(At::Playing));
    both.make_god(&god_is);
    say(&mut both, god, &["auth list", "auth all ask"]);

    let [first, second] = ["zorbane", "korbath"].map(|name| {
        let client = comes(&mut both);
        both.speaks_gmcp(client);
        say(&mut both, client, &[name]);
        say(&mut both, client, &NEW);
        assert_eq!(both.at(client), Some(At::Approval));
        client
    });
    say(&mut both, god, &["auth list", "auth zorbane wait  a bit"]);
    say(&mut both, god, &["auth zorbane yes", "auth korbath no"]);
    say(&mut both, god, &["auth thalgrin yes"]);
    say(&mut both, second, &[""]);
    assert_eq!(both.at(second), None);
    say(&mut both, first, &["", ""]);
    assert_eq!(both.at(first), Some(At::Menu));

    say(&mut both, god, &["load player zorbane"]);
    say(&mut both, first, &["1"]);
    say(&mut both, god, &["load player zorbane"]);
    both.write(&name, 100);
    say(&mut both, first, &["one"]);
    both.tear(&name);
    say(&mut both, first, &["say hi"]);
    both.tear(&name);
    both.pulse();
    say(&mut both, god, &["deny zorbane"]);
    assert_eq!(both.at(first), None);
    let back = comes(&mut both);
    say(&mut both, back, &["zorbane", PASSWORD]);
    assert_eq!(both.at(back), None);
    say(&mut both, god, &["deny zorbane"]);
    let back = comes(&mut both);
    say(&mut both, back, &["zorbane", PASSWORD]);
    assert_eq!(both.at(back), Some(At::Playing));

    say(&mut both, back, &["quit"]);
    both.hang_up(back);
    both.pulse();
    say(&mut both, god, &["load player zorbane"]);
    let back = comes(&mut both);
    say(&mut both, back, &["zorbane", PASSWORD]);
    assert_eq!(both.at(back), Some(At::Playing));

    // Nobody gets the name of a god, or one that somebody is about to have, and whoever has another
    // name logs in with that.
    say(&mut both, god, &["string char zorbane name melkorin"]);
    let maker = comes(&mut both);
    say(&mut both, maker, &["quillon", "y"]);
    say(&mut both, god, &["string char zorbane name quillon"]);
    both.hang_up(maker);
    both.pulse();
    say(&mut both, god, &["string char zorbane name aZure"]);
    both.compare_saves(&["zorbane", "azure", "melkorin"]);
    both.hang_up(back);
    both.pulse();
    let back = comes(&mut both);
    say(&mut both, back, &["azure", PASSWORD]);
    assert_eq!(both.at(back), Some(At::Playing));

    for (all, at) in [("auth all yes", Some(At::News)), ("auth all no", None)] {
        say(&mut both, god, &["auth all ask"]);
        let client = comes(&mut both);
        say(&mut both, client, &["thalgrin"]);
        say(&mut both, client, &NEW);
        assert_eq!(both.at(client), Some(At::Approval));
        say(&mut both, god, &[all]);
        say(&mut both, client, &[""]);
        assert_eq!(both.at(client), at, "{all}");
        if at.is_some() {
            say(&mut both, client, &["", "5", "yes"]);
            both.hang_up(client);
            both.pulse();
        }
    }
    let all = [
        "accepts somebody",
        "cannot give a name that somebody has",
        "cannot load somebody at the menu",
        "gives somebody another name",
        "loads somebody",
        "reads who waits",
        "refuses somebody",
        "tells somebody who waits",
        "turns somebody out",
    ];
    assert_eq!(deeds, BTreeSet::from(all));
    both.game.end();
}

/// With `--no-passwords` a name is enough, also to take over. Only a character without any password
/// cannot be taken from whoever uses it: that is how somebody looks whose character is still being
/// made.
#[test]
fn without_passwords_a_name_is_enough() {
    let mut both = Both::new(Game::start(Build::Normal));
    let name = Name::saved(b"Zorbane".to_vec());
    for (has_password, in_use) in [(true, true), (true, false), (false, true), (false, false)] {
        let what = format!("a password: {has_password}, in use: {in_use}");
        both.start_again(1);
        both.starts_with(Door {
            locked: false,
            lawful: false,
            newcomers: Newcomers::Welcome,
            nobody_yet: false,
            passwords: false,
        });
        let comes = |both: &mut Both, lines: &[&str]| {
            let client = both.connect("10.0.0.1");
            both.pulse();
            for line in lines {
                both.send(client, line.as_bytes());
                both.pulse();
            }
            client
        };
        let made = [
            "zorbane", "y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "",
        ];
        let first = comes(&mut both, &made);
        assert_eq!(both.at(first), Some(At::Menu), "{what}");
        if !has_password {
            both.rehash(&name, b"");
        }
        if !in_use {
            both.hang_up(first);
            both.pulse();
        }
        let second = comes(&mut both, &["zorbane"]);
        if in_use && !has_password {
            assert_eq!(both.at(second), Some(At::TakeOver), "{what}");
            both.send(second, PASSWORD.as_bytes());
            both.pulse();
            assert_eq!(both.at(second), None, "{what}");
            assert_eq!(both.at(first), Some(At::Menu), "{what}");
        } else {
            assert_eq!(both.at(second), Some(At::News), "{what}");
            assert_eq!(both.at(first), None, "{what}");
        }
    }
    both.game.end();
}

/// A copy of the save of somebody else is that of whom its file is named after, wherever the login
/// reads it: as the name is typed, whether somebody uses that name or not; after the right password,
/// of nobody else or of somebody at the menu; and as the character comes into the game. By the name
/// in it two could play one character.
#[test]
fn a_copied_save_is_of_whom_its_file_is_named_after() {
    let mut both = Both::new(Game::start(Build::Normal));
    let is = |both: &mut Both, lines: &[&str]| {
        let client = both.connect("10.0.0.1");
        both.pulse();
        for line in lines {
            both.send(client, line.as_bytes());
            both.pulse();
        }
        client
    };
    // What they type before the saves are mixed up, and after it.
    let ways: [(&str, bool, &[&str], &str); 5] = [
        ("a name", false, &[], "zorbane"),
        ("the name of somebody at the menu", true, &[], "zorbane"),
        ("a password", false, &["zorbane"], PASSWORD),
        ("a password to take over", true, &["zorbane"], PASSWORD),
        ("1", false, &["zorbane", PASSWORD, ""], "1"),
    ];
    for (what, in_use, before, line) in ways {
        both.start_again(1);
        for name in ["zorbane", "melkorin"] {
            let client = is(&mut both, &[name, "y"]);
            for line in [PASSWORD, PASSWORD, "1", "m", "1", "1", "", ""] {
                both.send(client, line.as_bytes());
                both.pulse();
            }
            assert_eq!(both.at(client), Some(At::Menu), "{name}");
            both.hang_up(client);
            both.pulse();
        }
        if in_use {
            is(&mut both, &["zorbane", PASSWORD]);
        }
        let client = is(&mut both, before);
        both.mix_up("zorbane", "melkorin");
        both.send(client, line.as_bytes());
        both.pulse();
        assert_eq!(both.events(), ["the save of somebody else"], "{what}");
        assert!(
            !matches!(both.at(client), Some(At::Refused) | None),
            "{what} lets nobody in"
        );
        both.compare_saves(&["zorbane", "melkorin"]);
    }
    both.game.end();
}

/// Up to three clients or more do what players do, right and wrong, lose their links, take over
/// from each other, die, and gods turn them away, on both servers. Each client receives the same
/// bytes, each connection is in the middle of the same, the same one controls each body, and the
/// saves have the same.
#[test]
fn logins_go_the_same_way() {
    let mut both = Both::new(Game::in_local_time(Build::Normal));
    both.start_again(1);
    let schedule = server::options::Options::read(["-l", "1025"].map(Into::into)).unwrap();
    assert!(schedule.lawful);
    both.starts_with(Door {
        lawful: schedule.lawful,
        ..both.door()
    });

    // The old notice says eight. One can still come in at eight.
    both.until(1, 8);
    let mortal = comes_new(&mut both, "zorbane", &["1"]);
    let god = comes_new(&mut both, "melkorin", &["1"]);
    let god_name = Name::saved(b"Melkorin".to_vec());
    both.make_god(&god_name);
    for one in [mortal, god] {
        assert_eq!(both.at(one), Some(At::Playing));
        both.hang_up(one);
        both.pulse();
    }

    // A name offered at 08:59:59 can still be confirmed at nine.
    both.wait(3599);
    let making = both.connect(HOSTS[0]);
    both.pulse();
    both.send(making, b"Thalgrin");
    both.pulse();
    assert_eq!(both.at(making), Some(At::NewName));
    both.wait(1);
    both.send(making, b"y");
    both.pulse();
    assert_eq!(both.at(making), Some(At::NewPassword));
    both.hang_up(making);
    both.pulse();

    let mortal_name = Name::saved(b"Zorbane".to_vec());
    let (one, _) = both_let_in(&mut both, &mortal_name, PASSWORD);
    assert_eq!(both.at(one), Some(At::Refused));
    assert!(both.seen.clients[&one].text().contains("Drexel"));
    both.hang_up(one);
    both.pulse();
    let (one, _) = both_let_in(&mut both, &god_name, PASSWORD);
    assert_eq!(both.at(one), Some(At::Playing));
    both.hang_up(one);
    both.pulse();

    for (day, hour, seconds, expected) in [
        (5, 17, 0, At::Refused),
        (5, 17, 3599, At::Refused),
        (5, 18, 0, At::NewName),
        (6, 9, 0, At::NewName),
        (0, 9, 0, At::NewName),
    ] {
        both.until(day, hour);
        both.wait(seconds);
        let one = both.connect(HOSTS[0]);
        both.pulse();
        both.send(one, b"Thalgrin");
        both.pulse();
        assert_eq!(both.at(one), Some(expected));
        let answer = both.seen.clients[&one].text();
        assert_eq!(answer.contains("Drexel"), expected == At::Refused);
        both.hang_up(one);
        both.pulse();
        both.compare_saves(&["thalgrin"]);
    }

    both.game.end();

    let mut players = Players::new(Both::new(Game::start(Build::Normal)));
    // A name can change between the last pulse and the one in which its owner quits.
    // The list then gets the new level under the new name.
    let both = &mut players.both;
    both.start_again(1);
    let client = comes_new(both, "zorbane", &["1"]);
    let old = Name::saved(b"Zorbane".to_vec());
    both.make_god(&old);
    assert!(both.rename(&old, "MELKORIN"));
    both.send(client, b"quit");
    both.pulse();
    assert_eq!(both.at(client), Some(At::Menu));

    let story = unhex(both.game.ask("texts")[2].strip_prefix("story ").unwrap());
    assert!(!story.is_empty());
    both.send(client, b"3");
    both.pulse();
    assert_eq!(both.at(client), Some(At::Menu));
    assert!(both.seen.clients[&client].got.ends_with(&story));
    both.send(client, b"0");
    both.pulse();
    assert_eq!(both.at(client), None);

    // A web request is refused. The next line closes the connection.
    both.start_again(1);
    let visitor = both.connect(HOSTS[0]);
    both.pulse();
    both.send(visitor, b"GET / HTTP/1.1");
    both.pulse();
    assert_eq!(both.at(visitor), Some(At::Refused));
    both.send(visitor, b"");
    both.pulse();
    assert_eq!(both.at(visitor), None);

    let answer = |both: &mut Both, client, line: &str, next| {
        both.send(client, line.as_bytes());
        both.pulse();
        assert_eq!(both.at(client), Some(next), "{line}");
    };

    // The game can close to a newcomer after approval, while they read the news.
    both.start_again(1);
    both.starts_with(Door {
        newcomers: Newcomers::Asked,
        ..both.door()
    });
    let waiting = comes_new(both, "zorbane", &[]);
    assert_eq!(both.at(waiting), Some(At::Approval));
    both.authorize_all(Newcomers::Welcome);
    answer(both, waiting, "", At::News);
    both.lock(true);
    answer(both, waiting, "", At::Refused);

    // One can decline deletion. After playing, protection rules it out altogether.
    both.start_again(1);
    let player = comes_new(both, "zorbane", &[]);
    answer(both, player, "6", At::City);
    answer(both, player, "0", At::Menu);
    answer(both, player, "5", At::Deleting);
    answer(both, player, "n", At::Menu);
    answer(both, player, "1", At::Playing);

    // The same player opens a second connection, sees the prompt and leaves.
    let other = both.connect(HOSTS[0]);
    both.pulse();
    answer(both, other, "zorbane", At::TakeOver);
    both.hang_up(other);
    both.pulse();
    assert_eq!(both.at(player), Some(At::Playing));

    both.protect(&mortal_name, true);
    answer(both, player, "quit", At::Menu);
    answer(both, player, "5", At::Menu);
    answer(both, player, "4", At::ChangePassword);

    // The newer connection acts first. A god tries to load the reader in the same pulse
    // in which they turn the page. The notice comes between the two pages.
    both.start_again(1);
    let reader = comes_new(both, "zorbane", &["1"]);
    let god = comes_new(both, "melkorin", &["1"]);
    both.make_god(&Name::saved(b"Melkorin".to_vec()));
    both.page(&old, &b"a line of it\n\r".repeat(62));
    both.send(god, b"load player zorbane");
    both.send(reader, b"");
    both.pulse();
    assert_eq!(both.at(reader), Some(At::Playing));

    // A room notice can come between the pages. A quotation on the first
    // page stays there when its subject is somewhere else.
    enum Other {
        Leaves,
        LosesLink,
        Comes,
        Speaks,
        Elsewhere,
        Loads,
    }
    use Other::*;
    let book = (1..=62)
        .map(|i| format!("line {i}\n\r"))
        .collect::<String>();
    for (action, notice) in [
        (Leaves, "Melkorin has left the game.\n\r"),
        (LosesLink, "Melkorin has lost his link.\n\r"),
        (
            Comes,
            "Melkorin has entered the game.\n\r\n\r                Thieves World welcomes Melkorin to level 1!\n\r",
        ),
        (Speaks, "Melkorin says 'hi'\n\r"),
        (Elsewhere, ""),
        (
            Loads,
            "Melkorin waves his hands and out of the smoke steps Korbath!\n\r",
        ),
    ] {
        both.start_again(1);
        let reader = comes_new(both, "zorbane", &["1"]);
        let play: &[&str] = if matches!(action, Comes) { &[] } else { &["1"] };
        let other = comes_new(both, "melkorin", play);
        let name = Name::saved(b"Melkorin".to_vec());
        let mut pages = book.clone();
        match action {
            Comes => both.place(&old, 3_001),
            Elsewhere => {
                both.place(&name, INN);
                pages = book.replacen("line 7", "Melkorin has left the game.", 1);
            }
            Loads => {
                both.make_god(&name);
                let absent = comes_new(both, "kOrBaTh", &[]);
                // Even with an unreadable save, the menu has the name.
                both.spoil("korbath");
                let before = both.by_gods.len();
                both.send(other, b"load player korbath");
                both.pulse();
                assert_eq!(both.at(absent), Some(At::Menu));
                assert_eq!(
                    &both.by_gods[before..],
                    &["cannot load somebody at the menu"]
                );
                both.hang_up(absent);
                both.pulse();
                // Korbath's file now names the reader. The room still sees Korbath arrive.
                both.mix_up("korbath", "zorbane");
                // Only the saver hears of the save.
                both.page(&old, book.as_bytes());
                both.send(other, b"save");
                both.send(reader, b"");
                both.pulse();
                let heard = both.seen.clients[&reader].text();
                assert!(heard.contains("line 22\n\rline 23"), "{heard:?}");
            }
            _ => (),
        }
        both.page(&old, pages.as_bytes());
        match action {
            Leaves | Elsewhere => both.send(other, b"quit"),
            LosesLink => both.hang_up(other),
            Comes => both.send(other, b"1"),
            Speaks => both.send(other, b"say hi"),
            Loads => both.send(other, b"load player korbath"),
        }
        both.send(reader, b"");
        both.pulse();
        let other_at = match action {
            Leaves | Elsewhere => Some(At::Menu),
            LosesLink => None,
            _ => Some(At::Playing),
        };
        assert_eq!(both.at(reader), Some(At::Playing));
        assert_eq!(both.at(other), other_at);
        let heard = both.seen.clients[&reader].text();
        let between = format!("line 22\n{notice}\rline 23");
        assert!(heard.contains(&between), "{heard:?}");
    }

    let byte = || gens::int(0u8..=255);
    let acts = gens::vec((byte(), byte(), byte(), byte())).len(40..=160);
    let histories = (gens::int(1u64..=1 << 40), acts);
    reaches(&OUTCOMES, 120, histories, |(seed, acts)| {
        players.start_again(seed);
        for act in acts.iter() {
            players.act(*act);
        }
    });
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "session::logins_go_the_same_way";
    let entries: &[(&str, &str, &str, &str)] = &[
        ("input", "pager", "pager", "page_break"),
        ("menu", "name", "nanny:CON_GET_NAME", "login:name"),
        ("menu", "password", "nanny:CON_PASSWORD", "login:password"),
        (
            "menu",
            "password of a character in the game",
            "nanny:CON_PWDNRM",
            "login:reconnect_password",
        ),
        (
            "menu",
            "is the new name right",
            "nanny:CON_CNFRM_NAME",
            "newcomer:confirm_name",
        ),
        (
            "menu",
            "new password",
            "nanny:CON_NEW_PWD",
            "newcomer:password",
        ),
        (
            "menu",
            "new password again",
            "nanny:CON_CNF_PWD",
            "newcomer:confirm_password",
        ),
        ("menu", "race", "nanny:CON_Q_RACE", "newcomer:race"),
        ("menu", "sex", "nanny:CON_Q_SEX", "newcomer:sex"),
        ("menu", "class", "nanny:CON_Q_CLASS", "newcomer:class"),
        (
            "menu",
            "alignment",
            "nanny:CON_Q_ALIGN",
            "newcomer:alignment",
        ),
        (
            "menu",
            "wait for a god's approval",
            "nanny:CON_AUTH",
            "newcomer:auth",
        ),
        (
            "menu",
            "message of the day",
            "nanny:CON_RMOTD",
            "login:motd",
        ),
        ("menu", "choice", "nanny:CON_SLCT", "menu:select"),
        (
            "menu",
            "delete, are you sure",
            "nanny:CON_DELCNF",
            "menu:delete_confirm",
        ),
        (
            "menu",
            "changed password",
            "nanny:CON_CHPWD_GETNEW",
            "menu:new_password",
        ),
        (
            "menu",
            "changed password again",
            "nanny:CON_CHPWD_VRFY",
            "menu:verify_password",
        ),
        ("menu", "town", "nanny:CON_TOWN", "menu:town"),
        (
            "menu",
            "game is locked",
            "nanny:CON_WIZLOCK",
            "login:wizlock",
        ),
        ("menu", "closing", "nanny:CON_CLOSE", "connection:close"),
        ("menu", "choice 0: disconnect", "nanny:choice_0", "menu:0"),
        (
            "menu",
            "choice 1: enter the game",
            "nanny:choice_1",
            "menu:1",
        ),
        ("menu", "choice 3: story", "nanny:choice_3", "menu:3"),
        (
            "menu",
            "choice 4: change password",
            "nanny:choice_4",
            "menu:4",
        ),
        ("menu", "choice 5: delete", "nanny:choice_5", "menu:5"),
        (
            "menu",
            "choice 6: enter in a town",
            "nanny:choice_6",
            "menu:6",
        ),
        ("save", "character deleted", "save:delete", "menu:delete"),
        ("client", "new connection", "client:connect", "connect"),
        ("client", "lost connection", "client:disconnect", "hangup"),
        (
            "client",
            "web request refused",
            "client:http_refused",
            "http_request",
        ),
    ];
    let obs: Vec<_> = entries
        .iter()
        .map(|(kind, name, reg, trig)| {
            Observation::paired(
                *kind,
                *name,
                TEST,
                *reg,
                *trig,
                "states_and_output_matched",
                "states_and_output_matched",
            )
        })
        .collect();
    shows_behaviors(TEST, &obs);
}

// ---- Who comes from the same address ----

/// Players who come and go from three addresses, and a god who asks who they are and says who is not
/// the same.
struct Neighbours {
    both: Both,
    god: u32,
    /// Every name that somebody has.
    names: Vec<String>,
}

const NEIGHBOURS: [&str; 5] = ["zorbane", "korbath", "azure", "quillon", "wendel"];
const FREE_NAMES: [&str; 3] = ["Ulrikke", "thalgrin", "ORVIN"];

/// What a history gets to.
const OF_ADDRESSES: [&str; 12] = [
    "a group ignores all",
    "a group ignores another",
    "a group of three",
    "a list is read",
    "deletes themself",
    "has another name",
    "is asked for by a number",
    "is brought into the world by a god",
    "is in a group of their own again",
    "is in the group of another",
    "is looked up",
    "two groups are one",
];

impl Neighbours {
    fn new() -> Neighbours {
        Neighbours {
            both: Both::new(Game::start(Build::Normal)),
            god: 0,
            names: Vec::new(),
        }
    }

    fn start_again(&mut self, seed: u64) {
        self.both.start_again(seed);
        self.god = comes_new(&mut self.both, "melkorin", &["1"]);
        self.both.make_god(&Name::saved(b"Melkorin".to_vec()));
        self.names = NEIGHBOURS.map(str::to_owned).to_vec();
        for (at, name) in NEIGHBOURS.iter().enumerate() {
            let client = comes_new_from(HOSTS[at % 3], &mut self.both, name, &["1"]);
            if at % 2 == 0 {
                self.leaves(client);
            }
        }
    }

    fn leaves(&mut self, client: u32) {
        for line in ["quit", "0"] {
            self.both.send(client, line.as_bytes());
            self.both.pulse();
        }
    }

    /// They are in the game, from there if they were not. Whoever has never played is left at the
    /// menu.
    fn enters(&mut self, name: &str, host: &str) {
        let client = self.both.connect(host);
        self.both.pulse();
        for line in [name, PASSWORD, "", "1"] {
            if self.both.at(client) == Some(At::Playing) {
                break;
            }
            self.both.send(client, line.as_bytes());
            self.both.pulse();
        }
    }

    fn god_is_back(&mut self) {
        self.enters("melkorin", HOSTS[0]);
        let god = Name::saved(b"Melkorin".to_vec());
        self.god = self.both.controller(&god).expect("they are back");
    }

    fn says(&mut self, line: &str) {
        self.both.send(self.god, line.as_bytes());
        self.both.pulse();
    }

    fn groups(&self) -> Vec<Vec<String>> {
        let list = std::fs::read_to_string(self.both.game.lib().join("trackchar.list"));
        let list = list.unwrap_or_default();
        let groups = list.split("---\n").skip(1);
        groups
            .map(|group| {
                let words = group.lines().map(|line| line.split(' ').next().unwrap());
                words.map(str::to_ascii_lowercase).collect()
            })
            .collect()
    }

    fn act(&mut self, (what, who, whom, how): (u8, u8, u8, u8)) {
        let pick = |n: u8| self.names[usize::from(n) % self.names.len()].clone();
        let (name, other) = (pick(who), pick(whom));
        let body = Name::saved(name.clone().into_bytes());
        let client = self.both.controller(&body);
        let is_there = self.both.bodies().contains(&body);
        let before = self.groups();
        match what {
            0..80 => {
                if let Some(client) = client.filter(|_| how < 128) {
                    self.leaves(client);
                } else {
                    self.enters(&name, HOSTS[usize::from(how) % 3]);
                }
            }
            80..95 => {
                if let Some(client) = client {
                    self.both.hang_up(client);
                    self.both.pulse();
                }
            }
            95..125 => self.says(&format!("find !ignore {name} {other}")),
            125..135 => self.says(&format!("find !IG {name} all")),
            135..155 => self.says(&format!("find !move {name} {other}")),
            155..175 => {
                self.says(&format!("find !disconnect {name}"));
                let alone = |groups: &[Vec<String>]| groups.contains(&vec![name.clone()]);
                let is_new = !alone(&before) && alone(&self.groups());
                cover(is_new, "is in a group of their own again");
            }
            175..195 => {
                let word = ["all", "", "nobody", &name][usize::from(how) % 4];
                self.says(&format!("find !update {word}"));
                cover(word == "all", "is looked up");
            }
            195..215 => {
                let number = format!("{}x", how % 4);
                let word = ["all", "", "nobody", "the", &number, &name];
                self.says(&format!("find {}", word[usize::from(whom) % 6]));
                cover(whom % 6 == 4, "is asked for by a number");
            }
            215..225 if is_there => {
                self.both.pulse();
                self.both.pulse();
                let new = FREE_NAMES[usize::from(how) % 3];
                if self.both.rename(&body, new) {
                    self.names.retain(|one| *one != name);
                    self.names.push(new.to_ascii_lowercase());
                    cover(true, "has another name");
                }
            }
            225..235 if !is_there && self.names.len() > 2 => {
                self.enters(&name, HOSTS[usize::from(how) % 3]);
                let Some(client) = self.both.controller(&body) else {
                    return;
                };
                for line in ["quit", "5", "y"] {
                    self.both.send(client, line.as_bytes());
                    self.both.pulse();
                }
                self.names.retain(|one| *one != name);
                cover(true, "deletes themself");
            }
            235..252 if !is_there => {
                self.says(&format!("load player {name}"));
                cover(true, "is brought into the world by a god");
            }
            252..=255 => {
                self.both.crash();
                self.god_is_back();
                cover(true, "a list is read");
            }
            _ => {}
        }
        self.both.pulse();
        let after = self.groups();
        let is = |line: &str| after.iter().flatten().any(|one| one.starts_with(line));
        cover(is("**"), "a group ignores all");
        cover(is("*") && !is("**"), "a group ignores another");
        let people = |group: &&Vec<String>| {
            let people = group.iter().filter(|one| !one.starts_with(['*', '$']));
            people.count()
        };
        cover(
            after.iter().any(|group| people(&group) > 2),
            "a group of three",
        );
        let is_more = after.len() < before.len();
        cover(is_more && what < 80, "two groups are one");
        cover(
            before != after && (135..155).contains(&what),
            "is in the group of another",
        );
    }
}

/// The C++ server and `game::session` have the same list of who comes from the same address after
/// every pulse, and a god who asks for it reads the same.
#[test]
fn both_know_who_comes_from_the_same_address() {
    let mut there = Neighbours::new();
    let byte = || gens::int(0u8..=255);
    let acts = gens::vec((byte(), byte(), byte(), byte())).len(10..=60);
    let histories = (gens::int(1u64..=1 << 40), acts);
    reaches(&OF_ADDRESSES, 60, histories, |(seed, acts)| {
        there.start_again(seed);
        for act in acts.iter() {
            there.act(*act);
        }
    });
}

/// What a list from before compat/0246 can have: somebody without an address and with a time that
/// nobody set, a group that ignores another one that does not ignore it, and one that ignores itself.
/// Both servers read it alike, and everybody in it logs in.
#[test]
fn an_old_list_does_no_harm() {
    let mut there = Neighbours::new();
    there.start_again(1);
    there.both.starts_with_list(
        "---\nKorbath 1 3 7142784112020037677 \nZorbane 1 3 -7 \nNobody 1 3 12 \n*Azure\n*Zorbane\n\
         ---\nAzure 1 3 1000000000 192.168.7.7\n\
         ---\nQuillon 1 3 1000000000 10.0.0.1\n**\n---\nWendel 1 3 0 10.0.0.2\n*Azure\n$\n",
    );
    there.god_is_back();
    there.says("find all");
    // No group has so many.
    there.says("find 99999999999999999999");
    for name in ["korbath", "azure", "zorbane", "quillon", "wendel"] {
        there.enters(name, HOSTS[1]);
        let body = Name::saved(name.as_bytes().to_vec());
        let client = there.both.controller(&body);
        assert!(client.is_some(), "{name} is not in the game");
        there.says("find all");
    }
    // The two groups that one side ignored are still apart.
    assert_eq!(there.groups().len(), 4, "{:?}", there.groups());
}

/// The list can lack somebody who plays: a god loaded them, and they came back to that body. The next
/// who enters from there finds them all the same. And it can have a name that nobody has any more:
/// whoever gets it is in the list once.
#[test]
fn a_list_lacks_somebody_and_has_somebody_who_is_gone() {
    let mut there = Neighbours::new();
    there.start_again(1);
    there.both.starts_with_list(
        "---\nAzure 1 3 1000000000 10.0.0.1\n---\nQuillon 1 3 1000000000 10.0.0.2\n\
         ---\nUlrikke 1 3 1000000000 10.0.0.3\n$\n",
    );
    there.god_is_back();
    there.says("load player wendel");
    there.enters("wendel", HOSTS[1]);
    let known = |there: &Neighbours, name| {
        let groups = there.groups().into_iter();
        let with = groups.filter(|group| group.iter().any(|one| one == name));
        with.collect::<Vec<_>>()
    };
    assert!(known(&there, "wendel").is_empty(), "{:?}", there.groups());
    there.enters("azure", HOSTS[1]);
    there.says("find all");
    let with = known(&there, "wendel");
    assert!(
        with.len() == 1 && with[0].contains(&"azure".to_owned()),
        "{with:?}"
    );

    there.enters("quillon", HOSTS[2]);
    there.both.pulse();
    let quillon = Name::saved(b"quillon".to_vec());
    assert!(there.both.rename(&quillon, "Ulrikke"));
    there.both.pulse();
    there.says("find all");
    assert!(known(&there, "quillon").is_empty(), "{:?}", there.groups());
    assert_eq!(known(&there, "ulrikke").len(), 1, "{:?}", there.groups());
}

// ---- Who controls whom ----

/// The C++ server and `game::session` do what the model `control` says, and three mistakes are
/// noticed: the late end of an old connection that counts for the new one, its late line, and a new
/// name that somebody has.
#[test]
fn both_control_bodies_as_the_spec_says() {
    let walks = spock_test("spec/session.spock")
        .driver("session-driver", env!("CARGO_BIN_EXE_session-driver"))
        .env("SESSION", compile::driver("session", Build::Normal))
        .gives(&[
            agrees("one_cpp"),
            agrees("one_rust"),
            differs("one_ends_by_name", "Game::late_end", &["link", "stage"]),
            differs("one_does_lines_by_name", "Game::take_the_body", &["title"]),
            // So few walks seldom have both of them under one name. The others above do.
            agrees("two_cpp").without(&["Game::take_the_body", "Game::take_the_name"]),
            agrees("two_rust"),
            differs(
                "two_write_over",
                "Game::ask_for_a_name_of_somebody",
                &["free", "world"],
            ),
            agrees("unreadable_rust"),
        ]);
    walks.assert_often("--unreadable zorbane", 100, &["failed_entry", "load"]);
    for server in ["--cpp", "--rust"] {
        let one = format!("{server} zorbane");
        walks.assert_often(&one, 20, &["take_the_body", "take_the_name", "delete"]);
        walks.assert_often(&one, 90, &["leave", "load", "late_line", "late_end"]);
        let two = format!("{server} zorbane melkorin");
        walks.assert_often(&two, 40, &["rename", "ask_for_a_name_of_somebody"]);
    }
}

/// Two bodies without a link never have one name, whatever the files say. The servers beside each other ask
/// the files first, and those refuse it before.
#[test]
fn nobody_gets_the_name_of_a_body_without_a_link() {
    let door = Door {
        locked: false,
        lawful: false,
        newcomers: Newcomers::Welcome,
        nobody_yet: false,
        passwords: true,
    };
    let mut sessions = Sessions::new(door, Vec::new(), Addresses::default());
    let [ann, ben] = [&b"Ann"[..], b"Ben"].map(|name| Name::saved(name.to_vec()));
    for name in [&ann, &ben] {
        let _arrival = sessions.load(name.clone()).unwrap();
    }
    let mut gets = |new: &[u8]| {
        let renamed = sessions.rename_seat(&ann, new, |_, _| Ok::<_, NotRenamed<()>>(()));
        renamed.map(|name| name.new_name().clone())
    };
    assert_eq!(gets(b"ben"), Err(NotRenamed::Taken));
    assert_eq!(gets(b"cid"), Ok(Name::saved(b"Cid".to_vec())));
    let there: Vec<_> = sessions.bodies();
    assert_eq!(there.len(), 2);
}
