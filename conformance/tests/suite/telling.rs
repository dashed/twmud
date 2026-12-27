//! Who reads what of something that is said or done: `game::telling` must tell everybody what the
//! server's own comm.c tells them (`drive/telling.c`), byte for byte and in the same order.

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::bank::Purses;
use conformance::compile::{Build, driver};
use conformance::land::{Character, Land, Own, Room, Thing};
use conformance::movement::flag::{
    ACT_IMMORTAL, ACT_ISNPC, ACT_LIQUID, AFF_BLIND, AFF_DETECT_INVISIBLE, AFF_GREAT_SIGHT,
    AFF_HIDE, AFF_INFRAVISION, AFF_INVISIBLE, AFF_PARALYSIS, AFF_TRUE_SIGHT, CLASS_PSI,
    CLASS_THIEF, DARK, INDOORS, PLR_MASK,
};
use conformance::places::Place;
use conformance::spock::{agrees, differs};
use conformance::telling::{Act, Event, How, Other, Ours, PLR_COLOR, Part, Say, Scene, Server};
use ephyra::Source;
use game::save::InFile;
use game::sight;
use game::telling::{To, colored};
use game::world::text::Text;

use self::looking::does;
use crate::shapes::{some_in_another_body, waits};
use crate::{cover, reaches, spock_test};

mod affects;
mod aliases;
mod asking;
mod bank;
mod bounded;
mod carrying;
mod clans;
mod consider;
pub(crate) mod counters;
mod crowds;
mod debts;
mod fame;
mod far;
mod guildhall;
mod guilds;
pub(crate) mod hero;
mod known;
mod lent;
mod looking;
mod meals;
mod notes;
mod oneself;
mod plants;
mod reading;
mod rent;
mod score;
mod settings;
mod shops;
mod socials;
mod stat;
mod together;
mod whereabouts;
mod who;

const STANDING: i64 = 8;
const SLEEPING: i64 = 4;

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("telling", Build::Normal))
}

/// In these scenes one god listens to every line. The C++ driver observes the messages on
/// that connection. Each must agree both with the file and with what the god reads in Rust.
fn with_the_log(god: usize, ours: &[Event], theirs: &[Event]) {
    let mut ours = ours.iter();
    for event in theirs {
        if let Event::Read(who, text) = event
            && *who == god
            && let Some(line) = text.as_bytes().strip_prefix(b"[")
            && let Some(line) = line.strip_suffix(b"]\n\r")
        {
            assert_eq!(ours.next(), Some(&Event::Log(line.into())));
        }
        assert_eq!(ours.next(), Some(event));
    }
    assert_eq!(ours.next(), None);
}

fn listens(ours: &mut Ours<'_>, server: &mut Server, god: usize) {
    server.hears(god);
    let id = ours.land.characters[god];
    ours.land
        .world
        .wants_to_read(id, game::channels::log::Wanted::from_bits(!0));
}

fn somebody(name: &str) -> Character {
    Character {
        room: Some(0),
        // What the server tells is the short description, also of a player.
        words: "nobody".into(),
        name: name.into(),
        level: 40,
        position: STANDING,
        ..Character::default()
    }
}

fn thing(words: &str, name: &str) -> Thing {
    Thing {
        words: words.into(),
        name: name.into(),
        ..Thing::default()
    }
}

/// Everybody plays, in one lit room.
fn scene(characters: Vec<Character>) -> Scene {
    Scene {
        connections: (0..characters.len()).map(Some).collect(),
        land: Land {
            rooms: vec![Room::default()],
            characters,
            items: vec![
                thing("sword long", "a long sword"),
                thing("apple", "an apple"),
            ],
            ..Land::default()
        },
        ..Scene::default()
    }
}

fn act(text: &str, to: To, actor: usize, other: Other) -> Act {
    Act {
        to,
        hidden: false,
        felt: false,
        unnoticed: false,
        actor,
        item: None,
        other,
        text: vec![Part::Coded(text.into())],
    }
}

