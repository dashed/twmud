//! Whom and what a name means: `game::find` must find whom and what the server's own functions find
//! (`drive/find.c`), whatever is typed, whoever looks and however dark it is.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::find::{Answer, Bits, Search, Server, asked, found, number_of};
use conformance::land::{Character, Land, Ours, Room, Thing};
use conformance::movement::flag::{
    ACT_IMMORTAL, ACT_ISNPC, AFF_BLIND, AFF_DETECT_INVISIBLE, AFF_GREAT_SIGHT, AFF_HIDE,
    AFF_INFRAVISION, AFF_INVISIBLE, AFF_TRUE_SIGHT, CLASS_PSI, CLASS_THIEF, DARK, PLR_MASK,
};
use conformance::places::Place;
use ephyra::Source;
use game::find::{Wanted, first_letters, is_named};
use game::sight;
use game::world::text::Text;

use crate::shapes::some_in_another_body;
use crate::{cover, reaches};

const STANDING: i64 = 8;

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("find", Build::Normal))
}

/// So few that many have the same.
const WORDS: [&str; 6] = ["sword", "orc", "long", "old", "x", "SWORD"];

/// The words that mean somebody or something.
fn some_names(g: &mut Source) -> Text {
    let mut names = String::new();
    for n in 0..g.int(1..=3) {
        if n > 0 {
            names.push_str(g.pick(&[" ", " ", " ", "-", ", "]));
        }
        names.push_str(g.pick(&WORDS));
    }
    names.into_bytes().into()
}

/// What somebody types for one of them.
fn some_word(g: &mut Source) -> Vec<u8> {
    let number = match g.int(0..=19) {
        0..=10 => "",
        11..=14 => "2.",
        15..=16 => "3.",
        17 => "1.",
        _ => *g.pick(&["0.", "x.", ".", "4294967297.", "4294967295.", "02.", "-1."]),
    };
    let name = match g.int(0..=9) {
        0..=6 => g.pick(&WORDS).to_string(),
        7 => String::from_utf8(some_names(g).as_bytes().to_vec()).unwrap(),
        8 => format!("{}.", g.pick(&WORDS)),
        _ => (*g.pick(&["me", "self", "ME", "", ".", "-", "all", "orc.sword"])).to_string(),
    };
    format!("{number}{name}").into_bytes()
}

// ---- Words by themselves -------------------------------------------------------------------

/// Any bytes, most of them those that separate words or numbers.
fn some_bytes(g: &mut Source) -> Vec<u8> {
    let byte = |g: &mut Source| match g.int(0..=9) {
        0..=3 => *g.pick(b"aAb"),
        4..=6 => *g.pick(b"- ,.*"),
        7 => *g.pick(b"\t\n\r+"),
        8 => *g.pick(b"0129"),
        _ => g.int(1..=u8::MAX),
    };
    (0..g.int(0..=8)).map(|_| byte(g)).collect()
}

#[test]
fn a_name_means_whom_the_server_says() {
    let mut server = Server::new(program());
    let names = |g: &mut Source| match g.bool_with(0.5) {
        true => (some_word(g), some_names(g).as_bytes().to_vec()),
        false => (some_bytes(g), some_bytes(g)),
    };
    reaches(&["meant", "not meant"], 4000, names, |(name, names)| {
        let ours = is_named(&name, &names);
        cover(ours, "meant");
        cover(!ours, "not meant");
        assert_eq!(ours, server.is_named(&name, &names));
        assert_eq!(
            Text::from(first_letters(&names)),
            server.first_letters(&names)
        );
    });
    // As many words as fit on a line, of which the last decides.
    let many = |last: &str| {
        let mut words = vec!["a"; 126];
        words.push(last);
        words.join("-").into_bytes()
    };
    for (name, names) in [("a", "a"), ("a", "b"), ("b", "b")] {
        let (name, names) = (many(name), many(names));
        assert_eq!(is_named(&name, &names), name == names);
        assert_eq!(server.is_named(&name, &names), name == names);
    }
}

