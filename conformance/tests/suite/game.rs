//! Rare things in the game that ended the server or went wrong. The command sweep does not
//! reach them: they need a certain race, or a certain monster and item.

use std::fs;
use std::time::Duration;

use crate::sweep::{ARENA, KNOWN_UNDEFINED, QUIET_ROOM, edit, quiet_world};
use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, named};
use conformance::save::{Object, Save};
use conformance::server::{Client, QUICK, Server, World};
use ephyra::Source;

pub const GOD: &str = "propgod";
const MORTAL: &str = "propmortal";
const HUMAN: i16 = 0;
const ELF: i16 = 1;
const DRAGON: i16 = 24;

/// Someone in a room that nobody leaves or enters.
pub fn person(world: &World, name: &str, change: impl FnOnce(&mut Save)) {
    let mut save = named(character(&mut Source::new(7, 30)), name);
    save.home = QUIET_ROOM;
    save.objects.clear();
    save.affects.clear();
    change(&mut save);
    fs::write(world.save_path(name), save.encode()).unwrap();
}

pub fn god(world: &World) {
    person(world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1]; // position, and every command group
    });
}

pub fn enter(server: &Server, name: &str) -> Client {
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client
}

/// What the sanitizers saw, but for what is known.
fn new_reports(world: &World) -> Vec<String> {
    let mut reports = world.sanitizer_reports();
    reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
    reports
}

fn race(world: &World, name: &str) -> i16 {
    let bytes = fs::read(world.save_path(name)).unwrap();
    Save::decode(&bytes).unwrap().race
}

/// What a command shows. `save` comes after it, so its answer marks the end.
pub fn shown(client: &mut Client, command: &str) -> String {
    client.send(command);
    client.send("save");
    client.expect("Saving.")
}

/// All that `stat` says about someone, over two pages.
fn stat(god: &mut Client, name: &str) -> String {
    god.send(format!("stat {name}"));
    let first = god.expect("Press return to continue");
    first + &shown(god, "")
}

fn line_with(text: &str, part: &str) -> String {
    let line = text.lines().find(|l| l.contains(part));
    line.unwrap_or_else(|| panic!("no {part:?} in:\n{text}"))
        .to_owned()
}

/// A mortal can have a race that is not for players, from a damaged save. Its limits are
/// those of a human, and the race stays what it is.
#[test]
fn a_race_that_is_not_for_players_has_human_limits() {
    let world = quiet_world("dragon");
    god(&world);
    for (name, race) in [("prophuman", HUMAN), ("propdragon", DRAGON)] {
        person(&world, name, |save| {
            save.race = race;
            // Above every limit, except for the hundredths of an 18 in strength.
            save.abilities = [25, 0, 25, 25, 25, 25, 25];
        });
    }
    let server = world.start();
    let mut god = enter(&server, GOD);
    let [human, dragon] = ["prophuman", "propdragon"].map(|name| {
        let mut client = enter(&server, name);
        let score = shown(&mut client, "score");
        let stat = stat(&mut god, name);
        client.leave();
        [
            line_with(&score, "dexterity bonus"),
            line_with(&score, "points of damage"),
            line_with(&stat, "Str:["),
        ]
    });
    assert_eq!(human, dragon);
    server.stop();
    assert_eq!(race(&world, "propdragon"), DRAGON);
    world.shows_commands("game::a_race_that_is_not_for_players_has_human_limits");
    world.delete();
}

#[test]
fn a_god_can_only_set_a_race_that_the_character_can_have() {
    let world = quiet_world("setrace");
    god(&world);
    person(&world, MORTAL, |save| save.race = HUMAN);
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    for (number, answer) in [
        ("99", "There is no race with that number."),
        ("24", "A mortal can only have a player race."),
    ] {
        let said = shown(&mut god, &format!("@set race {MORTAL} {number}"));
        assert!(said.contains(answer), "{number}: {said}");
        shown(&mut mortal, "score");
        assert_eq!(race(&world, MORTAL), HUMAN, "{number}");
    }
    shown(&mut god, &format!("@set race {MORTAL} {ELF}"));
    shown(&mut mortal, "score");
    assert_eq!(race(&world, MORTAL), ELF);
    server.stop();
    world.shows_commands("game::a_god_can_only_set_a_race_that_the_character_can_have");
    world.delete();
}