/// What each of them has in hand and in the bank. The gold of whoever has a shape is with the shape. The
/// server leaves a copy of the number in the body that waits, and writes over it when they come back.
fn purses(server: &mut Server, people: &[Character]) -> Vec<Purses> {
    let mut purses = server.purses();
    for (who, purse) in purses.iter_mut().enumerate() {
        if waits(people, who) {
            purse[0] = 0;
        }
    }
    purses
}

/// What both tell, which has to be the same.
fn told(server: &mut Server, ours: &mut Ours, say: &Say) -> Vec<Event> {
    let (theirs, our) = (server.say(say), ours.say(say));
    assert_eq!(our, theirs, "{say:?}");
    our
}

// ---- Entry by entry ------------------------------------------------------------------------

/// Every byte behind a `$`, a `$C` and a `$c`, in the middle of a text and at its end.
#[test]
fn every_code_is_the_servers() {
    let mut server = Server::new(program());
    let scene = scene(vec![
        Character {
            flags: PLR_COLOR,
            sex: 1,
            ..somebody("Alia")
        },
        Character {
            sex: 2,
            ..somebody("Borin")
        },
        somebody("the thing"),
    ]);
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    let others = [
        Other::Nothing,
        Other::Character(1),
        Other::Character(2),
        Other::Item(1),
        Other::Text("many words".into()),
    ];
    let mut texts = 0;
    for start in [&b"a $"[..], b"a $C", b"a $c", b"a $$", b"$"] {
        for byte in 1..=u8::MAX {
            for end in [&b""[..], b" z"] {
                let text = [start, &[byte], end].concat();
                for sees in [false, true] {
                    let theirs = server.colored(&text, sees);
                    let our = Text::from(colored(&text, sees));
                    assert_eq!(our, theirs, "{sees} {}", text.escape_ascii());
                }
                texts += 1;
                // Our own texts are UTF-8.
                let Ok(text) = String::from_utf8(text) else {
                    continue;
                };
                for other in &others {
                    for item in [None, Some(0)] {
                        for actor in [0, 2] {
                            let say = Say::Act(Act {
                                item,
                                ..act(&text, To::Room, actor, other.clone())
                            });
                            told(&mut server, &mut ours, &say);
                        }
                    }
                }
            }
        }
    }
    println!("{texts} texts");
}

/// An `a` or an `an` by the first letter of the name, and the first word of a list by its letters.
#[test]
fn every_letter_makes_the_servers_article() {
    let mut server = Server::new(program());
    let mut scene = scene(vec![somebody("Alia"), somebody("Borin")]);
    let words = (1..=u8::MAX).map(|byte| Thing {
        words: vec![b'x', byte, b'y'].into(),
        ..thing("", "it")
    });
    let firsts = (1..=u8::MAX).map(|byte| Thing {
        words: vec![byte].into(),
        ..thing("", "it")
    });
    scene.land.items = words.chain(firsts).chain([thing("", "it")]).collect();
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    for item in 0..scene.land.items.len() {
        let text = act("$n: $a $o, $A $O", To::Actor, 0, Other::Item(item));
        let item = Some(item);
        told(&mut server, &mut ours, &Say::Act(Act { item, ..text }));
    }
}