#[test]
fn numbers_and_amounts_are_read_as_the_server_does() {
    let mut server = Server::new(program());
    let words = |g: &mut Source| {
        let amounts = [
            "all",
            "ALL",
            "all.",
            "all.x",
            "All.x",
            "3*x",
            "0*x",
            "12*x",
            "+3*x",
            "-3*x",
            "*x",
            "3*",
            "3*2.x",
            "3*x y",
            "3* x",
            "3*2.x y ",
            "3 *x",
            "3* ",
            "all.x y",
            "all.2.x",
            "all.3*x",
            "4294967298*x",
            "99999999999999999999*x",
        ];
        match g.int(0..=3) {
            0 => g.pick(&amounts).as_bytes().to_vec(),
            1 => some_word(g),
            _ => some_bytes(g),
        }
    };
    let outcomes = ["one", "every", "some", "some with words", "all", "a number"];
    reaches(&outcomes, 4000, words, |word| {
        let ours = asked(&word);
        for what in ["one", "every", "all"] {
            cover(ours.0 == what, what);
        }
        cover(ours.0.parse::<u8>().is_ok(), "some");
        // All who ask have passed over the spaces before it.
        let is_space = |byte: &u8| matches!(byte, b' ' | b'\t'..=b'\r');
        if !word.first().is_some_and(is_space) {
            assert_eq!(ours, server.asked(&word));
            let has_words = ours.1.as_bytes().iter().any(is_space);
            cover(ours.0.parse::<u8>().is_ok() && has_words, "some with words");
        }
        let (number, name) = server.number(&word);
        let wanted = Wanted::read(&word);
        cover(number > 1, "a number");
        assert_eq!(Text::from(wanted.name()), name);
        // How many there have to be is not to be seen but in a list of as many.
        assert_eq!(wanted.nth(), u32::try_from(number).unwrap_or(0));
    });
}

// ---- Generated lands -----------------------------------------------------------------------

fn some_of(g: &mut Source, flags: &[i64], likely: f64) -> i64 {
    let of = |flag: &i64| if g.bool_with(likely) { *flag } else { 0 };
    flags.iter().map(of).sum()
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let level = |g: &mut Source| if g.bool_with(0.85) { 0 } else { g.int(1..=10) };
    let monster = g.bool_with(0.6);
    // The first one looks, and has to be somewhere.
    let room = match g.int(0..=9) {
        _ if n == 0 => Some(0),
        0..=4 => Some(0),
        5..=8 => Some(g.int(0..=rooms - 1)),
        _ => None,
    };
    Character {
        room,
        words: some_names(g),
        name: "somebody".into(),
        body: match monster {
            true => ACT_ISNPC | some_of(g, &[ACT_IMMORTAL], 0.1),
            false => 0,
        },
        flags: some_of(g, &[PLR_MASK], 0.05),
        affected: some_of(g, &[AFF_BLIND, AFF_GREAT_SIGHT], 0.05)
            | some_of(g, &[AFF_TRUE_SIGHT, AFF_INFRAVISION], 0.08)
            | some_of(g, &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE, AFF_HIDE], 0.2),
        trust: if monster { 0 } else { level(g) },
        all_seeing: g.bool_with(0.03),
        invisible: level(g),
        sees: level(g),
        classes: *g.pick(&[0, CLASS_THIEF, CLASS_PSI, CLASS_THIEF | CLASS_PSI]),
        level: *g.pick(&[1, 40, 40, 71]),
        position: STANDING,
        sex: 0,
        ..Character::default()
    }
    .possible()
}

fn some_place(g: &mut Source, n: usize, characters: usize, rooms: usize) -> Place {
    // Most are around the one who looks.
    let who = |g: &mut Source| match g.bool_with(0.7) {
        true => 0,
        false => g.int(0..=characters - 1),
    };
    match g.int(0..=11) {
        0..=3 => Place::Room(if g.bool_with(0.8) {
            0
        } else {
            g.int(0..=rooms - 1)
        }),
        4..=7 => Place::Carried(who(g)),
        // Each has a place of its own on the body.
        8..=9 => Place::Worn(who(g), n),
        10 if n > 0 => Place::Inside(g.int(0..=n - 1)),
        _ => Place::Room(rooms - 1),
    }
}