/// The mortal gives the orc lattimore a new `item`, called `word`. Lattimore remembers who
/// gave him what, but has no memory before his first move, soon after he is made. Then he
/// may also leave, so another one is made until one takes the gift.
fn give_lattimore(god: &mut Client, mortal: &mut Client, item: i32, word: &str) {
    shown(god, &format!("load obj {item}"));
    shown(god, &format!("give {word} {MORTAL}"));
    for _ in 0..5 {
        god.send("load mob 21141");
        mortal.expect("has summoned an orc");
        mortal.send(format!("give {word} orc"));
        let answers = ["to an orc.", "No one by that name"];
        match mortal.wait_for(&answers, Duration::from_secs(10)) {
            Some((0, _)) => return,
            Some(_) => {}
            None => panic!("no answer; the connection is closed: {}", mortal.closed),
        }
    }
    panic!("every orc left before it got the {word}");
}

#[test]
fn a_gift_to_lattimore_changes_him_and_not_the_giver() {
    let world = quiet_world("lattimore");
    god(&world);
    person(&world, MORTAL, |save| save.title = b"the Giver".to_vec());
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);

    // A key that he does not want, when he remembers no one.
    give_lattimore(&mut god, &mut mortal, 62, "key");
    shown(&mut mortal, "score");

    // Rotten food, which he runs from. He may have left when the god looks.
    let mut runs = false;
    for _ in 0..5 {
        give_lattimore(&mut god, &mut mortal, 5228, "arm");
        let room = shown(&mut god, "look");
        assert!(
            room.contains("Propmortal the Giver is standing here."),
            "{room}"
        );
        runs = room.contains("An orc is traveling down the corridor at high speed.");
        if runs {
            break;
        }
    }
    assert!(runs, "no orc ran");
    let pointer = line_with(&stat(&mut god, MORTAL), "Action pointer: ");
    assert!(pointer.ends_with("Action pointer: 0"), "{pointer}");
    server.stop();
    world.shows_commands("game::a_gift_to_lattimore_changes_him_and_not_the_giver");
    world.delete();
}

/// `create` takes the first and last number of the rooms to make. Those that exist stay.
#[test]
fn a_god_creates_rooms_only_inside_the_world() {
    let world = quiet_world("create");
    // Leave the last room out, and end the last zone before it.
    edit(&world, "tinyworld.wld", 49999, |_| "$\n".into());
    edit(&world, "tinyworld.zon", 4120, |zone| {
        assert!(zone.contains("\n49999 "), "{zone}");
        zone.replace("\n49999 ", "\n49998 ")
    });
    god(&world);
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let (made, outside, too_many) = (
        "You form much order out of Chaos",
        "Room numbers go from 0 to 49999.",
        "You can create at most 13500 rooms at a time.",
    );
    let mut problems = Vec::new();
    for (range, answer) in [
        ("49999 49999", made),
        ("36300 49799", made),
        ("36300 49800", too_many),
        ("0 49999", too_many),
        ("50000 50000", outside),
        ("-1 0", outside),
        ("1999999999 1999999999", outside),
    ] {
        let said = shown(&mut god, &format!("create {range}"));
        if !said.contains(answer) {
            problems.push(format!("{range}: {said}"));
        }
    }
    let room = shown(&mut god, "goto 49999");
    if !room.contains("49999 [49999]") {
        problems.push(format!("no room 49999: {room}"));
    }
    problems.extend(new_reports(&world));
    // Without a limit this goes on for minutes and fills the memory, so wait only briefly.
    god.send("create 1 2000000000");
    if god.wait_for(&[outside], Duration::from_secs(2)).is_none() {
        problems.push("it is still creating rooms".into());
    }
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::a_god_creates_rooms_only_inside_the_world");
    world.delete();
}