/// A gift that nobody got kept the next thing that anybody did from the programs of monsters.
#[test]
fn a_program_notices_what_comes_after_a_gift_in_vain() {
    let mut server = Server::new(program());
    let named = |name: &str| Character {
        words: name.into(),
        ..somebody(name)
    };
    let has = |name, coins| Character {
        own: Some(Own {
            gold: [coins, 0],
            ..Own::default()
        }),
        ..named(name)
    };
    let monster = |name, body| Character {
        body: ACT_ISNPC | body,
        ..named(name)
    };
    let people = vec![
        has("ann", 100),
        has("ben", 2_000_000),
        monster("pool", ACT_LIQUID),
        monster("guard", 0),
    ];
    let mut scene = Scene {
        connections: vec![Some(0), Some(1)],
        watching: vec![3],
        ..scene(people)
    };
    scene.land.items[0].place = Place::Carried(0);
    for (to, refusal) in [("ben", "cant carry any more coins"), ("pool", "to that")] {
        server.lay_out(&scene);
        let gift = server.say(&does(0, "give", &format!(" 5 coins {to}")));
        let is_refused = |event: &Event| match event {
            Event::Read(0, text) => String::from_utf8_lossy(text.as_bytes()).contains(refusal),
            _ => false,
        };
        assert!(gift.iter().any(is_refused), "{gift:?}");
        let next = server.say(&does(0, "drop", " sword"));
        let sees = |event: &Event| matches!(event, Event::Saw(3, _));
        assert!(next.iter().any(sees), "after {gift:?}: {next:?}");
    }
}

/// A monster has no file, and what a god saves who is in one is their own body. So nothing that they get
/// is in two files, even if whoever gave it cannot be saved.
#[test]
fn nothing_is_in_two_files_that_a_monster_got() {
    let mut server = Server::new(program());
    let named = |name: &str| Character {
        words: name.into(),
        ..somebody(name)
    };
    let monster = |name| Character {
        body: ACT_ISNPC,
        ..named(name)
    };
    let borrowed = Character {
        shape_of: Some(1),
        ..monster("horse")
    };
    let mut scene = Scene {
        connections: vec![Some(0), None],
        ..scene(vec![named("ann"), named("zoe"), monster("guard"), borrowed])
    };
    scene.land.items[0].place = Place::Carried(0);
    for (to, name) in [(1, "zoe"), (2, "guard"), (3, "horse")] {
        server.lay_out(&scene);
        server.has_a_disk(false);
        let gift = server.say(&does(0, "give", &format!(" sword {name}")));
        assert!(!gift.is_empty(), "{name}");
        let is_kept = |event: &Event| matches!(event, Event::Log(_) | Event::Saved(..));
        let theirs: Vec<_> = gift.into_iter().filter(is_kept).collect();
        let mut ours = Ours::new(&scene);
        ours.mail.cannot_save = Some(InFile::Last);
        assert_eq!(ours.gives(0, to), theirs, "{name}");
        assert_eq!(theirs, [], "{name}");
        // They have it.
        assert_eq!(ours.stores(), server.stores(), "{name}");
    }
}

/// Any bytes, most of them those that make codes.
#[test]
fn colors_are_the_servers() {
    let mut server = Server::new(program());
    let texts = |g: &mut Source| {
        let length = g.int(0..=40);
        let byte = |g: &mut Source| {
            if g.bool_with(0.2) {
                g.int(1..=u8::MAX)
            } else {
                *g.pick(b"$$$$CcRrkNnX")
            }
        };
        (0..length).map(|_| byte(g)).collect::<Vec<u8>>()
    };
    reaches(&["cut off", "as it is", "shorter"], 3000, texts, |text| {
        let plain = colored(&text, false);
        cover(text.ends_with(b"$C"), "cut off");
        cover(plain == text, "as it is");
        cover(plain.len() < text.len(), "shorter");
        for sees in [false, true] {
            let theirs = server.colored(&text, sees);
            assert_eq!(Text::from(colored(&text, sees)), theirs);
        }
    });
}

// ---- Generated lands -----------------------------------------------------------------------

/// Nobody has a name in which that of another one is.
const NAMES: [&str; 8] = [
    "Alia",
    "Borin Oakenshield",
    "a small horse",
    "$CRZed$CN",
    "the lady of the lake",
    "O$$car",
    "Xerxes who has walked every road of the Empire twice and will tell you so",
    "\u{dc}rsula",
];

