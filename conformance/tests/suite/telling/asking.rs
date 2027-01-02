//! What everybody may ask of the world and its rules: `game::asking` must answer what the server's
//! own act.info.c and act.other.c answer.

use conformance::movement::flag::{ACT_POLYSELF, ACT_SHIFTER};
use conformance::telling::{PLR_CONTINUOUS, seeded};
use game::calendar::hour::Calendar;
use game::calendar::weather::Sky;
use game::calendar::{EPOCH, UnixTime};
use game::class::Class;
use game::telling::{Attention, Connections};

use super::looking::{does as asks, in_one, shown};
use super::*;
use crate::shapes::takes_shape;

/// Including the titles a god reads in the scores of monsters above the mortal limit.
#[test]
fn every_title_is_the_servers() {
    let theirs = Server::new(program()).titles();
    let levels = |class: Class| (1..=u8::MAX).map(move |level| (class, level));
    let all = Class::ALL.into_iter().flat_map(levels);
    let ours: Vec<Text> = all
        .flat_map(|(class, level)| [false, true].map(|woman| class.title(level, woman).into()))
        .collect();
    assert_eq!(ours.len(), 11 * 255 * 2);
    assert!(ours == theirs);
}

/// Whoever reads all at once, a man and a woman of each level, somebody of a sex without a name, and
/// each class in its list.
#[test]
fn every_line_of_the_lists_is_the_servers() {
    let mut server = Server::new(program());
    let person = |sex, level, trust| Character {
        flags: PLR_CONTINUOUS,
        sex,
        level,
        trust,
        ..somebody("Alia")
    };
    let people = [
        person(0, 1, 0),
        person(1, 1, 0),
        person(2, 1, 0),
        person(1, 1, 1),
        // A save can hold any.
        person(3, 1, 0),
        person(-1, 1, 0),
    ];
    let scene_of_them = scene(people.into());
    server.lay_out(&scene_of_them);
    let mut ours = Ours::new(&scene_of_them);
    for who in 0..6 {
        for class in ["c", "W", "mage", "t", "k", "d", "s", "r", "h", "o", "bard"] {
            shown(&mut server, &mut ours, &asks(who, "levels", class));
        }
        for list in ["allspells", "allskills"] {
            shown(&mut server, &mut ours, &asks(who, list, ""));
        }
    }
    for levels in (0..=255).collect::<Vec<_>>().chunks(16) {
        let scene = scene(levels.iter().map(|level| person(1, *level, 0)).collect());
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        for who in 0..levels.len() {
            shown(&mut server, &mut ours, &asks(who, "commands", ""));
        }
    }
}

const SEEN: [&str; 11] = [
    "a class",
    "a god",
    "a page",
    "bad weather",
    "good weather",
    "in another form",
    "indoors",
    "monsters need no list",
    "no class",
    "no such class",
    "undefined ground",
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    now: i64,
    hours: usize,
    asks: Vec<Say>,
}

/// The one who asks. The other one waits somewhere if it is their shape.
const ASKS: usize = 1;

fn some_case(g: &mut Source) -> Case {
    let is_shape = g.bool_with(0.15);
    let who = Character {
        body: match is_shape {
            true => ACT_ISNPC,
            false => *g.pick(&[0, 0, 0, ACT_ISNPC, ACT_SHIFTER]),
        },
        trust: *g.pick(&[0, 0, 0, 1, 10]),
        flags: some_of(g, &[PLR_COLOR, PLR_CONTINUOUS], 0.5),
        level: g.int(1..=125),
        sex: g.int(0..=2),
        position: g.int(0..=9),
        ..somebody("Alia")
    }
    .possible();
    let other = Character {
        level: who.level,
        ..somebody("Borin")
    };
    let mut scene = scene(vec![other, who]);
    if is_shape {
        takes_shape(&mut scene.land.characters, 0, ASKS, None);
        scene.connections = vec![Some(ASKS)];
    }
    scene.land.rooms = vec![Room {
        flags: some_of(g, &[INDOORS], 0.35),
        sector: *g.pick(&[-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 34]),
        ..Room::default()
    }];
    if g.bool_with(0.1) {
        scene.connections.retain(|who| *who != Some(ASKS));
    }
    let ask = |g: &mut Source| {
        let command = *g.pick(&[
            "time",
            "weather",
            "weather",
            "terrain",
            "terrain",
            "levels",
            "levels",
            "commands",
            "allspells",
            "allskills",
        ]);
        let argument = *g.pick(&["", " ", " c", "  Knight", " x", " $CRyou", "9"]);
        asks(ASKS, command, argument)
    };
    Case {
        scene,
        now: EPOCH.0 + g.int(0..=2_000_000_000),
        hours: g.int(0..=30),
        asks: (0..8).map(|_| ask(g)).collect(),
    }
}

/// A calendar that has gone on for so many hours.
pub(super) fn clock(now: i64, hours: usize) -> Calendar {
    let mut chance = seeded(1);
    let mut calendar = Calendar::start(UnixTime(now), &mut chance).expect("a time after the first");
    for _ in 0..hours {
        while calendar.advance(&mut chance, |_| false).is_some() {}
    }
    calendar
}