/// The avatar of Mallune (monster 18652, in room 18577) takes a beautiful charming comb with
/// two more items, and gives a mantle for the three. Before compat/0066 she looked only at the
/// first three things that the giver carried, the last ones they picked up, and the server
/// crashed unless those were the three. A god drops what they carry, loads the items in the
/// order given, and gives her the comb.
#[test]
fn the_avatar_of_mallune_takes_her_three_items_or_none() {
    const ROOM: i32 = 18577;
    const COMB: i16 = 18504;
    const QUEST: [i16; 3] = [COMB, 18507, 18522]; // and a mirror and a book
    const MANTLE: i16 = 18510;
    const OTHERS: [i16; 4] = [3020, 3022, 3030, 3032]; // two blades, a torch and a bag
    let cases = [
        vec![COMB],
        QUEST.to_vec(),
        [&QUEST[..], &OTHERS].concat(),
        [&[COMB][..], &OTHERS].concat(),
    ];
    let world = World::new("avatar");
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
        save.home = ROOM;
    });
    let mut server = world.start();
    let mut god = enter(&server, GOD);
    let mut problems = Vec::new();
    for loaded in &cases {
        god.send("drop all");
        for vnum in loaded {
            god.send(format!("load obj {vnum}"));
        }
        god.send("give comb avatar");
        god.send("save");
        if god
            .wait_for(&["Saving."], Duration::from_secs(10))
            .is_none()
        {
            let ended = server.wait(Duration::from_secs(10));
            let server_now = ended.map_or("still runs".into(), |status| format!("ended: {status}"));
            problems.push(format!(
                "carrying {loaded:?}: no answer; the server {server_now}"
            ));
            server = world.start();
            god = enter(&server, GOD);
            continue;
        }
        // All three become the mantle; with one missing she takes nothing.
        let mut expected = loaded.clone();
        if QUEST.iter().all(|item| loaded.contains(item)) {
            expected.retain(|item| !QUEST.contains(item));
            expected.push(MANTLE);
        }
        expected.sort();
        let save = Save::decode(&fs::read(world.save_path(GOD)).unwrap()).unwrap();
        let mut carried: Vec<i16> = save.objects.iter().map(|object| object.vnum).collect();
        carried.sort();
        if carried != expected {
            problems.push(format!(
                "carrying {loaded:?}: then {carried:?}, not {expected:?}"
            ));
        }
    }
    god.leave();
    server.stop();
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::the_avatar_of_mallune_takes_her_three_items_or_none");
    world.delete();
}

/// A room with a door for each of these: its keyword, and the number of its key.
fn doors(room: &str, doors: &[(&str, i32)]) -> String {
    let mut out = room.strip_suffix("S\n").unwrap().to_owned();
    for (direction, (keyword, key)) in doors.iter().enumerate() {
        out += &format!("D{direction}\n~\n{keyword}~\n1 {key} {ARENA}\n");
    }
    out + "S\n"
}