fn some_of(g: &mut Source, flags: &[i64], likely: f64) -> i64 {
    let of = |flag: &i64| if g.bool_with(likely) { *flag } else { 0 };
    flags.iter().map(of).sum()
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let level = |g: &mut Source| if g.bool_with(0.85) { 0 } else { g.int(1..=10) };
    let monster = g.bool_with(0.35);
    // Most stand where the first does.
    let room = match g.int(0..=19) {
        0..=12 => Some(0),
        13..=18 => Some(g.int(0..=rooms - 1)),
        _ => None,
    };
    Character {
        room,
        words: "nobody".into(),
        name: NAMES[n].into(),
        body: match monster {
            true => ACT_ISNPC | some_of(g, &[ACT_IMMORTAL], 0.1),
            false => 0,
        },
        flags: some_of(g, &[PLR_COLOR], 0.5) | some_of(g, &[PLR_MASK], 0.05),
        affected: some_of(g, &[AFF_BLIND, AFF_GREAT_SIGHT, AFF_PARALYSIS], 0.06)
            | some_of(g, &[AFF_TRUE_SIGHT, AFF_INFRAVISION], 0.1)
            | some_of(g, &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE, AFF_HIDE], 0.2),
        trust: if monster { 0 } else { level(g) },
        all_seeing: g.bool_with(0.03),
        invisible: level(g),
        sees: level(g),
        classes: *g.pick(&[0, CLASS_THIEF, CLASS_PSI, CLASS_THIEF | CLASS_PSI]),
        level: *g.pick(&[1, 40, 40, 71]),
        position: match g.bool_with(0.6) {
            true => STANDING,
            false => g.int(0..=10),
        },
        sex: g.int(0..=2),
        ..Character::default()
    }
    .possible()
}

fn some_scene(g: &mut Source) -> Scene {
    let rooms = g.int(1..=3);
    let characters = (0..g.int(2..=NAMES.len())).map(|n| some_character(g, n, rooms));
    let mut characters: Vec<_> = characters.collect();
    some_in_another_body(g, &mut characters, 0.2, None);
    let mut connections = vec![];
    for (n, who) in characters.iter().enumerate() {
        // A monster has somebody in it now and then.
        let likely = if who.body & ACT_ISNPC == 0 {
            0.85
        } else {
            0.15
        };
        if who.room.is_some() && g.bool_with(likely) {
            connections.push(Some(n));
        }
        if g.bool_with(0.05) {
            connections.push(None);
        }
    }
    for n in 1..connections.len() {
        connections.swap(n, g.int(0..=n));
    }
    // They would look at an item, and the server ends when it looks for light around somebody who is
    // nowhere.
    let may_watch = |who: &Character| who.body & ACT_ISNPC != 0 && who.room.is_some();
    let watching = (0..characters.len())
        .filter(|n| may_watch(&characters[*n]) && g.bool_with(0.6))
        .collect();
    let writing = (0..characters.len()).filter(|_| g.bool_with(0.1)).collect();
    let room = |g: &mut Source| Room {
        flags: some_of(g, &[DARK, INDOORS], 0.25),
        night: g.bool_with(0.2),
        ..Room::default()
    };
    let names = [
        ("sword long", "a long sword"),
        ("apple", "an apple"),
        ("$n", "the $Cgemerald$CN"),
    ];
    let items = names.map(|(words, name)| Thing {
        invisible: g.bool_with(0.3),
        ..thing(words, name)
    });
    Scene {
        land: Land {
            rooms: (0..rooms).map(|_| room(g)).collect(),
            characters,
            items: items.into(),
            ..Land::default()
        },
        connections,
        writing,
        watching,
        ..Scene::default()
    }
}

