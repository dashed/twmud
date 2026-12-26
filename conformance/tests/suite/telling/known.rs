//! What somebody can cast and sing, and what they pay for: `game::oneself` must list what
//! `do_myspells`, `do_mysongs` and `do_ongoing_mana` of the server list.

use std::fmt;

use conformance::movement::flag::ACT_POLYSELF;
use conformance::telling::PLR_CONTINUOUS;
use game::class::Class;
use game::skills::Skill;

use super::looking::{does, in_one};
use super::*;
use crate::shapes::takes_shape;

/// The part of the text that shows it, or none if another place says it.
const SEEN: [(&str, &str); 29] = [
    ("a monster", "hound-dog"),
    ("in another form", ""),
    ("a god", ""),
    ("a warrior", "Think you had better stick to fighting..."),
    ("a thief", "Think you should stick to robbing"),
    ("a monk", "Think you should stick to kicking ass..."),
    ("a bard who casts", "singing and dancing"),
    ("a mage who sings", "barely chant"),
    ("a cleric who sings", "hymns"),
    ("a paladin who sings", "prayed REALLY hard"),
    ("a psionicist who sings", "can't think of any songs"),
    ("a shifter who sings", "imitating Elvis"),
    ("a druid who sings", "hugging trees"),
    ("a ranger who sings", "whistle in tune"),
    ("knows nothing", ""),
    ("knows one that is too high", ""),
    ("knows more than all", "] ["),
    ("knows too many spells", "just know too many spells"),
    ("knows too many songs", "just know too many songs"),
    ("costs mana", "  Mana: "),
    ("pays for nothing", "Total:                 0"),
    ("pays for themselves", ""),
    ("pays for others", ""),
    ("pays for two parts of one", ""),
    ("pays for one twice, with another between", ""),
    ("somebody else pays", ""),
    ("pays for a long name", ""),
    ("pays without a spell number", ""),
    ("pays for what is no spell", "Illegal Spell #"),
];

/// None has this number.
const NO_SPELL: i16 = 9_999;

/// Keep a failed comparison short even for someone who knows every skill.
#[derive(Clone)]
struct Lists(Scene);

impl fmt::Debug for Lists {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.0.connections[0].unwrap();
        let who = &self.0.land.characters[n];
        f.debug_struct("Lists")
            .field("reader", &n)
            .field("level", &who.level)
            .field("classes", &who.classes)
            .field("trust", &who.trust)
            .field("skills", &who.knows.len())
            .finish()
    }
}

fn some_case(g: &mut Source) -> Lists {
    let is_player = g.bool_with(0.9);
    let is_shape = is_player && g.bool_with(0.2);
    // Who has several casts best as one of them.
    let classes = match g.int(0..20) {
        0 => 0,
        1..=3 => 1 << g.int(0..11) | 1 << g.int(0..11),
        _ => 1 << g.int(0..11),
    };
    let share = *g.pick(&[0.0, 0.05, 0.3, 1.0]);
    let well = |g: &mut Source| *g.pick(&[0, 1, 10, 11, 55, 95, 100, 101, 131, 230, 231, 255]);
    // Every player has a list of what they know, also if it says of each that they do not.
    let mut knows = vec![(Skill::Fly, 0)];
    for skill in Skill::ALL {
        if g.bool_with(share) {
            knows.push((*skill, well(g)));
        }
    }
    let mut who = Character {
        body: if is_player { 0 } else { ACT_ISNPC },
        trust: if is_player { *g.pick(&[0, 0, 0, 1]) } else { 0 },
        classes: if is_player { classes } else { 0 },
        flags: some_of(g, &[PLR_COLOR, PLR_CONTINUOUS], 0.5),
        level: *g.pick(&[1, 20, 50, 99, 125]),
        knows: if is_player { knows } else { Vec::new() },
        ..somebody("Alia")
    };
    // A beginner may remember a spell that is now beyond them.
    if is_player && g.bool_with(0.08) {
        who.classes = 1 << Class::Mage as u8;
        who.level = 1;
        who.trust = 0;
        who.knows = vec![(Skill::Fly, 100)];
    }
    let mut characters = vec![who];
    for name in ["$CGBorin", "Cora who has a name that is longer than most"] {
        characters.push(Character {
            body: some_of(g, &[ACT_ISNPC], 0.5),
            ..somebody(name)
        });
    }
    if g.bool_with(0.2) {
        characters[2].body = ACT_ISNPC;
        characters[2].name = vec![b'C'; 250].into();
    }
    if is_shape {
        characters[1].body = ACT_ISNPC;
        takes_shape(&mut characters, 0, 1, None);
    }
    let all: Vec<usize> = (usize::from(is_shape)..characters.len()).collect();
    for whom in &all {
        for _ in 0..g.int(0..5) {
            let of = *g.pick(&[Skill::Fly, Skill::Fly, Skill::Bless]);
            let of = if g.bool_with(0.1) {
                *g.pick(&[0, NO_SPELL])
            } else {
                of.number() as i16
            };
            let paid = (of, *g.pick(&all), *g.pick(&[0, 1, 1, 7, 1_000]));
            characters[*whom].paid.push(paid);
        }
    }
    let mut scene = scene(characters);
    scene.connections = vec![Some(all[0])];
    Lists(scene)
}