fn some_land(g: &mut Source) -> Land {
    let rooms = g.int(2..=3);
    let characters = (0..g.int(2..=8)).map(|n| some_character(g, n, rooms));
    let mut characters: Vec<_> = characters.collect();
    some_in_another_body(g, &mut characters, 0.5, None);
    let items = (0..g.int(3..=12)).map(|n| Thing {
        place: some_place(g, n, characters.len(), rooms),
        invisible: g.bool_with(0.25),
        words: some_names(g),
        name: "something".into(),
        ..Thing::default()
    });
    Land {
        items: items.collect(),
        rooms: (0..rooms)
            .map(|_| Room {
                flags: some_of(g, &[DARK], 0.15),
                night: g.bool_with(0.15),
                ..Room::default()
            })
            .collect(),
        characters,
        ..Land::default()
    }
}

/// A place in which there is a list to look through.
fn some_list(g: &mut Source, land: &Land) -> Place {
    match g.int(0..=2) {
        0 => Place::Room(g.int(0..=land.rooms.len() - 1)),
        1 => Place::Carried(g.int(0..=land.characters.len() - 1)),
        _ => Place::Inside(g.int(0..=land.items.len() - 1)),
    }
}

fn some_search(g: &mut Source, land: &Land) -> Search {
    let by = 0;
    match g.int(0..=21) {
        0..=2 => Search::Here(by),
        3 => Search::World(by),
        4..=5 => Search::HereOrInTheWorld(by),
        6 => Search::In(by, Place::Carried(by)),
        7 => Search::In(by, some_list(g, land)),
        8 => Search::AtHand(by),
        9 => Search::Worn(by),
        10 => Search::AnyItem(by),
        11 => Search::Anywhere(by),
        12..=15 => Search::Either(by, *g.pick(&Bits::ALL)),
        16..=17 => Search::PersonIn(g.int(0..=land.rooms.len() - 1)),
        18 => Search::Person,
        19 => Search::Player,
        20 => Search::ItemIn(some_list(g, land)),
        _ => Search::Item,
    }
}

/// `generic_find` gets whatever comes after a command.
fn some_text(g: &mut Source) -> Vec<u8> {
    let mut text = some_word(g);
    if g.bool_with(0.4) {
        let more = [" the ", " ", " in ", "  "];
        let first: &[u8] = g.pick(&["the ", " ", "At ", "on"]).as_bytes();
        text = match g.int(0..=2) {
            0 => [first, &text].concat(),
            1 => [&text[..], g.pick(&more).as_bytes(), &some_word(g)].concat(),
            _ => [&text[..], b" "].concat(),
        };
    }
    text
}

/// The whole name of one of those here, which some of the searches want.
fn some_whole_name(g: &mut Source, search: Search, land: &Land) -> Vec<u8> {
    let name = match search {
        Search::Either(..) => &g.pick(&land.items).words,
        _ => &g.pick(&land.characters).words,
    };
    name.as_bytes().to_vec()
}

fn some_searches(g: &mut Source) -> (Land, Vec<(Search, Vec<u8>)>) {
    let land = some_land(g);
    let search = |g: &mut Source| {
        let search = some_search(g, &land);
        let word = match search {
            _ if g.bool_with(0.4) => some_whole_name(g, search, &land),
            Search::Either(..) => some_text(g),
            _ => some_word(g),
        };
        (search, word)
    };
    let searches = (0..20).map(|_| search(g)).collect();
    (land, searches)
}

const OUTCOMES: [&str; 12] = [
    "somebody",
    "something",
    "nobody",
    "not the first one",
    "worn",
    "carried",
    "on the floor",
    "somebody unseen passed over",
    "somebody elsewhere",
    "by another name than that of the body",
    "a player",
    "past a small word",
];