/// Something that a player types: codes, colors, any bytes, and now and then very much of it.
fn some_words(g: &mut Source) -> Text {
    let pieces: [&[u8]; 12] = [
        b"hello",
        b" ",
        b"$",
        b"$$",
        b"$n",
        b"$N",
        b"$CR",
        b"$cb",
        b"$T",
        b"\xe9t\xe9",
        b"%s%n",
        b"C",
    ];
    let most = if g.bool_with(0.08) { 300 } else { 5 };
    let count = g.int(0..=most);
    let words: Vec<_> = (0..count).map(|_| *g.pick(&pieces)).collect();
    words.concat().into()
}

fn some_text(g: &mut Source) -> Vec<Part> {
    const PIECES: [&str; 28] = [
        "$n", "$n", "$n", "$N", "$N", "$N", "$m", "$M", "$s", "$S", "$e", "$E", "$o", "$O", "$p",
        "$P", "$a", "$A", "$T", "$F", "$$", "$Cr", "$cg", "$CN", "$Co", " says ", " ", "x",
    ];
    let part = |g: &mut Source| match g.bool_with(0.25) {
        true => Part::Typed(some_words(g)),
        false => Part::Coded(g.pick(&PIECES).to_string()),
    };
    (0..g.int(0..=8)).map(|_| part(g)).collect()
}

fn some_say(g: &mut Source, land: &Land) -> Say {
    let somebody = |g: &mut Source| g.int(0..=land.characters.len() - 1);
    let somewhere = |g: &mut Source| g.int(0..=land.rooms.len() - 1);
    if g.bool_with(0.25) {
        let how = match g.int(0..=10) {
            0 => How::One(somebody(g)),
            1 => How::OneColored(somebody(g)),
            2 => How::Room(somewhere(g)),
            3 => How::RoomColored(somewhere(g)),
            4 => How::RoomBut(somewhere(g), somebody(g)),
            5 => How::RoomButColored(somewhere(g), somebody(g)),
            6 => How::All,
            7 => How::EvenWriters,
            8 => How::Outdoors,
            9 => How::Indoors,
            _ => How::AllBut(somebody(g)),
        };
        return Say::Send(how, some_words(g));
    }
    let mut to = *g.pick(&[
        To::Room,
        To::Room,
        To::Room,
        To::Other,
        To::Other,
        To::Actor,
        To::Elsewhere,
        To::Gods,
    ]);
    let mut actor = somebody(g);
    let nowhere = |who: &usize| land.characters[*who].room.is_none();
    if let Some(one) = (0..land.characters.len()).find(nowhere)
        && g.bool_with(0.1)
    {
        (to, actor) = (To::Room, one);
    }
    // The server reads codes in the name of somebody who does something nowhere, for its gods.
    if to == To::Room && nowhere(&actor) && NAMES[actor].contains('$') {
        to = To::Gods;
    }
    // Nor does somebody who is nowhere look at an item.
    let items = if nowhere(&actor) { 0 } else { land.items.len() };
    let item = |g: &mut Source| (items > 0).then(|| g.int(0..=items - 1));
    Say::Act(Act {
        to,
        hidden: g.bool_with(0.3),
        felt: g.bool_with(0.4),
        unnoticed: g.bool_with(0.1),
        actor,
        item: if g.bool_with(0.6) { item(g) } else { None },
        other: match g.int(0..=9) {
            0..=5 => Other::Character(somebody(g)),
            6 => item(g).map_or(Other::Nothing, Other::Item),
            7 => Other::Text(some_words(g)),
            _ => Other::Nothing,
        },
        text: some_text(g),
    })
}

/// Everybody reads the same in both, and nobody reads what they should not.
#[test]
fn everybody_reads_what_the_server_tells_them() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let scene = some_scene(g);
        let says: Vec<_> = (0..12).map(|_| some_say(g, &scene.land)).collect();
        (scene, says)
    };
    let outcomes = [
        "nobody reads it",
        "many read it",
        "somebody sleeps",
        "somebody feels it asleep",
        "somebody writes",
        "a program sees it",
        "somebody unseen",
        "it is hidden from somebody",
        "in the dark",
        "for the gods",
        "from nowhere",
        "very long",
    ];
    reaches(&outcomes, 1500, scenes, |(scene, says)| {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        for say in &says {
            let events = told(&mut server, &mut ours, say);
            covers(&scene, &mut ours, say, &events);
            if let Say::Act(act) = say {
                nobody_reads_too_much(&scene, &ours, act, &events);
            }
        }
    });
}