fn read(server: &mut Server, ours: &mut Ours<'_>, who: usize, command: &str) -> String {
    let say = does(who, command, "");
    let events = in_one(server.say(&say));
    let ours = in_one(ours.say(&say));
    assert!(ours == events, "{command} replies differ");
    let [Event::Read(reader, text)] = events.as_slice() else {
        panic!("{command} should give one reply");
    };
    assert_eq!(*reader, who, "{command} reached the wrong reader");
    String::from_utf8_lossy(text.as_bytes()).into_owned()
}

/// The same skills, with one more byte of stars in the second list. Only the first fits in full.
fn last_line(server: &mut Server) {
    for (first, rows) in [([116, 131], 227), ([231, 100], 226)] {
        let levels = first.into_iter().chain(std::iter::repeat(100));
        let scene = scene(vec![Character {
            trust: 1,
            flags: PLR_CONTINUOUS,
            knows: Skill::ALL.iter().copied().take(227).zip(levels).collect(),
            ..somebody("Alia")
        }]);
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        for command in ["spells", "songs"] {
            let text = read(server, &mut ours, 0, command);
            let warning = format!("You just know too many {command}...\n\r");
            assert!(text.ends_with("\n\r\n\r"), "{command} ends early");
            assert_eq!(text.matches("  Mana: ").count(), rows, "{command} rows");
            assert_eq!(text.starts_with(&warning), rows < 227, "{command} warning");
        }
    }
}

#[test]
fn everybody_reads_the_same_lists() {
    let mut server = Server::new(program());
    last_line(&mut server);
    reaches(
        &SEEN.map(|(outcome, _)| outcome),
        1_500,
        some_case,
        |Lists(scene)| {
            server.lay_out(&scene);
            let mut ours = Ours::new(&scene);
            let asks = scene.connections[0].unwrap();
            let who = &scene.land.characters[asks];
            for command in ["spells", "songs", "leeches"] {
                let read = read(&mut server, &mut ours, asks, command);
                for (outcome, text) in SEEN.into_iter().filter(|(_, text)| !text.is_empty()) {
                    cover(read.contains(text), outcome);
                }
                let is_list = command != "leeches";
                cover(is_list && who.body & ACT_POLYSELF != 0, "in another form");
                cover(is_list && who.trust > 0, "a god");
                let is_known = who.knows.iter().any(|(_, well)| *well > 0);
                let is_too_high = is_known && read == "\n\r";
                cover(is_list && is_too_high, "knows one that is too high");
                cover(is_list && !is_known && read == "\n\r", "knows nothing");
            }
            for (whom, is) in scene.land.characters.iter().enumerate() {
                let mine = |(_, by, cost): &(i16, usize, i32)| *by == asks && *cost > 0;
                let listed = |one: &(i16, usize, i32)| mine(one) && one.0 != 0;
                let pays = is.paid.iter().any(listed);
                cover(
                    pays && is.name.as_bytes().len() >= 250,
                    "pays for a long name",
                );
                cover(
                    is.paid.iter().any(|one| mine(one) && one.0 == 0),
                    "pays without a spell number",
                );
                cover(pays && whom == asks, "pays for themselves");
                cover(pays && whom != asks, "pays for others");
                cover(
                    is.paid
                        .iter()
                        .any(|(_, by, cost)| *by != asks && *cost != 0),
                    "somebody else pays",
                );
                let same = |one: &(i16, usize, i32), two: &(i16, usize, i32)| {
                    listed(one) && listed(two) && one.0 == two.0
                };
                let twice = is.paid.windows(2).any(|two| same(&two[0], &two[1]));
                cover(twice, "pays for two parts of one");
                let apart = |three: &[(i16, usize, i32)]| {
                    same(&three[0], &three[2])
                        && (three[0].0, three[0].1) != (three[1].0, three[1].1)
                };
                cover(
                    is.paid.windows(3).any(apart),
                    "pays for one twice, with another between",
                );
            }
        },
    );
}
