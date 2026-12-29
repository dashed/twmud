//! Rare things in the game that ended the server or went wrong. The command sweep does not
//! reach them: they need a certain race, or a certain monster and item.

use std::fs;
use std::time::Duration;

use crate::sweep::{ARENA, KNOWN_UNDEFINED, QUIET_ROOM, edit, quiet_world};
use conformance::compile::Build;
use conformance::playable::{PASSWORD, character, item, named};
use conformance::save::{Object, Save};
use conformance::server::{Client, QUICK, Server, World};
use conformance::world;
use ephyra::Source;
use game::class::Class;
use game::world::number::{Direction, RoomNumber};
use game::world::template;

pub const GOD: &str = "propgod";
pub const MORTAL: &str = "propmortal";
const HUMAN: i16 = 0;
const ELF: i16 = 1;
const DRAGON: i16 = 24;
/// Where somebody holds what is no weapon.
const HOLD: i16 = 17;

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
pub fn new_reports(world: &World) -> Vec<String> {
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
pub fn stat(god: &mut Client, name: &str) -> String {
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
        ("99", "race goes from 0 to 59."),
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
    let large = shown(&mut god, "goto 4295015296");
    assert!(large.contains("that room # is too large"), "{large}");
    let made = shown(&mut god, "goto 48000east");
    assert!(made.contains("You form order out of chaos"), "{made}");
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
        ("4294967297 4294967297", outside),
        ("922337203685477580812 922337203685477580812", outside),
        ("-922337203685477580899 1", outside),
        ("-4294967295 -4294967295", outside),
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
fn what_is_of_no_kind_is_no_key() {
    const KEY: i32 = 62;
    const PAWNSHOP: i32 = 2633;
    const NO_KEY: &str = "You do not have the proper key for that.";
    let world = quiet_world("nobody");
    edit(&world, "tinyworld.wld", QUIET_ROOM, |room| {
        doors(room, &[("gate", KEY), ("hatch", 0), ("panel", -1)])
    });
    god(&world);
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

    problems.extend(new_reports(&world));
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::what_is_of_no_kind_is_no_key");
    world.delete();
}

/// The program of a monster loads an item as long as there are fewer of it than the zones allow, and
/// none that no zone brings. Before compat/0198 the limit was looked up behind the end of the table.
#[test]
fn a_monster_loads_what_there_is_room_for() {
    const BEGGAR: i32 = 3065;
    const KEY_OF_GEE: i32 = 18531; // five at most
    const BOTTLE: i32 = 3001; // no zone brings one, but shops have some
    let world = quiet_world("mpload");
    let programs = [("key", KEY_OF_GEE), ("bottle", BOTTLE)]
        .map(|(word, item)| format!(">speech_prog p {word}\nmpload o {item}\nsay Done.\n~\n"));
    let folder = world.lib().join("mobprogs");
    fs::write(folder.join("loads.prg"), programs.concat() + "@\n").unwrap();
    // The last line is read twice if it has an end.
    fs::write(folder.join("mobprog.ini"), format!("{BEGGAR} loads")).unwrap();
    god(&world);
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let count = |god: &mut Client, item: i32, name: &str| {
        let shown = shown(god, &format!("where {item}"));
        shown.lines().filter(|line| line.contains(name)).count()
    };
    let keys = |god: &mut Client| count(god, KEY_OF_GEE, "the key of gee");
    let bottles = |god: &mut Client| count(god, BOTTLE, "a bottle of beer");
    let (before, in_shops) = (keys(&mut god), bottles(&mut god));
    assert!(before < 5, "{before}");
    shown(&mut god, &format!("load mob {BEGGAR}"));
    // Two keys more than there is room for.
    let words = std::iter::repeat_n("key", 5 - before + 2);
    for word in words.chain(["bottle"]) {
        god.send(format!("say {word}"));
        god.expect("Done.");
    }
    let refused = world
        .log()
        .matches("tried to create a restricted object!")
        .count();
    let after = (keys(&mut god), bottles(&mut god), refused);
    assert_eq!(after, (5, in_shops, 3));
    let reports = new_reports(&world);
    drop(server);
    assert!(reports.is_empty(), "{reports:#?}");
    world.delete();
}

/// A lock opens by the spell for it, also if nothing is behind the door. The server looked for the
/// other side of it there, and ended.
#[test]
fn a_lock_with_nothing_behind_it_opens() {
    const CABIN: i32 = 33002; // with an oaken door to the west, to 22001
    let world = quiet_world("knock");
    person(&world, MORTAL, |save| {
        let mage = Class::Mage as usize;
        skilled(save, 1 << mage, mage..mage + 1, 50);
        save.in_room = CABIN;
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut mortal = enter(&server, MORTAL);
    let ends = ["The lock quickly yields", "You lost"];
    let yields = (0..20).any(|_| {
        mortal.send("cast 'knock' oak");
        let said = mortal.wait_for(&ends, Duration::from_secs(20));
        matches!(said, Some((0, _)))
    });
    assert!(yields, "no lock yields: {:#?}", new_reports(&world));
    let ended = server.wait(Duration::from_secs(1));
    let said = ended.is_none().then(|| {
        let opens = shown(&mut mortal, "open oak");
        opens + &shown(&mut mortal, "west")
    });
    drop((mortal, server));
    let reports = new_reports(&world);
    assert!(reports.is_empty(), "{reports:#?}");
    let said = said.unwrap_or_else(|| panic!("{ended:?}"));
    assert!(lacks("Ok.", &said).is_none(), "{said}");
    assert!(
        lacks("Alas, you cannot go that way", &said).is_none(),
        "{said}"
    );
    world.delete();
}

/// A scroll, a wand or a staff.
pub fn magic(name: &str, type_flag: u8, value: [i32; 4], position: i16) -> Object {
    Object {
        type_flag,
        value,
        name: name.into(),
        short: format!("a {name}").into(),
        ..item(1, position)
    }
}

/// The file may leave the name of a monster or an item empty, or give it a line that is too long to
/// be kept. Before compat/0170 there was no text for it, and whoever asked every kind for its name
/// ended the server: somebody new who says how they want to be called, a god who loads something by
/// name, and a program. Room 5671 has no name in the shipped world, and was called "(null)".
#[test]
fn a_kind_may_have_no_name() {
    const JAMIE: i32 = 1801; // has a program
    const NAMELESS_ROOM: i32 = 5671;
    let world = quiet_world("nameless");
    let long = "a".repeat(5_000);
    for (file, empty, too_long) in [("tinyworld.mob", 3060, 3061), ("tinyworld.obj", 2, 3)] {
        for (number, name) in [(empty, ""), (too_long, &long)] {
            edit(&world, file, number, |record| {
                let (_, others) = record.split_once("~\n").unwrap();
                format!("#{number}\n{name}~\n{others}")
            });
        }
    }
    fs::write(
        world.lib().join("progs/mobprogs/newbie/jamie.prg"),
        ">speech_prog(pray, me=$t) {\n  LoadObjOnChar(me, \"zzyxqv\")\n  [\n  say Amen.\n  ]\n}\n",
    )
    .unwrap();
    god(&world);
    person(&world, MORTAL, |save| save.home = NAMELESS_ROOM);
    let server = world.start();

    let mut newcomer = server.connect();
    newcomer.send("Zzyxqv");
    newcomer.expect("Did I get that right, Zzyxqv (Y/N)?");
    newcomer.hang_up();

    let mut god = enter(&server, GOD);
    for (command, answer) in [
        ("load mobile zzyxqv", "There is no such monster."),
        ("load object zzyxqv", "There is no such object."),
        ("mpstat zzyxqv", "There is no such monster."),
        ("opstat zzyxqv", "There is no such object."),
    ] {
        let said = shown(&mut god, command);
        assert!(said.contains(answer), "{command}: {said}");
    }
    shown(&mut god, &format!("load mobile {JAMIE}"));
    god.send("say pray");
    god.expect("Amen.");

    let mortal = enter(&server, MORTAL);
    let place = line_with(&shown(&mut god, "where"), "[5671]");
    assert!(!place.contains("null"), "{place}");
    mortal.reset();
    god.leave();
    server.stop();
    world.shows_commands("game::a_kind_may_have_no_name");
    world.delete();
}

/// Commands have room for a line that one can type. A program can put a longer one together, and so
/// can `vprint` for a player to whom a program has given a variable. Before compat/0261 such a line
/// wrote over the stack.
#[test]
fn no_line_is_longer_than_a_typed_one() {
    const JAMIE: i32 = 1801;
    const LONGEST: usize = 254;
    let world = quiet_world("long");
    let long = "z".repeat(150);
    fs::write(
        world.lib().join("progs/mobprogs/newbie/jamie.prg"),
        format!(
            ">speech_prog(pray, me=$t, ch=$n) {{\n  %x = \"{long}\"\n  SetVar(ch, \"x\", x)\n  [\n  \
             say $x$x$x\n  say Amen.\n  ]\n}}\n\
             >speech_prog(curse, me=$t) {{\n  %x = \"{long}\"\n  [\n  dispel a $x$x$x\n  \
             say Alas.\n  ]\n}}\n"
        ),
    )
    .unwrap();
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
        save.flags = 1 << 9; // PLR_ECHO: they read what they say
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    shown(&mut god, &format!("load mobile {JAMIE}"));
    god.send("say pray");
    let of_the_monster = god.expect("Amen.");
    let own = shown(&mut god, "vprint say ~x~x~x");
    // The sanitizer tells of each place only once, so this comes before the monster does the same.
    shown(&mut god, "vprint dispel a ~x~x~x");
    let of_the_player = new_reports(&world);
    god.send("say curse");
    god.expect("Alas.");
    let reports = new_reports(&world);
    drop(server);
    assert!(reports.is_empty(), "{of_the_player:#?} {reports:#?}");
    // Sunrise can add a 'z' in "horizon" between the prompt and the echo.
    let words = "z".repeat(LONGEST - "say ".len());
    for (said, verb) in [(of_the_monster, "says"), (own, "You say")] {
        let speech = format!("{verb} '{words}'");
        assert_eq!(said.matches(&speech).count(), 1, "{said}");
    }
    world.delete();
}

/// Whoever dies of a spell is gone at once, and the spell is over for them. Before compat/0135 the
/// server went on with memory that it had given back: under water, where such a spell strikes
/// everybody, with the next bolt; with the next spell of a scroll; and with a staff, whose power
/// had killed the one who would have been next.
#[test]
fn a_spell_is_over_for_whom_it_has_killed() {
    const BURNING_HANDS: i32 = 5;
    const SHOCKING_GRASP: i32 = 37;
    let world = quiet_world("struck");
    edit(&world, "tinyworld.wld", QUIET_ROOM, |room| {
        let (begins, under_water) = ("\n134 0 2\n", "\n134 0 9\n");
        assert!(room.contains(begins), "{room}");
        room.replace(begins, under_water)
    });
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
        save.class = 1;
        save.level = [0; 16];
        save.level[0] = 100;
        save.max_level = save.level;
        let [first, second, third] = [BURNING_HANDS; 3];
        save.objects = vec![
            magic("scroll", 2, [100, first, second, third], -1),
            magic("staff", 4, [100, 9, 9, SHOCKING_GRASP], HOLD),
        ];
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut problems = Vec::new();
    for (beggars, command) in [
        (1, "cast 'shocking grasp' beggar"),
        (1, "cast 'electrocute' beggar"),
        (1, "recite scroll beggar"),
        (4, "use staff"),
    ] {
        for _ in 0..beggars {
            shown(&mut god, "load mob 3065");
        }
        let said = shown(&mut god, command);
        // One of them may have saved themselves from all of it, but that is luck.
        if !said.contains("beggar is dead!") {
            problems.push(format!("{command}: {said}"));
        }
        shown(&mut god, "purge");
        problems.extend(
            new_reports(&world)
                .into_iter()
                .map(|r| format!("{command}: {r}")),
        );
    }
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::a_spell_is_over_for_whom_it_has_killed");
    world.delete();
}

/// A scroll looks for the same name three times, and another one makes a zombie of a corpse three
/// times. Before compat/0254 the first gave the same memory back three times, and of the second there
/// were three zombies.
#[test]
fn what_a_spell_works_on_ends_once() {
    const ANIMATE_DEAD: i32 = 63;
    const LOCATE_OBJECT: i32 = 31;
    const BEGGAR: i32 = 3065;
    let world = quiet_world("words");
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
        save.class = 1;
        save.level = [0; 16];
        save.level[0] = 100;
        save.max_level = save.level;
        let thrice = |name, spell| magic(name, 2, [100, spell, spell, spell], -1);
        save.objects = vec![
            thrice("scroll", LOCATE_OBJECT),
            thrice("parchment", ANIMATE_DEAD),
        ];
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    shown(&mut god, &format!("load mob {BEGGAR}"));
    // The beggar can save themselves from some of it.
    let dies = |_| shown(&mut god, "cast 'shocking grasp' beggar").contains("beggar is dead!");
    assert!((0..20).any(dies), "the beggar lives");
    let mut problems = Vec::new();
    for (command, shows, answer, times) in [
        ("recite scroll zzyxqv", "", "where zzyxqv is located", 3),
        ("recite parchment corpse", "look", "slowly animating", 1),
    ] {
        let said = shown(&mut god, command) + &shown(&mut god, shows);
        if said.matches(answer).count() != times {
            problems.push(format!("{command}: {said}"));
        }
        let reports = new_reports(&world).into_iter();
        problems.extend(reports.map(|r| format!("{command}: {r}")));
    }
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.delete();
}

/// Somebody can be dead when what they use is through with them, and then their corpse has it. A
/// potion of fear makes them run, and the greetings of many shipped monsters begin with `kill $n`.
/// Whoever reads a scroll can die of the last wish of the one that it kills. Before compat/0231 the
/// server ended if they had it in their hand. It can also be gone before them: here a greeting
/// makes them destroy it. Whatever is used up is gone once.
#[test]
fn whoever_uses_something_may_be_dead_before_it_is_gone() {
    const SLAYER: i32 = 549;
    const MARTYR: i32 = 537;
    // Nobody here saves themselves from fear, and they get away 7 times in 9. So they die of one of
    // these, and seldom of the last spell of it: something is left to do for the dead.
    const MANY: usize = 30;
    // `number(1,100) < 100` is false once in 100 times, so a program of 100 percent does not always run.
    const ALWAYS: u8 = 101;
    const SOON: Duration = Duration::from_secs(20);
    let world = quiet_world("last_drink");
    edit(&world, "tinyworld.wld", QUIET_ROOM, |room| {
        let ways = (0..6).map(|way| format!("D{way}\n~\n~\n0 -1 {ARENA}\n"));
        room.strip_suffix("S\n").unwrap().to_owned() + &ways.collect::<String>() + "S\n"
    });
    let monsters = [
        (
            SLAYER,
            "slayer",
            // Who has this much to hit with misses nobody of level 40 who fights nobody.
            "50 -120 -30 30000 50d50+500",
            format!(
                ">all_greet_prog {ALWAYS}\nif name($n) == propseven\nmpforce $n junk cup\nelse\nkill $n\n\
                 endif\n~\n"
            ),
        ),
        (
            MARTYR,
            "martyr",
            "1 20 10 1 1d1+0",
            format!(">death_prog {ALWAYS}\nmpforce slayer kill $n\n~\n"),
        ),
    ];
    for (number, name, fights, program) in monsters {
        edit(&world, "tinyworld.mob", number, |_| {
            format!(
                "#{number}\n{name}~\na {name}~\nA {name} is here.\n~\nNobody looks at it.\n~\n\
                 2 0 0 A 1\n{fights}\n-1 0 1 0\n8 8 1 0 0 0\n"
            )
        });
        let file = world.lib().join(format!("mobprogs/{name}.prg"));
        fs::write(file, program + "@\n").unwrap();
    }
    // The last line is read twice if it has an end.
    let list = format!("{MARTYR} martyr\n{SLAYER} slayer");
    fs::write(world.lib().join("mobprogs/mobprog.ini"), list).unwrap();
    god(&world);
    // Food can let out a spell, too, and is poisoned here: `APPLY_EAT_SPELL`.
    let meal = Object {
        affects: [(31, 66); 5],
        ..magic("meal", 19, [1, 0, 0, 1], -1)
    };
    let people = [
        // One that no file has, in the bag and in the hand.
        (
            "propone",
            -1,
            magic("potion", 10, [20, 66, 66, 66], -1),
            "quaff",
        ),
        (
            "proptwo",
            HOLD,
            magic("potion", 10, [20, 66, 66, 66], -1),
            "quaff",
        ),
        // The middleblue potion, 3873, which a shop sells.
        (
            "propthree",
            HOLD,
            magic("potion", 10, [20, 15, 39, 66], -1),
            "quaff",
        ),
        ("propfour", -1, meal, "eat"),
        // The vellum scroll, 16715, of fireball, and a staff of the same, which nobody destroys.
        (
            "propfive",
            HOLD,
            magic("scroll", 2, [20, 26, -1, -1], -1),
            "recite",
        ),
        (
            "propsix",
            HOLD,
            magic("staff", 4, [20, 9, 9, 26], -1),
            "use",
        ),
    ];
    for (name, place, thing, _) in &people {
        person(&world, name, |save| {
            let mage = Class::Mage as usize;
            skilled(save, 1 << mage, mage..mage + 1, 40);
            save.conditions = [0, 0, 24];
            save.saving_throws = [100; 5];
            (save.points.max_hit, save.points.hit) = (1, 1);
            // Each has a name of its own: what is carried is found before what is held.
            let one = |n: usize| Object {
                name: format!("thing{n}").into(),
                position: if n == 0 { *place } else { -1 },
                ..thing.clone()
            };
            save.objects = (0..MANY).map(one).collect();
        });
    }
    // This one is told to destroy it as soon as they run away. That none of the 15 spells makes them run
    // comes once in 6 billion runs.
    const CUPS: usize = 5;
    person(&world, "propseven", |save| {
        let mage = Class::Mage as usize;
        skilled(save, 1 << mage, mage..mage + 1, 40);
        save.saving_throws = [100; 5];
        save.objects = vec![magic("cup", 10, [20, 66, 66, 66], -1); CUPS];
    });
    // Whoever lives has one of armor in the hand and one in the bag.
    person(&world, MORTAL, |save| {
        let armor = |name: &str, place| Object {
            name: name.into(),
            ..magic("potion", 10, [20, 1, -1, -1], place)
        };
        save.objects = vec![armor("held", HOLD), armor("carried", -1)];
    });
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    for (room, monster) in [(ARENA, SLAYER), (QUIET_ROOM, SLAYER)] {
        shown(&mut god, &format!("goto {room}"));
        shown(&mut god, &format!("load mob {monster}"));
    }
    let mut problems = Vec::new();
    for (name, place, _, command) in &people {
        // The scroll and the staff need one that is alive.
        shown(&mut god, "purge martyr");
        shown(&mut god, &format!("load mob {MARTYR}"));
        let mut one = enter(&server, name);
        // The martyr never saves themselves from the fire, dies of it, and has one last wish. So the first
        // scroll or tap of the staff is the last one, or something is wrong.
        let tries = match *command {
            "recite" | "use" => 1,
            _ => MANY,
        };
        let is_dead = (0..tries).any(|n| {
            if *place == HOLD {
                one.send(format!("hold thing{n}"));
            }
            // The others are for whoever has them, or for everybody.
            let whom = if *command == "recite" { " martyr" } else { "" };
            one.send(format!("{command} thing{n}{whom}"));
            one.send("save");
            let answer = one.wait_for(&["Saving.", "You are dead!"], SOON);
            let is_dead = answer.is_none_or(|(which, _)| which == 1);
            if !is_dead {
                // If the first blow misses, their flight ends that fight, and no other begins.
                shown(&mut god, &format!("transfer {name}"));
            }
            is_dead
        });
        if !is_dead {
            let told = one.transcript();
            let last = told.split("Enter the game").last().unwrap();
            problems.push(format!("{name} lives: {last}"));
        }
        problems.extend(new_reports(&world));
        if let Some(how) = server.wait(Duration::from_secs(1)) {
            problems.push(format!("{name}: the server ended, {how}"));
            break;
        }
    }
    if server.ended().is_none() {
        let mut one = enter(&server, "propseven");
        for _ in 0..CUPS {
            shown(&mut one, "quaff cup");
            shown(&mut god, "transfer propseven");
        }
        let left = shown(&mut one, "quaff cup");
        assert!(left.contains("You do not have that item"), "{left}");
        let told = one.transcript();
        assert!(told.contains("has forced you to 'junk cup'"), "{told}");
        // So each time it was the one that they were drinking.
        assert_eq!(told.matches("You quaff a cup").count(), CUPS, "{told}");
        let mut one = enter(&server, MORTAL);
        for potion in ["held", "carried"] {
            let said = shown(&mut one, &format!("quaff {potion}"));
            assert!(said.contains("You quaff a potion"), "{said}");
            let again = shown(&mut one, &format!("quaff {potion}"));
            assert!(again.contains("You do not have that item"), "{again}");
        }
    }
    drop(server);
    // The server also says so if something is destroyed that is gone already.
    problems.extend(new_reports(&world));
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::whoever_uses_something_may_be_dead_before_it_is_gone");
    world.delete();
}

/// A staff of creeping doom, and a wand with a number that is no spell, ended the server before
/// compat/0136.
#[test]
fn a_staff_and_a_wand_can_have_any_spell() {
    const CREEPING_DOOM: i32 = 127;
    const NONE: i32 = 142;
    let world = quiet_world("any_spell");
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
        save.objects = vec![
            magic("staff", 4, [100, 9, 9, CREEPING_DOOM], HOLD),
            magic("wand", 3, [100, 9, 9, NONE], -1),
        ];
    });
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut problems = Vec::new();
    for (command, answer) in [
        ("use staff", "A huge swarm of voracious insects"),
        ("remove staff", "You stop using"),
        ("hold wand", "You grab onto a wand."),
        ("use wand me", "The wand seems powerless."),
    ] {
        let said = shown(&mut god, command);
        if !said.contains(answer) {
            problems.push(format!("{command}: {said}"));
        }
    }
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands("game::a_staff_and_a_wand_can_have_any_spell");
    world.delete();
}

/// A druid brews potions of four times their own level. Before compat/0137 only the rest after 256
/// counted. So one of level 65 brewed potions of level 4, and level 64 is level 0, with which some
/// spells ended the server.
#[test]
fn a_druid_of_a_high_level_can_brew() {
    const BREW: usize = 144;
    const REAGENT_OF_INVISIBILITY: i16 = 8733;
    let world = quiet_world("druid");
    // A mortal's skill falls to 90 on login. A mishap can then stun the
    // brewer before the drink. The brewing comparison checks those mishaps.
    // Here an immortal still makes the same level 256 potion.
    person(&world, GOD, |save| {
        save.trust = 1;
        save.god_info = [1, 0];
        save.class = 1 << Class::Druid as i32;
        save.level = [0; 16];
        save.level[Class::Druid as usize] = 64;
        save.max_level = save.level;
        save.skills = vec![(0, 0); BREW + 1];
        save.skills[BREW] = (90, 0);
        save.points.max_mana = 500;
        save.points.mana = 500;
        save.objects = vec![Object {
            vnum: REAGENT_OF_INVISIBILITY,
            ..item(1, -1)
        }];
    });
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut druid = enter(&server, GOD);
    let brewed = shown(&mut druid, "brew invisibility");
    assert!(brewed.contains("You mix some reagents"), "{brewed}");
    let saved = Save::decode(&fs::read(world.save_path(GOD)).unwrap()).unwrap();
    let potion = saved.objects.iter().find(|item| item.vnum == 6649).unwrap();
    assert_eq!(potion.value[0], 256);
    let drunk = shown(&mut druid, "quaff vial");
    assert!(
        drunk.contains("You blend in with the surrounding foliage"),
        "{drunk}"
    );
    drop(server);
    world.shows_commands("game::a_druid_of_a_high_level_can_brew");
    world.delete();
}

/// The corpse of a player that the server keeps for its next start. This one is made up.
fn keep_a_corpse(world: &World) -> std::path::PathBuf {
    let kept = world.lib().join("corpsedata.dat");
    fs::write(&kept, "of somebody else").unwrap();
    kept
}

/// Repeats a command that can fail by chance, until it says one of `ends`.
pub fn until(client: &mut Client, command: &str, ends: &[&str]) -> String {
    let mut said = String::new();
    for _ in 0..40 {
        said = shown(client, command);
        if ends.iter().any(|end| said.contains(end)) {
            return said;
        }
    }
    panic!("{command}: none of {ends:?}, but {said}")
}

/// Somebody of these levels who knows all skills and spells well, and has what they cost.
pub fn skilled(save: &mut Save, class: i16, levels: std::ops::Range<usize>, level: u8) {
    save.class = class;
    save.level = [0; 16];
    save.level[levels].fill(level);
    save.max_level = save.level;
    save.abilities = [18; 7];
    save.conditions = [0, 24, 24];
    save.skills = vec![(95, 1); 350];
    (save.points.max_hit, save.points.hit) = (900, 900);
    (save.points.max_mana, save.points.mana) = (9_000, 9_000);
}

/// The items of the shipped world that are called corpses were nobody, and neither was a copy that
/// the clone spell made. Whoever tried to raise one ended the server, and before that it had deleted
/// the corpse of a player that it kept for the next start. The same came of a monster whose number
/// does not fit in 16 bits.
#[test]
fn only_who_has_lived_can_be_raised() {
    const RIVER: i32 = 8160; // with a bloated corpse, from the start
    const NOBODY: &str = "That's doesn't appear to be a real pc.";
    const CORPSES: [i32; 9] = [6049, 6824, 8020, 9490, 21101, 21102, 22038, 30200, 30205];
    let world = quiet_world("raise");
    person(&world, "propriver", |save| {
        let cleric = Class::Cleric as usize;
        skilled(save, 1 << cleric, cleric..cleric + 1, 21);
        save.home = RIVER;
        save.in_room = RIVER;
    });
    person(&world, MORTAL, |save| {
        let cleric = Class::Cleric as usize;
        skilled(save, 1 << cleric, cleric..cleric + 1, 50);
        save.points.gold = 1_000_000;
    });
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let kept = keep_a_corpse(&world);

    let mut cleric = enter(&server, "propriver");
    until(&mut cleric, "cast 'resurrection' corpse", &[NOBODY]);

    let mut god = enter(&server, GOD);
    let mut cleric = enter(&server, MORTAL);
    for number in CORPSES {
        for command in ["purge", &format!("load obj {number}"), "drop corpse"] {
            shown(&mut god, command);
        }
        until(&mut cleric, "cast 'resurrection' corpse", &[NOBODY]);
    }
    assert!(kept.exists(), "the corpse of a player is gone");

    for command in ["purge", "load mob 35006", "slay mouse"] {
        shown(&mut god, command);
    }
    const LIES_THERE: &str = "The corpse of a baby mouse is lying here.";
    let mut seen = shown(&mut cleric, "look");
    assert!(seen.contains(LIES_THERE), "{seen}");
    for _ in 0..40 {
        if !seen.contains(LIES_THERE) {
            break;
        }
        shown(&mut cleric, "cast 'resurrection' corpse");
        seen = shown(&mut cleric, "look");
    }
    assert!(!seen.contains("corpse") && seen.contains("mouse"), "{seen}");
    drop(server);
    world.shows_commands("game::only_who_has_lived_can_be_raised");
    world.delete();
}

/// Whoever has more hit points than they can have keeps them, whoever heals them, and it costs the
/// healer nothing: a cure took them away and as much of the cleric's experience, and an empathic
/// healing gave them to the cleric and took of their alignment.
#[test]
fn healing_takes_nothing_from_anybody() {
    /// One of a kind, of who can have 900.
    const MORE: &str = "Hit p.:[5000/";
    const WOUNDED: &str = "propwounded";
    let world = quiet_world("heal");
    god(&world);
    person(&world, MORTAL, |save| {
        let cleric = Class::Cleric as usize;
        skilled(save, 1 << cleric, cleric..cleric + 1, 50);
        save.points.exp = 1_000_000;
        save.alignment = 0;
    });
    person(&world, WOUNDED, |save| {
        (save.points.max_hit, save.points.hit) = (900, 900);
    });
    let server = world.start();
    let mut god = enter(&server, GOD);
    let mut cleric = enter(&server, MORTAL);
    let _wounded = enter(&server, WOUNDED);
    let is = |god: &mut Client, who: &str| {
        let all = stat(god, who);
        ["Hit p.", "Exp:", "Align["].map(|part| line_with(&all, part))
    };
    let before = is(&mut god, MORTAL);
    let spells = [
        ("cure light", "You get"),
        ("cure serious", "You get"),
        ("cure critic", "You get"),
        ("heal", "You get"),
        ("empathic heal", "You use empathic healing"),
    ];
    for (spell, done) in spells {
        let cast = format!("cast '{spell}' {WOUNDED}");
        // An hour cuts everybody down to what they can have, and comes every 75 seconds.
        let mut keeps = |_: &i32| {
            shown(&mut god, &format!("@set hitpts {WOUNDED} 5000"));
            let said = until(&mut cleric, &cast, &[done]);
            assert!(!said.contains("You lost"), "{spell}: {said}");
            stat(&mut god, WOUNDED).contains(MORE)
        };
        assert!((0..3).any(|time| keeps(&time)), "{spell}");
    }
    assert_eq!(is(&mut god, MORTAL)[1..], before[1..]);
    drop((god, cleric));
    server.stop();
    world.shows_commands("game::healing_takes_nothing_from_anybody");
    world.delete();
}

/// Sampling counts where the server looked for whose corpse it is. So after one sample the corpse of
/// a monster was that of a player, and whoever took something out of it deleted the corpse of a
/// player that the server kept for its next start. Whoever sampled nobody's corpse ended the server,
/// and any weapon of kind 4 passed for a sample, of the monster that has the number of its damage.
#[test]
fn a_sample_is_of_a_monster_and_leaves_it_one() {
    const WHIP: i32 = 5102;
    let world = quiet_world("sample");
    person(&world, MORTAL, |save| skilled(save, 0x7ff, 0..11, 50));
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let kept = keep_a_corpse(&world);
    let mut god = enter(&server, GOD);
    let mut shifter = enter(&server, MORTAL);

    // Only the first sample made it a player's, whether it went well or not.
    let mut wafer = false;
    for _ in 0..40 {
        for command in ["purge", "load mob 3065", "slay beggar"] {
            shown(&mut god, command);
        }
        wafer |= shown(&mut shifter, "sample corpse").contains("a clean wafer");
        let got = shown(&mut shifter, "get all corpse");
        assert!(got.contains("There was"), "{got}");
        assert!(kept.exists(), "the corpse of a player is gone");
        if wafer {
            break;
        }
    }
    assert!(wafer, "40 samples have failed");
    let seen = shown(&mut shifter, "look");
    assert!(seen.contains("The corpse of a beggar"), "{seen}");
    shifter.send("aura decompose");
    shifter.expect("breaks down all of the dead matter");
    let seen = shown(&mut shifter, "look");
    assert!(!seen.contains("The corpse of a beggar"), "{seen}");

    for command in ["purge", &format!("load obj {WHIP}"), "drop whip"] {
        shown(&mut god, command);
    }
    let shifted = shown(&mut shifter, "shift whip");
    assert!(shifted.contains("That's not a corpse."), "{shifted}");

    for command in ["purge", "load obj 8020", "drop corpse"] {
        shown(&mut god, command);
    }
    let sampled = shown(&mut shifter, "sample corpse");
    assert!(sampled.contains("no more good samples"), "{sampled}");

    // What was cut out of the beggar is still a sample after another login.
    shifter.leave();
    let mut shifter = enter(&server, MORTAL);
    shown(&mut shifter, "drop sample");
    until(&mut shifter, "shift sample", &["shifting!", "not powerful"]);
    drop(server);
    world.shows_commands("game::a_sample_is_of_a_monster_and_leaves_it_one");
    world.delete();
}

/// A hide and a ration are called after whom the corpse is of. The server cut that out of the short
/// name of the corpse by counting letters, and read behind the name of a corpse that says nobody.
#[test]
fn a_hide_says_what_it_is_of() {
    const HIDES: [(i32, &str); 5] = [
        (6714, "a corpse"),
        (6049, "A dead deer"),
        (30200, "a fresh corpse"),
        (9490, "a frost giant"),
        (22038, "an elven priest"),
    ];
    const RATIONS: [(i32, &str); 2] = [(8020, "A bloated corpse"), (9490, "a frost giant")];
    let world = quiet_world("hides");
    person(&world, MORTAL, |save| skilled(save, 0x7ff, 0..11, 50));
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut mortal = enter(&server, MORTAL);
    // Each try takes a corpse, whether it goes well or not.
    let mut works = |number: i32, command: &str, done: &str| {
        for _ in 0..40 {
            for command in ["purge", &format!("load obj {number}"), "drop corpse"] {
                shown(&mut god, command);
            }
            let said = shown(&mut mortal, command);
            if said.contains(done) {
                return said + &shown(&mut mortal, "look");
            }
        }
        panic!("40 times {command} have failed");
    };
    for (number, of) in HIDES {
        let said = works(number, "tan helm", "You ply your trade");
        let hide = format!("the result is a helm made out of {of} hide.");
        assert!(said.contains(&hide), "{number}: {said}");
    }
    for (number, of) in RATIONS {
        let seen = works(number, "ration corpse", "You carve up a fat ration.");
        let ration = format!("A Ration of {of} is lying on the ground.");
        assert!(seen.contains(&ration), "{number}: {seen}");
    }
    drop(server);
    world.shows_commands("game::a_hide_says_what_it_is_of");
    world.delete();
}

/// The copy of a corpse had no timer, and lay there for ever. It goes with the first one now, or
/// earlier if somebody takes it away: then its timer goes too, and does not go off for what is not
/// there any more.
#[test]
fn a_copy_of_a_corpse_rots() {
    use conformance::compare::START;
    use conformance::lockstep::{Held, Outside};

    fn hear(held: &mut Held, who: usize, pulses: usize) -> String {
        let mut said = String::new();
        for _ in 0..pulses {
            let report = held.pulse();
            assert_eq!(report.ended, None);
            said += &String::from_utf8_lossy(&report.heard[who].as_ref().unwrap().text);
        }
        said
    }

    fn watch(held: &mut Held, expected: [usize; 5]) {
        const DISSOLVES: &str = "The corpse of a beggar dissolves.";
        for (hour, count) in expected.into_iter().enumerate() {
            let said = hear(held, 0, 300);
            assert_eq!(
                said.matches(DISSOLVES).count(),
                count,
                "hour {}: {said}",
                hour + 1
            );
        }
    }

    fn login(held: &mut Held, who: usize, name: &str) {
        held.connect(false);
        expect(held, who, "wish to be known? ");
        for (line, reply) in [
            (name, "Password: "),
            (PASSWORD, "PRESS RETURN: "),
            ("", "Pick one: "),
        ] {
            held.send(who, line);
            expect(held, who, reply);
        }
        answer(held, who, "1");
    }

    fn expect(held: &mut Held, who: usize, reply: &str) -> String {
        let mut said = String::new();
        for _ in 0..100 {
            said += &hear(held, who, 1);
            if said.contains(reply) {
                return said;
            }
        }
        panic!("missing {reply}: {said}");
    }

    fn answer(held: &mut Held, who: usize, command: &str) -> String {
        held.send(who, command);
        held.send(who, "save");
        expect(held, who, "Saving.")
    }

    // One spell in twenty makes a copy. Use the same draws and pulses each time.
    fn clone(held: &mut Held) {
        for _ in 0..200 {
            for line in [
                "purge",
                "load mob 3065",
                "slay beggar",
                &format!("restore {GOD}"),
            ] {
                held.send(0, line);
            }
            let said = answer(held, 0, "cast 'clone' corpse");
            if said.contains("You clone") {
                return;
            }
            assert!(said.contains("You fail to clone"), "{said}");
        }
        panic!("200 spells have failed");
    }

    let world = quiet_world("copies");
    // Keep every room and load just the beggars below.
    fs::write(
        world.lib().join("tinyworld.zon"),
        b"#1\nCopies~\n49999 30 6\nS\n$~\n",
    )
    .unwrap();
    person(&world, MORTAL, |save| skilled(save, 0x7ff, 0..11, 50));
    god(&world);
    let outside = Outside {
        time: START,
        seed: 1,
    };
    let (mut held, _) = Held::start(&world, World::START_BUILD, outside, None);
    login(&mut held, 0, GOD);
    clone(&mut held);
    // Each has its own timer. The carried copy also ages with the
    // caster's belongings, so it dissolves two hours before the original.
    watch(&mut held, [0, 0, 1, 0, 1]);
    let has = answer(&mut held, 0, "inventory");
    assert!(!has.contains("corpse"), "{has}");

    clone(&mut held);
    answer(&mut held, 0, "drop corpse");
    login(&mut held, 1, MORTAL);
    let mut aura = answer(&mut held, 1, "aura decompose");
    assert!(aura.contains("You create a "), "{aura}");
    aura += &hear(&mut held, 1, 20);
    assert!(
        aura.contains("breaks down all of the dead matter"),
        "{aura}"
    );
    let seen = answer(&mut held, 0, "look");
    assert!(!seen.contains("corpse"), "{seen}");
    let off = answer(&mut held, 1, "aura decompose");
    assert!(off.contains("De-activating decompose aura."), "{off}");
    // When this one goes, those two would have gone as well.
    held.send(0, "load mob 3065");
    answer(&mut held, 0, "slay beggar");
    watch(&mut held, [0, 0, 0, 0, 1]);
    let seen = answer(&mut held, 0, "look");
    assert!(!seen.contains("corpse"), "{seen}");
    held.stop();
    world.shows_commands("game::a_copy_of_a_corpse_rots");
    world.delete();
}

/// Whoever quits stays in memory for the menu and is in no room. Their aura, a monk's absorbing of
/// spells and a druid's forest went on, asked for what is in that room, and the server crashed.
#[test]
fn no_spell_goes_on_after_its_caster_has_quit() {
    const DRUID: &str = "propdruid";
    let world = quiet_world("after-quit");
    for name in [MORTAL, DRUID, "propstays"] {
        person(&world, name, |save| {
            skilled(save, 0x7ff, 0..11, 90);
            save.skills = vec![(95, 1); 400];
        });
    }
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut stays = enter(&server, "propstays");

    let aura = ["You create a "].as_slice();
    let charge = ["You are now absorbing"].as_slice();
    let forest = ["Waiting for another druid", "You now will convert"].as_slice();
    for (casters, command, begins) in [
        ([MORTAL].as_slice(), "aura decompose", aura),
        (&[MORTAL], "aura protection", aura),
        (&[MORTAL], "aura reflection", aura),
        (&[MORTAL], "aura fire", aura),
        (&[MORTAL], "charge on", charge),
        (&[MORTAL, DRUID], "cast 'enforest'", forest),
    ] {
        let mut casters: Vec<Client> = casters.iter().map(|name| enter(&server, name)).collect();
        let mut said = String::new();
        for caster in &mut casters {
            said = until(caster, command, begins);
        }
        assert!(said.contains(begins[begins.len() - 1]), "{said}");
        for caster in &mut casters {
            caster.quit();
        }

        // They stay at the menu. An aura that begins now has its first beat after the next one of
        // whatever went on.
        for command in ["load mob 3065", "slay beggar"] {
            shown(&mut god, command);
        }
        until(&mut stays, "aura decompose", aura);
        stays.expect("breaks down all of the dead matter");
        let ended = shown(&mut stays, "aura decompose");
        assert!(ended.contains("De-activating"), "{ended}");
        for caster in &mut casters {
            caster.leave_menu();
        }
    }
    drop((god, stays, server));
    world.delete();
}

/// Whoever called a second mount by magic from the saddle of the first stayed its rider as well,
/// until they left the game: no room showed it, and when it was to go somewhere, they went.
#[test]
fn a_new_mount_frees_the_old_one() {
    let world = quiet_world("two-mounts");
    person(&world, MORTAL, |save| {
        skilled(save, 0x7ff, 0..11, 50);
        save.alignment = 0;
    });
    god(&world);
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    let mut rider = enter(&server, MORTAL);
    let mounts = |god: &mut Client| {
        let looks = ["look", "look horse", "look 2.horse"];
        looks.map(|look| shown(god, look)).concat()
    };
    for _ in 0..2 {
        until(
            &mut rider,
            "cast 'mount'",
            &["You hop on your mount's back"],
        );
    }
    let riding = mounts(&mut god);
    let dismounts = shown(&mut rider, "dismount");
    let on_foot = mounts(&mut god);
    for horse in ["horse", "2.horse"] {
        shown(&mut god, &format!("force {horse} north"));
    }
    let led = shown(&mut rider, "look");
    // Whoever has left the game is no longer there to be named.
    rider.quit();
    rider.leave_menu();
    let gone = mounts(&mut god);
    let ended = server.wait(Duration::from_secs(1));
    drop((god, rider, server));
    let reports = new_reports(&world);

    let all = format!(
        "riding: {riding}\non foot: {dismounts}{on_foot}\nled: {led}\ngone: {gone}\n{ended:?} {reports:#?}"
    );
    assert!(ended.is_none() && reports.is_empty(), "{all}");
    assert_eq!(riding.matches("is ridden by").count(), 1, "{all}");
    assert_eq!(on_foot.matches("is ridden by").count(), 0, "{all}");
    assert!(!led.contains("Alas") && !led.contains("fall off"), "{all}");
    assert_eq!(gone.matches("is ridden by").count(), 0, "{all}");
    world.delete();
}

/// Whoever joined the probe of another psi and failed ended the server: it wanted to say whom they
/// had not probed, and had not looked that up yet.
#[test]
fn who_joins_a_probe_can_fail() {
    const JOINS: &str = "propjoins";
    let world = quiet_world("probe");
    // A try fails once in a hundred times, and gods need not wait after each.
    for name in [MORTAL, JOINS] {
        person(&world, name, |save| {
            skilled(save, 0x7ff, 0..11, 50);
            save.trust = 1;
        });
    }
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    shown(&mut god, "load mob 3065");
    let mut first = enter(&server, MORTAL);
    let mut second = enter(&server, JOINS);

    // None of so many fails in one run of the test in 500 million.
    const TRIES: usize = 2_000;
    let (mut failed, mut probed) = (false, false);
    for tried in 0..TRIES {
        if tried % 100 == 99 {
            // Each of them pays twice for a completed probe, 60 of their 9,000 mana.
            shown(&mut god, &format!("restore {MORTAL}"));
            shown(&mut god, &format!("restore {JOINS}"));
        }
        let waits = ["Waiting for another psi", "currently using probe"];
        until(&mut first, "probe beggar", &waits);
        let said = shown(&mut second, "probe");
        if said.contains("You try to probe a beggar, but fail") {
            failed = true;
            // The first one waits on.
            let still = shown(&mut first, "probe beggar");
            assert!(still.contains("currently using probe"), "{still}");
        } else {
            assert!(said.contains("Probing a beggar:"), "{said}");
            probed = true;
        }
        if failed && probed {
            break;
        }
    }
    assert!(
        failed && probed,
        "of {TRIES} probes failed: {failed}, went well: {probed}"
    );
    drop((god, first, second, server));
    world.delete();
}

/// Whoever failed to grow gills read that they had grown, and the room read a bare "%s". And
/// "canibalize a5" went on with whatever number the memory held.
#[test]
fn skills_say_what_has_come_of_them() {
    let world = quiet_world("skill-texts");
    // They fail every other time, and gods need not wait after each.
    person(&world, MORTAL, |save| {
        skilled(save, 0x7ff, 0..11, 50);
        save.skills = vec![(50, 1); 350];
        save.trust = 1;
    });
    god(&world);
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut watches = enter(&server, GOD);
    let mut shifter = enter(&server, MORTAL);

    until(&mut shifter, "gills", &["You try to form gills, but can't"]);
    let seen = shown(&mut watches, "look");
    let fails = "Gills start to open on Propmortal's neck, but then they suddenly close.";
    assert!(seen.contains(fails) && !seen.contains('%'), "{seen}");

    for typed in ["a5", "x", "", "0"] {
        let said = shown(&mut shifter, &format!("canibalize {typed}"));
        assert!(said.contains("Please include a number"), "{typed}: {said}");
    }
    let most = format!("canibalize {}", i32::MAX);
    let said = shown(&mut shifter, &most);
    assert!(said.contains("enough physical stamina"), "{said}");
    drop((watches, shifter, server));
    world.delete();
}

/// Some exits of the shipped world lead to rooms that do not exist. Whoever charged up through one
/// ended the server, and through any other one they fell into the void.
#[test]
fn nobody_charges_through_an_exit_to_nowhere() {
    const NAMELESS: i32 = 33773; // its door to the east
    let world = quiet_world("doorbash");
    person(&world, GOD, |save| {
        skilled(save, 0x7ff, 0..11, 50);
        save.skills = vec![(100, 1); 350];
        save.trust = 9;
        save.god_info = [1, -1]; // position, and every command group
    });
    let loaded = template::load(&world::files(&world.lib())).unwrap();
    let rooms = &loaded.definitions.rooms;
    let mut to_nowhere: Vec<_> = (rooms.iter())
        .flat_map(|(room, of)| of.exits.iter().map(move |(way, exit)| (room, way, exit)))
        .filter_map(|(room, way, exit)| Some((room, way, exit.as_ref()?)))
        .filter(|(_, _, exit)| exit.to != RoomNumber::NOWHERE && !rooms.contains_key(&exit.to))
        .collect();
    // Those that ended the server come first.
    to_nowhere.sort_by_key(|(_, way, _)| *way != Direction::Up);
    let up = (to_nowhere.iter()).filter(|(_, way, _)| *way == Direction::Up);
    assert_eq!((to_nowhere.len(), up.count()), (50, 4));

    let mut server = world.launch(Build::Normal, |command| World::hurry(command, QUICK));
    assert!(server.wait_until_ready(), "{}", world.log());
    let mut god = enter(&server, GOD);
    for (room, way, exit) in to_nowhere {
        let name = String::from_utf8_lossy(exit.keyword.as_bytes()).into_owned();
        let name = name.split(' ').next_back().unwrap_or_default();
        let name = if name.is_empty() { "door" } else { name };
        shown(&mut god, &format!("goto {}", room.0));
        let way = format!("{way:?}").to_lowercase();
        let said = shown(&mut god, &format!("doorbash {name} {way}"));
        assert!(
            said.contains("Alas, you cannot go that way"),
            "{room:?}: {said}"
        );
    }

    shown(&mut god, &format!("goto {NAMELESS}"));
    let said = shown(&mut god, "doorbash door east");
    assert!(
        said.contains("You slam into the door, and it bursts open!"),
        "{said}"
    );
    drop((god, server));
    world.delete();
}

/// Before a crash save the server tries whether the disk has room, and must not damage its own
/// memory by that.
#[test]
fn a_crash_is_saved_without_another_fault() {
    let world = quiet_world("panic");
    person(&world, MORTAL, |_| {});
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let mortal = enter(&server, MORTAL);
    server.crash();
    let kept = world.lib().join("panic.d").join(MORTAL);
    assert!(kept.exists(), "no crash save: {}", world.log());
    let reports = new_reports(&world);
    assert!(reports.is_empty(), "{reports:#?}");
    drop((mortal, server));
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

const HEARER: &str = "prophearer";

/// A god, a mortal who sees no colours and one who does, in one room of a server that has the
/// sanitizers, and what each of them types. Everything that `scene` says and all that the sanitizers
/// saw is a problem.
fn three_in_a_room(
    test: &str,
    change: impl Fn(&mut Save, &mut Save),
    scene: impl FnOnce(&mut Client, &mut Client, &mut Client) -> Vec<String>,
) {
    const COLORS: i32 = 1 << 12; // PLR_COLOR
    let world = quiet_world("codes");
    god(&world);
    let mut people = [MORTAL, HEARER].map(|name| {
        person(&world, name, |_| {});
        Save::decode(&fs::read(world.save_path(name)).unwrap()).unwrap()
    });
    let [mortal, hearer] = &mut people;
    (mortal.flags, hearer.flags) = (0, COLORS);
    change(mortal, hearer);
    for (name, save) in [MORTAL, HEARER].iter().zip(&people) {
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
    let mut server = world.launch(Build::Sanitize, |command| {
        World::hurry(command, QUICK);
        world.watch(command, Build::Sanitize);
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    let [mut god, mut mortal, mut hearer] = [GOD, MORTAL, HEARER].map(|n| enter(&server, n));
    let mut problems = scene(&mut god, &mut mortal, &mut hearer);
    drop(server);
    problems.extend(new_reports(&world));
    assert!(problems.is_empty(), "{problems:#?}");
    world.shows_commands(test);
    world.delete();
}

/// A problem, unless `wanted` is in what was `seen`.
pub fn lacks(wanted: &str, seen: &str) -> Option<String> {
    (!seen.contains(wanted)).then(|| format!("no {wanted:?} in {seen:?}"))
}

/// Somebody who typed a `$` and a letter in an order made the server look for a person or an item
/// that is not there, and that ended it for everybody. What is typed is only text now, and a code
/// for what is not there means nothing, whoever wrote it.
#[test]
fn a_code_for_what_is_not_there_is_shown_as_typed() {
    let scene = |god: &mut Client, mortal: &mut Client, hearer: &mut Client| {
        const ITEMS: &str = "$o $O $p $P $a $A $T $F";
        let typed = &format!("say $n $m $s $e $N $M $S $E {ITEMS} $x 5$");
        let mut problems = Vec::new();

        shown(mortal, &format!("order followers {typed}"));
        let order = format!("Propmortal issues the order '{typed}'.");
        problems.extend(lacks(&order, &shown(hearer, "")));

        shown(god, &format!("force {MORTAL} {typed}"));
        let told = format!("Propgod has forced you to '{typed}'.");
        problems.extend(lacks(&told, &shown(mortal, "")));

        // Each `$` takes the room of two until it is shown, and two are shown as one.
        let line = |start: &str| format!("{start}{}", "$".repeat((254 - start.len()) / 2 * 2));
        let start = format!("force {MORTAL} say ");
        shown(god, &line(&start));
        let told = "$".repeat((254 - start.len()) / 2);
        let told = format!("Propgod has forced you to 'say {told}'.");
        problems.extend(lacks(&told, &shown(mortal, "")));

        // The title of a message on a board, which nobody has written on yet.
        shown(god, "load obj 3096");
        shown(god, "drop board");
        mortal.send(format!("write {ITEMS}, $N by $n"));
        mortal.expect("Write your message.");
        mortal.send("@");
        shown(mortal, "read 1");
        let title = format!("Propmortal/  {ITEMS}, $N by $n.");
        problems.extend(lacks(&title, &shown(hearer, "")));

        // A program's texts do have codes: this is the text of nobody, and then of somebody.
        shown(god, "load mob 545");
        let codes = "she: $n, nobody: $N $M $S $E";
        shown(god, &format!("force chryseis mpsend here {codes} {ITEMS}"));
        let seen = format!("She: Chryseis, slave of Agamemnon, nobody: $N $M $S $E {ITEMS}");
        problems.extend(lacks(&seen, &shown(hearer, "")));
        let send = format!("mpsend char {HEARER} for $N: {ITEMS}");
        shown(god, &format!("force chryseis {send}"));
        let seen = format!("For Prophearer: {ITEMS}");
        problems.extend(lacks(&seen, &shown(hearer, "")));
        problems
    };
    let test = "game::a_code_for_what_is_not_there_is_shown_as_typed";
    three_in_a_room(test, |_, _| {}, scene);
}

/// One `$` at the end of what is read, or a `$C` without its colour, made the server read on in
/// whatever comes after that in memory.
#[test]
fn a_text_that_ends_in_a_dollar_ends_there() {
    let change = |mortal: &mut Save, hearer: &mut Save| {
        // Behind a text of fewer than some 24 bytes there is room, with zeros in it.
        mortal.description = b"Whatever you want to buy, it costs 5$".to_vec();
        hearer.description = b"Whatever you have read, mind the end$C".to_vec();
    };
    let scene = |_: &mut Client, mortal: &mut Client, hearer: &mut Client| {
        let mut problems = Vec::new();
        for reader in [mortal, hearer] {
            let after = |name: &str| format!("look {name}");
            let costs = shown(reader, &after(MORTAL));
            problems.extend(lacks("it costs 5$", &costs));
            let end = shown(reader, &after(HEARER));
            problems.extend(lacks("mind the end", &end));
        }
        problems
    };
    three_in_a_room(
        "game::a_text_that_ends_in_a_dollar_ends_there",
        change,
        scene,
    );
}

/// There was no end to how long a line becomes when each `$n` in it stands for a name, nor to the
/// first word of an item's name.
#[test]
fn names_make_no_line_longer_than_there_is_room_for() {
    const LONG: &str = "The Avatar of the antipaladin god Tempest"; // No monster's is longer.
    let change = |mortal: &mut Save, _: &mut Save| {
        let mut pie = item(0, -1);
        pie.type_flag = 19; // ITEM_FOOD
        pie.name = [&[b'x'; 150][..], b" pie"].concat();
        let mut harp = item(1, 17); // HOLD
        harp.vnum = 32_312; // An instrument, by which a bard can suggest something.
        mortal.objects = vec![pie, harp];
        mortal.class = 0x7ff;
        mortal.level[..11].fill(40);
        mortal.max_level = mortal.level;
        mortal.skills = vec![(100, 0); 250];
        (mortal.points.mana, mortal.points.max_mana) = (5_000, 5_000);
    };
    let scene = |god: &mut Client, mortal: &mut Client, hearer: &mut Client| {
        let mut problems = Vec::new();
        problems.extend(lacks("You taste the xxx", &shown(mortal, "taste pie")));

        let comes = |god: &mut Client| {
            shown(god, "purge");
            shown(god, "load mob 545");
            shown(god, &format!("string char chryseis short {LONG}"));
        };

        // A program's text, in which they do stand for names.
        comes(god);
        let codes = "$n".repeat(110);
        shown(god, &format!("force chryseis mpsend here {codes}"));
        problems.extend(lacks(&LONG.repeat(90), &shown(hearer, "")));

        // What a mortal types, in which they do not. Now and then, she does not listen. One time in
        // three that makes her angry, and she fights and listens no more, so another one comes.
        let said = format!("say {}", "$N".repeat(110));
        let persuaded = (0..20).any(|_| {
            comes(god);
            let answer = shown(mortal, &format!("suggest chryseis {said}"));
            answer.contains(&format!("{LONG} is persuaded."))
        });
        if !persuaded {
            problems.push(format!("she never listened: {}", mortal.transcript()));
        }
        let suggested = format!("Propmortal has suggested that {LONG} should '{said}'.");
        problems.extend(lacks(&suggested, &shown(hearer, "")));
        problems
    };
    let test = "game::names_make_no_line_longer_than_there_is_room_for";
    three_in_a_room(test, change, scene);
}

/// Whoever typed a name of more than 100 words had the server write past the end of its list of
/// them.
#[test]
fn a_name_may_have_as_many_words_as_a_line() {
    let scene = |_: &mut Client, mortal: &mut Client, hearer: &mut Client| {
        let many = ["a"; 120].join("-");
        let seen = shown(mortal, &format!("look {many}"));
        shown(mortal, "say Still here.");
        let problems = [
            lacks("You do not see that here.", &seen),
            lacks("Still here.", &shown(hearer, "")),
        ];
        problems.into_iter().flatten().collect()
    };
    let test = "game::a_name_may_have_as_many_words_as_a_line";
    three_in_a_room(test, |_, _| {}, scene);
}

/// Whoever looked at somebody on a horse read their own name in the place of the horse's, and in
/// that of the rider when they looked at the horse. By their score, riders sat on themselves.
#[test]
fn whoever_looks_at_a_rider_reads_what_they_ride() {
    let change = |mortal: &mut Save, _: &mut Save| {
        mortal.class = 0x7ff;
        mortal.level[..11].fill(40);
        mortal.max_level = mortal.level;
        mortal.skills = vec![(100, 0); 250];
    };
    let scene = |god: &mut Client, mortal: &mut Client, hearer: &mut Client| {
        shown(god, "load mob 3012");
        // Now and then, they fall off, or it moves out of the way.
        let mounted = (0..20).any(|_| {
            shown(mortal, "stand");
            shown(mortal, "mount horse").contains("You hop on A small horse's back.")
        });
        if !mounted {
            return vec![format!("they never got on: {}", mortal.transcript())];
        }
        let problems = [
            lacks(
                "Propmortal is mounted on A small horse.",
                &shown(hearer, "look propmortal"),
            ),
            lacks(
                "A small horse is ridden by Propmortal.",
                &shown(hearer, "look horse"),
            ),
            lacks("riding on A small horse.", &shown(mortal, "score")),
        ];
        problems.into_iter().flatten().collect()
    };
    let test = "game::whoever_looks_at_a_rider_reads_what_they_ride";
    three_in_a_room(test, change, scene);
}

/// "open the chest" looked for something that is called "the", and then for a door with the name
/// "chest". The last of the other words is still the name, so that a direction behind it means a
/// door.
#[test]
fn small_words_around_a_name_are_passed_over() {
    let scene = |god: &mut Client, mortal: &mut Client, _: &mut Client| {
        shown(god, "load obj 6826");
        shown(god, "drop chest");
        let typed = [
            ("open the chest", "Ok."),
            ("look in the chest", "chest ("),
            ("close chest ", "Ok."),
            ("look in  the  chest ", "It is closed."),
            ("look at the chest", "You see nothing special.."),
            ("open chest at", "Ok."),
            ("look at propmortal in the", "Propmortal"),
            ("look at the", "You do not see that here."),
            ("open chest north", "I see no chest there."),
        ];
        let done = typed.map(|(line, wanted)| lacks(wanted, &shown(mortal, line)));
        let mut problems: Vec<_> = done.into_iter().flatten().collect();
        // A shield lies in this room, over a trapdoor that is called so, too.
        shown(god, "goto 3897");
        shown(god, "transfer propmortal");
        let typed = [
            ("open shield down", "It seems to be locked."),
            ("open the shield down", "It seems to be locked."),
            ("open shield", "That's not a container."),
            ("open the shield", "That's not a container."),
        ];
        let done = typed.map(|(line, wanted)| lacks(wanted, &shown(mortal, line)));
        problems.extend(done.into_iter().flatten());
        // One of the receptionists in the town is called "the", too, and it hit them.
        shown(god, "noshout the propmortal ");
        problems.extend(lacks("ability to shout", &shown(mortal, "")));
        problems
    };
    let test = "game::small_words_around_a_name_are_passed_over";
    three_in_a_room(test, |_, _| {}, scene);
}

/// Of a bag on the floor "look in" said that it was carried. "put" went by the same answer, which it
/// took for where the other thing is.
#[test]
fn a_bag_on_the_floor_is_not_carried() {
    let scene = |god: &mut Client, mortal: &mut Client, _: &mut Client| {
        shown(god, "load obj 3032");
        shown(god, "drop bag");
        for (item, word) in [(3032, "bag"), (3011, "danish"), (3011, "danish")] {
            shown(god, &format!("load obj {item}"));
            shown(god, &format!("give {word} propmortal"));
        }
        let typed = [
            // What is carried comes first.
            ("put danish 2.bag", "You put a danish pastry in a bag"),
            ("look in 2.bag", "bag (here) :"),
            ("look in 2.bag", "a danish pastry"),
            ("examine 2.bag", "bag (here) :"),
            ("inventory", "a danish pastry"),
            ("put danish bag", "You put a danish pastry in a bag"),
            ("look in bag", "bag (carried) :"),
            ("look in bag", "a danish pastry"),
            ("get danish 2.bag", "You get a danish pastry from a bag"),
            ("inventory", "a danish pastry"),
        ];
        let done = typed.map(|(line, wanted)| lacks(wanted, &shown(mortal, line)));
        let mut problems: Vec<_> = done.into_iter().flatten().collect();
        shown(mortal, "put danish 2.bag");
        // Both are in the bags now, and neither anywhere else.
        for line in ["inventory", "look"] {
            let seen = shown(mortal, line);
            if seen.contains("danish") {
                problems.push(format!("a pastry is in two places: {seen:?}"));
            }
        }
        problems
    };
    let test = "game::a_bag_on_the_floor_is_not_carried";
    three_in_a_room(test, |_, _| {}, scene);
}