fn covers(scene: &Scene, ours: &mut Ours, say: &Say, events: &[Event]) {
    let land = &scene.land;
    cover(events.is_empty(), "nobody reads it");
    cover(events.len() > 3, "many read it");
    let sees = |event: &Event| matches!(event, Event::Saw(..));
    cover(events.iter().any(sees), "a program sees it");
    let long = |event: &Event| matches!(event, Event::Read(_, text) if text.as_bytes().len() > 400);
    cover(events.iter().any(long), "very long");
    let Say::Act(act) = say else {
        return;
    };
    cover(act.to == To::Gods, "for the gods");
    let room = land.characters[act.actor].room;
    cover(act.to == To::Room && room.is_none(), "from nowhere");
    if act.to != To::Room || room.is_none() {
        return;
    }
    let there = |who: &&Character| who.room == room;
    let place = room.unwrap();
    let room = &land.rooms[place];
    cover(room.flags & DARK != 0 || room.night, "in the dark");
    let people = || land.characters.iter().filter(there);
    let writes = |who: &usize| land.characters[*who].room == Some(place);
    cover(
        people().any(|who| who.position <= SLEEPING),
        "somebody sleeps",
    );
    cover(scene.writing.iter().any(writes), "somebody writes");
    let unseen = |event: &Event| match event {
        Event::Read(who, _) => !sight::can_see(
            ours,
            ours.land.characters[*who],
            ours.land.characters[act.actor],
        ),
        _ => false,
    };
    cover(events.iter().any(unseen), "somebody unseen");
    if act.hidden {
        let act = Act {
            hidden: false,
            ..act.clone()
        };
        let all = ours.say(&Say::Act(act));
        cover(all.len() > events.len(), "it is hidden from somebody");
    }
}

/// These hold in the server, too, as it tells the same.
fn nobody_reads_too_much(scene: &Scene, ours: &Ours, act: &Act, events: &[Event]) {
    let land = &scene.land;
    let victim = match act.other {
        Other::Character(who) => Some(who),
        _ => None,
    };
    for event in events {
        let (who, text) = match event {
            Event::Read(who, text) => (*who, text),
            Event::Saw(who, seen) => (*who, &seen.text),
            Event::Log(_)
            | Event::Said(..)
            | Event::Wakes(_)
            | Event::Waits(..)
            | Event::Saved(..)
            | Event::Timers(_)
            | Event::Gone(_)
            | Event::LetsOut { .. }
            | Event::Takes => continue,
        };
        let reader = &land.characters[who];
        let together = reader.room == land.characters[act.actor].room;
        // It reaches whom it is for.
        match act.to {
            To::Actor => assert_eq!(who, act.actor),
            To::Other => assert_eq!(Some(who), victim),
            To::Room if land.characters[act.actor].room.is_none() => assert!(reader.trust > 0),
            To::Room => assert!(together && who != act.actor && Some(who) != victim),
            To::Elsewhere => assert!(!together && who != act.actor && Some(who) != victim),
            To::Gods => assert!(reader.trust > 0),
        }
        assert!(
            !scene.writing.contains(&who) || matches!(event, Event::Saw(..)),
            "{who} writes"
        );
        let awake = reader.position > SLEEPING && reader.affected & AFF_PARALYSIS == 0;
        let feels = act.felt && matches!(act.to, To::Actor | To::Other);
        cover(!awake, "somebody feels it asleep");
        assert!(
            awake || feels && matches!(event, Event::Read(..)),
            "{who} sleeps"
        );
        // They read no name of somebody whom they do not see.
        for (other, is) in land.characters.iter().enumerate() {
            let sees = sight::can_see(ours, ours.land.characters[who], ours.land.characters[other]);
            let name = colored(is.name.as_bytes(), reader.flags & PLR_COLOR != 0);
            let name = name.strip_suffix(b"\x1b[0m").unwrap_or(&name);
            let has = text
                .as_bytes()
                .windows(name.len())
                .any(|part| part.eq_ignore_ascii_case(name));
            assert!(sees || !has, "{who} reads of {other}: {text:?}");
        }
        assert!(
            !act.hidden
                || sight::can_see(
                    ours,
                    ours.land.characters[who],
                    ours.land.characters[act.actor]
                )
        );
    }
}