/// What both answer. The server's log gets the address of a room on undefined ground, and ours its
/// number.
fn answered(server: &mut Server, ours: &mut Ours, ask: &Say) -> Vec<Text> {
    let [theirs, our] = [server.say(ask), ours.say(ask)].map(in_one);
    let is_log = |event: &Event| matches!(event, Event::Log(_));
    let (logs, our): (Vec<_>, Vec<_>) = our.into_iter().partition(is_log);
    assert_eq!(our, theirs, "{ask:?} {:#?}", ours.land.land);
    let texts = our.into_iter().map(|event| match event {
        Event::Read(ASKS, text) => text,
        other => panic!("{other:?} is for nobody else"),
    });
    let texts: Vec<_> = texts.collect();
    let undefined = "Ack! Please report this room to a god, it's undefined.\n\r";
    let logged = match texts.contains(&undefined.into()) {
        true => vec![Event::Log("Illegal sector type in room 1".into())],
        false => vec![],
    };
    // Whoever is not connected reads nothing of it.
    let away = ours.attention(ours.land.characters[ASKS]) == Attention::Away;
    assert!(logs == logged || away, "{logs:?}");
    texts
}

/// Whoever they are, wherever they are and whatever the weather is.
#[test]
fn everybody_gets_the_servers_answers() {
    let mut server = Server::new(program());
    // The first month is winter. A report of rain or lightning here
    // used to disagree with what the game told everyone outside.
    for (sky, words) in [
        (Sky::Raining, "snowy"),
        (Sky::Lightning, "white with blowing snow"),
    ] {
        let mut calendar = clock(EPOCH.0, 0);
        calendar.weather.set_sky(sky);
        let table = scene(vec![somebody("Alia"), somebody("Borin")]);
        server.lay_out(&table);
        server.begin(&calendar);
        let mut ours = Ours::new(&table);
        ours.calendar = Some(&calendar);
        let texts = answered(&mut server, &mut ours, &asks(ASKS, "weather", ""));
        let answer = format!("The sky is {words} and you feel a warm wind from south.\n\r");
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].as_bytes(), answer.as_bytes());
    }
    let table = scene(vec![somebody("Alia")]);
    server.lay_out(&table);
    let mut ours = Ours::new(&table);
    let at_limit = ["1"; 40].join("+");
    let too_deep = ["1"; 41].join("+");
    for expression in [
        "",
        "   ",
        "  2 + 3 * 4",
        "10 - 4 - 1",
        "2 * 3 + 4",
        "()",
        "12.",
        ".",
        ".7 / .3",
        "2+pi",
        "3+E",
        "3*SiN(1)+2",
        "COS((0))",
        "cos(1",
        "Sin(2",
        "sin 2",
        "cos",
        "2 *(3+4)",
        "(7",
        "12.3.4",
        "3=4",
        "5=5",
        "(6)%4",
        "7%3",
        "(4)#3",
        "-9",
        "2/0",
        "7|8",
        "6&5",
        "(1)?(0):(1)",
        "(0)?(1):(2)",
        "(1)?((0)?1:2):3",
        "(1)?1:",
        "(1)?",
        &at_limit,
        &too_deep,
        "99999999999999999999&1",
        "(5)%0.3",
        "(0-2)^.5",
        "10^99",
    ] {
        let question = asks(0, "calculate", expression);
        assert!(
            in_one(server.say(&question)) == in_one(ours.say(&question)),
            "the same calculation"
        );
    }
    reaches(&SEEN, 1000, some_case, |case| {
        let calendar = clock(case.now, case.hours);
        server.lay_out(&case.scene);
        server.begin(&calendar);
        let mut ours = Ours::new(&case.scene);
        ours.calendar = Some(&calendar);
        let who = &case.scene.land.characters[ASKS];
        cover(who.trust > 0, "a god");
        cover(who.body & ACT_POLYSELF != 0, "in another form");
        let op = ["+", "-", "*", "/", "&", "|", "=", "%", "^"][case.hours % 9];
        let expression = format!("({}){op}{}", case.now % 1000, case.hours % 10);
        let question = asks(ASKS, "calculate", &expression);
        assert!(
            in_one(server.say(&question)) == in_one(ours.say(&question)),
            "the same arithmetic"
        );
        for ask in &case.asks {
            for text in answered(&mut server, &mut ours, ask) {
                let text = String::from_utf8_lossy(text.as_bytes());
                cover(text.lines().count() > 11, "a page");
                for (part, outcome) in [
                    ("[Level]", "a class"),
                    ("bad weather", "bad weather"),
                    ("warm wind", "good weather"),
                    ("indoor", "indoors"),
                    ("hound-dog", "monsters need no list"),
                    ("must supply", "no class"),
                    ("don't recognize", "no such class"),
                    ("undefined", "undefined ground"),
                ] {
                    cover(text.contains(part), outcome);
                }
            }
        }
    });
}