#[test]
fn a_name_finds_whom_and_what_the_server_finds() {
    let mut server = Server::new(program());
    reaches(&OUTCOMES, 1500, some_searches, |(land, searches)| {
        server.lay_out(&land);
        let ours = Ours::new(&land);
        let mut seen = BTreeSet::new();
        for (search, word) in &searches {
            let (theirs, our) = (server.find(*search, word), found(&ours, *search, word));
            assert_eq!(our, theirs, "{search:?} {}", word.escape_ascii());
            seen.extend(outcomes(&ours, *search, word, our));
            let mut words = word.split(|byte| *byte == b' ');
            let small = words.any(|word| word.eq_ignore_ascii_case(b"the") || word == b"in");
            if matches!(search, Search::Either(..)) && small && our != Answer::Nothing {
                seen.insert("past a small word");
            }
        }
        for who in 0..land.characters.len() {
            assert_eq!(number_of(&ours, who), server.number_of(who), "{who}");
        }
        for outcome in OUTCOMES {
            cover(seen.contains(outcome), outcome);
        }
    });
}

/// Which of the cases that matter this was.
fn outcomes(ours: &Ours, search: Search, word: &[u8], answer: Answer) -> Vec<&'static str> {
    let who = match answer {
        Answer::Nothing => return vec!["nobody"],
        Answer::Item(_) => return vec!["something"],
        Answer::Worn(_) => return vec!["worn"],
        Answer::Carried(_) => return vec!["carried"],
        Answer::OnTheFloor(_) => return vec!["on the floor"],
        Answer::Person(who) => who,
    };
    let mut outcomes = vec!["somebody"];
    let wanted = Wanted::read(word);
    if wanted.nth() > 1 {
        outcomes.push("not the first one");
    }
    let characters = &ours.land.characters;
    let here = characters[0].room;
    match search {
        // Those who came later are before them.
        Search::Here(by) => {
            let unseen = |other: usize| {
                characters[other].room == here
                    && is_named(wanted.name(), characters[other].words.as_bytes())
                    && !sight::can_see(ours, ours.characters[by], ours.characters[other])
            };
            if (who + 1..characters.len()).any(unseen) {
                outcomes.push("somebody unseen passed over");
            }
        }
        Search::HereOrInTheWorld(_) if characters[who].room != here => {
            outcomes.push("somebody elsewhere");
        }
        Search::Player => outcomes.push("a player"),
        _ => {}
    }
    let behind = ours.world.who_is(ours.characters[who]);
    let names = ours.world.name_of(behind).expect("they are there");
    let by_another = !is_named(wanted.name(), characters[who].words.as_bytes());
    if matches!(search, Search::PersonIn(_) | Search::Player) && by_another {
        assert!(is_named(wanted.name(), names));
        outcomes.push("by another name than that of the body");
    }
    outcomes
}

/// The C++ server looked for the word that was left from the time before.
#[test]
fn no_word_finds_nothing() {
    let thing = |words: &str| Thing {
        place: Place::Carried(0),
        invisible: false,
        words: words.into(),
        name: "something".into(),
        ..Thing::default()
    };
    let land = Land {
        rooms: vec![Room::default()],
        characters: vec![Character {
            room: Some(0),
            words: "alia".into(),
            level: 40,
            position: STANDING,
            ..Character::default()
        }],
        items: vec![thing("lamp"), thing("sword"), thing("at")],
        ..Land::default()
    };
    let mut server = Server::new(program());
    server.lay_out(&land);
    let ours = Ours::new(&land);
    let search = Search::Either(0, Bits::AtHand);
    let answers = [
        ("sword", Answer::Carried(1)),
        ("", Answer::Nothing),
        // Wherever they stand, and whoever is called so.
        ("at", Answer::Nothing),
        ("at the sword in", Answer::Carried(1)),
        ("1.at", Answer::Carried(2)),
        ("sword lamp", Answer::Carried(0)),
    ];
    for (word, answer) in answers {
        assert_eq!(server.find(search, word.as_bytes()), answer, "{word:?}");
        assert_eq!(found(&ours, search, word.as_bytes()), answer, "{word:?}");
    }
}