mod magic;

// ---- The model -----------------------------------------------------------------------------

fn without_a_mantle() {
    use conformance::shops::{Goods, Ware};

    const COMB: i32 = 18504;
    const MIRROR: i32 = 18507;
    const BOOK: i32 = 18522;
    let person = |name: &str, body| Character {
        room: Some(0),
        name: name.into(),
        words: name.into(),
        level: 1,
        position: 8,
        body,
        ..Character::default()
    };
    let mut land = Land {
        rooms: vec![Room::default()],
        characters: vec![person("Ann", 0), person("Avatar", ACT_ISNPC)],
        ..Land::default()
    };
    land.ask_monsters();
    let scene = Scene {
        land,
        connections: vec![Some(0)],
        ..Scene::default()
    };
    let kinds = [(COMB, "comb"), (MIRROR, "mirror"), (BOOK, "book")];
    let write = |(number, word)| {
        format!("#{number}\n{word}~\na {word}~\nA {word}.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n")
    };
    let goods = Goods {
        items: kinds.into_iter().map(write).collect(),
        shops: String::new(),
    };
    let mut cpp = Server::new(program());
    cpp.lay_out(&scene);
    cpp.stocks(&goods, &conformance::scratch_for_process("mallune"));
    for number in [BOOK, MIRROR, COMB] {
        let one = Ware {
            number,
            cost: 1,
            weight: 1,
            kind: 12,
            level: 0,
            flags: 0,
            values: [0; 4],
        };
        cpp.carries(0, &one);
    }
    let before = cpp.wares();
    let carried: Vec<_> = before[0].1.iter().map(|one| one.number).collect();
    assert_eq!(carried, [COMB, MIRROR, BOOK]);
    let (words, took) = cpp.offers(1, 0, 72, b"comb avatar");
    assert!(took);
    assert_eq!(cpp.wares(), before);
    assert_eq!(
        words,
        [Event::Log(
            "Object (V) 18510 does not exist in database.".into()
        )]
    );
}

/// Both do what spec/telling.spock says, in runs that spock makes up.
#[test]
fn both_tell_as_the_model_does() {
    without_a_mantle();
    spock_test("spec/telling.spock")
        .driver("telling-driver", env!("CARGO_BIN_EXE_telling-driver"))
        .env("TELLING", program())
        .gives(&[
            agrees("telling_cpp"),
            agrees("telling_rust"),
            differs("telling_overheard", "Telling::privately", &["got", "names"]),
        ]);
}

/// Spock names the chairs. Each server answers through the actual commands.
#[test]
fn visits_end_at_the_blackjack_table() {
    let walks = spock_test("spec/blackjack.spock")
        .driver("blackjack-driver", env!("CARGO_BIN_EXE_blackjack-driver"))
        .env("TELLING", program())
        .gives(&[
            agrees("blackjack_cpp"),
            agrees("blackjack_rust"),
            differs("blackjack_stays_open", "Table::settles", &["playing"]),
        ]);
    for args in ["--cpp", "--rust"] {
        walks.assert_often(
            args,
            10,
            &["enters", "leaves", "sits", "rises", "wagers", "settles"],
        );
    }
}