/// A corpse is of no kind: the file of items does not describe it, nor a relic from an old save
/// whose number the world no longer has. Before compat/0112 whoever asked for the number of such
/// a thing read the memory in front of the table of items. In this build that is 0, and the corpse
/// was the key of the hatch. Mail kept a number like that for the relic, and whoever fetched it
/// ended the server.
#[test]
fn what_is_of_no_kind_is_no_key_and_no_mail() {
    const KEY: i32 = 62;
    const PAWNSHOP: i32 = 2633;
    const FRIEND: &str = "propfriend";
    const NO_KEY: &str = "You do not have the proper key for that.";
    let world = quiet_world("nobody");
    edit(&world, "tinyworld.wld", QUIET_ROOM, |room| {
        doors(room, &[("gate", KEY), ("hatch", 0), ("panel", -1)])
    });
    fs::create_dir_all(world.lib().join("mail/p")).unwrap();
    god(&world);
    person(&world, FRIEND, |_| {});
    person(&world, MORTAL, |save| {
        save.level = [0; 16];
        save.level[2] = 40;
        save.max_level = save.level;
        save.abilities = [18, 100, 18, 18, 18, 18, 18]; // carries a dead body
        save.points.gold = 1_000;
        save.objects = vec![Object {
            vnum: 32060,
            type_flag: 5,
            wear_flags: 1,
            weight: 1,
            durability: 100,
            name: "relic".into(),
            short: "a relic".into(),
            description: "A relic lies here.".into(),
            position: -1,
            ident: 1,
            ..Object::default()
        }];
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    shown(&mut god, "load mob 3065");
    shown(&mut god, "slay beggar");

    let mut problems = Vec::new();
    let mut tell = |client: &mut Client, command: &str, answer: &str| {
        let said = shown(client, command);
        if !said.contains(answer) {
            problems.push(format!("{command}: {said}"));
        }
    };
    tell(&mut mortal, "get corpse", "You get the corpse of a beggar.");
    for (door, unlock, lock) in [
        ("gate", NO_KEY, "You don't have the proper key."),
        ("hatch", NO_KEY, "You don't have the proper key."),
        (
            "panel",
            "You can't seem to spot any keyholes.",
            "There does not seem to be any keyholes.",
        ),
    ] {
        tell(&mut mortal, &format!("close {door}"), "Ok.");
        tell(&mut mortal, &format!("unlock {door}"), unlock);
        tell(&mut mortal, &format!("lock {door}"), lock);
    }
    // The key itself opens, whatever else is carried.
    shown(&mut god, &format!("load obj {KEY}"));
    shown(&mut god, &format!("give key {MORTAL}"));
    tell(&mut mortal, "lock gate", "*Click*");
    tell(&mut mortal, "unlock gate", "*click*");

    shown(&mut god, &format!("goto {PAWNSHOP}"));
    shown(&mut god, &format!("transfer {MORTAL}"));
    for (thing, worth) in [("corpse", "5 to 15"), ("relic", "0 to 0")] {
        let answer = format!("I value this item at {worth} coins.");
        tell(&mut mortal, &format!("value {thing}"), &answer);
    }

    // A thing with no number cannot be stored, and stays with its owner.
    let post = format!("post relic {FRIEND}");
    tell(&mut mortal, &post, "Sorry, I cannot deliver that for you.");
    tell(&mut mortal, "inventory", "a relic");

    let mut friend = enter(&server, FRIEND);
    friend.send("receive");
    friend.send("save");
    let nothing = "Sorry, I have nothing in storage for you.";
    if friend
        .wait_for(&[nothing], Duration::from_secs(10))
        .is_none()
    {
        let ended = server.wait(Duration::from_secs(10));
        problems.push(format!("receive: the server ended: {ended:?}"));
    }
    problems.extend(new_reports(&world));
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::what_is_of_no_kind_is_no_key_and_no_mail");
    world.delete();
}

/// `;` is short for `think`, the gods' channel, with and without a space after it. A mortal
/// can neither use it nor hear it, and the other two that need no space are as they were.
#[test]
fn a_semicolon_thinks_to_the_gods_alone() {
    const HEARER: &str = "prophearer";
    const UNKNOWN: &str = "Wanna try typing that again?";
    let world = quiet_world("semicolon");
    for name in [GOD, HEARER] {
        person(&world, name, |save| {
            save.trust = 9;
            save.god_info = [1, -1];
        });
    }
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut thinker = enter(&server, GOD);
    let mut hearer = enter(&server, HEARER);
    let mut mortal = enter(&server, MORTAL);
    for (typed, thought) in [
        ("think of one", "of one"),
        ("; of two", "of two"),
        (";of three", "of three"),
    ] {
        let echo = shown(&mut thinker, typed);
        assert!(echo.contains(&format!("You think '{thought}'")), "{echo}");
        let heard = shown(&mut hearer, "");
        assert!(heard.contains(&format!("thinks '{thought}'")), "{heard}");
        let heard = shown(&mut mortal, "");
        assert!(!heard.contains(thought), "{heard}");
    }
    for refused in ["think four", "; four"] {
        let answer = shown(&mut mortal, refused);
        assert!(answer.contains(UNKNOWN), "{answer}");
        assert!(!answer.contains("You think"), "{answer}");
    }
    let heard = shown(&mut hearer, "");
    assert!(!heard.contains("four"), "{heard}");
    assert!(shown(&mut thinker, "'five").contains("You say 'five'"));
    assert!(shown(&mut hearer, "").contains("says 'five'"));
    assert!(shown(&mut hearer, ":waves").contains("waves"));
    assert!(shown(&mut thinker, "").contains("waves"));
    // What no command begins with is still not found.
    for unknown in ["!six", "?six", "-six"] {
        assert!(shown(&mut thinker, unknown).contains(UNKNOWN));
    }
    assert!(!world.log().contains("passed to command_hash in cmdtab"));
    for mut client in [thinker, hearer, mortal] {
        client.leave();
    }
    server.stop();
    world.shows_commands("game::a_semicolon_thinks_to_the_gods_alone");
    world.delete();
}

/// The game says what has happened to someone after it has put them down. They are told all
/// the same, as is everybody around them.
#[test]
fn whoever_is_put_down_is_told() {
    const FROZEN: &str = "propfrozen";
    const BREAD: i32 = 3010;
    let world = quiet_world("told");
    // Whoever picks it up is hit once, much harder than they can take.
    edit(&world, "tinyworld.obj", BREAD, |bread| {
        // An object that is a trap, set off by `get`, blunt, of level 100, for one time.
        let trap = bread.replace("\n19 0 1\n8 0 0 0\n", "\n14 0 1\n2 498 100 1\n");
        assert_ne!(trap, bread);
        trap
    });
    god(&world);
    for name in [MORTAL, FROZEN] {
        person(&world, name, |save| {
            save.points.hit = 20;
            save.points.max_hit = 20;
        });
    }
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    let mut frozen = enter(&server, FROZEN);

    // They may resist, but not for ever.
    let paralyze = format!("cast 'paralyze' {FROZEN}");
    let paralyzed = |_: &i32| shown(&mut god, &paralyze).contains("Propfrozen is paralyzed!");
    (0..50).find(paralyzed).expect("never paralyzed");
    let told = "Your limbs freeze in place!";
    let end = frozen.wait_for(&[told], Duration::from_secs(10));
    assert!(end.is_some(), "{told:?} not in {}", frozen.transcript());

    shown(&mut god, &format!("load obj {BREAD}"));
    shown(&mut god, "drop bread");
    mortal.send("get bread");
    let end = mortal.expect("Pick one: ");
    for told in ["You are pounded by a loaf of bread!", "You are dead!"] {
        assert!(end.contains(told), "{told:?} not in {end}");
    }
    server.stop();
    world.shows_commands("game::whoever_is_put_down_is_told");
    world.delete();
}

/// Somebody who sent 4,095 bytes without the end of a line was not heard again: there was no room
/// for more, and so no end of the line could come.
#[test]
fn a_line_without_end_is_cut() {
    let world = quiet_world("endless");
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    client.send(vec![b'x'; 10_000]);
    client.expect("Line too long. Truncated to:");
    // And what follows it is a line of its own again.
    client.expect("Wanna try typing that again?");
    let shown = shown(&mut client, "look");
    assert_eq!(shown.matches("Wanna try").count(), 0, "{shown}");
    server.stop();
    world.delete();
}

/// What was left of a line that was too long became a command of its own when the line should have
/// changed the last one, and nothing in that was to be changed.
#[test]
fn the_rest_of_a_line_that_changes_nothing_is_not_done() {
    let world = quiet_world("rest");
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    let cut = format!("{:y<254}", "^zzz^");
    let shown = shown(&mut client, &format!("{cut}say this is the rest"));
    assert!(!shown.contains("this is the rest"), "{shown}");
    server.stop();
    world.delete();
}

/// A line that was too long was cut before its end had come, when it came in one piece with a whole
/// line before it. What came later of it was then a line of its own, and done as a command.
#[test]
fn a_long_line_waits_for_its_end() {
    let world = quiet_world("pieces");
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    client.send_raw(format!("say this is whole\n{:x<300}", "").as_bytes());
    // The server has read all of that.
    client.expect("You say 'this is whole'");
    let shown = shown(&mut client, "say this is the rest");
    assert!(!shown.contains("this is the rest"), "{shown}");
    let cut = format!("Line too long. Truncated to:\n\r{:x<254}\n\r", "");
    assert!(
        client.transcript().contains(&cut),
        "{}",
        client.transcript()
    );
    server.stop();
    world.delete();
}

/// A telnet client sends a return as CR and a byte 0. The server kept what it read as a string,
/// which ends at that byte, so every other line that came with the first one was lost.
#[test]
fn a_byte_0_after_a_line_loses_nothing() {
    let world = quiet_world("zeros");
    person(&world, MORTAL, |_| {});
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    client.send_raw(b"say one\r\0say two\r\0say th\0ree\r\0");
    let shown = shown(&mut client, "say four");
    for said in ["one", "two", "three", "four"] {
        assert!(
            shown.contains(&format!("You say '{said}'")),
            "{said}: {shown}"
        );
    }
    server.stop();
    world.delete();
}

/// The help says that what an alias stands for is done when its word is typed, and that `unalias`
/// takes it away. With a capital letter in the word neither was so, and with `at` or another of the
/// words that commands pass over, the second was not.
#[test]
fn an_alias_works_and_goes_whatever_its_word() {
    let world = quiet_world("aliases");
    person(&world, MORTAL, |save| save.aliases.clear());
    let server = world.start();
    let mut client = enter(&server, MORTAL);
    for word in ["Hey", "at", "hey"] {
        let defined = shown(&mut client, &format!("alias {word} say as {word}"));
        assert!(!defined.contains("Sorry"), "{defined}");
        for typed in [word.to_owned(), word.to_uppercase()] {
            let said = shown(&mut client, &typed);
            assert!(said.contains(&format!("as {word}")), "{typed}: {said}");
        }
        shown(&mut client, &format!("unalias {word}"));
        let listed = shown(&mut client, "alias");
        assert!(listed.contains("(0/20)"), "{word}: {listed}");
    }
    server.stop();
    world.delete();
}
