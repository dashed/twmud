//! What people say to those around them and on the channels, and who hears it.

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::following::{PLR_AFK, PLR_ECHO, PLR_NOSHOUT};
use conformance::land::{Character, Land, Room, Thing, Vitals};
use conformance::movement::flag::{
    ACT_IMMORTAL, ACT_ISNPC, AFF_CHARM, AFF_DETECT_INVISIBLE, AFF_INVISIBLE, PLR_BRUJAH,
    PLR_STEALTH,
};
use conformance::places::Place;
use conformance::speech::Voices;
use conformance::telling::{Does, Event, Ours, PLR_COLOR, Say, Scene, Server};
use conformance::world::NOW;
use ephyra::Source;
use game::calendar::SECONDS_IN_A_YEAR;
use game::channels::Announced;
use game::commands::Command;
use game::world::live::Guild;
use game::world::text::Text;

use crate::shapes::takes_shape;
use crate::{cover, reaches};

/// `AFF_SILENCE`, and `SILENCE` of a room.
const AFF_SILENCE: i64 = 1 << 21;
const SILENCE: i64 = 1 << 10;
const NOTE: i64 = 16;
const PEN: i64 = 21;
const STANDING: i64 = 8;
/// `ACT_IT`: whoever has to tag somebody.
const IT: i64 = 1 << 17;

/// With the sanitizers, which notice a text that is longer than there is room for.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("telling", Build::Sanitize))
}

/// The words that mean somebody, and what others read of them.
const PEOPLE: [(&str, &str); 7] = [
    ("ann", "Ann"),
    ("ben", "Ben"),
    ("cat", "Cat"),
    ("zeus", "Zeus"),
    ("rat brown", "a brown rat"),
    (
        "avatar tempest",
        "The Avatar of the antipaladin god Tempest",
    ),
    ("wolf", "the $CRwolf$CN"),
];
/// The first who is a monster, if they are not in the shape of one.
const RAT: usize = 4;

/// Each command that speaks on a channel.
const CHANNELS: [&str; 14] = [
    "think", ";", "imp", "shout", "rumor", "log", "gcomm", "holler", "quest", "swear", "trivia",
    "rprumor", "brujah", "newbie",
];
/// `COM_*` in channels.h: the bit of each channel.
const BITS: [i32; 15] = [
    0x1, 0x2, 0x4, 0x8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000,
];

fn some_of(g: &mut Source, flags: &[(i64, f64)]) -> i64 {
    let of = |(flag, likely): &(i64, f64)| if g.bool_with(*likely) { *flag } else { 0 };
    flags.iter().map(of).sum()
}

/// What `report` says of somebody. They have the mana to speak, until they are tired.
fn some_vitals(g: &mut Source, monster: bool) -> Vitals {
    // No monster is ever hungry, thirsty or drunk.
    let [drunk, full] = if monster { [-1, -1] } else { [0, 10] };
    Vitals {
        hit_points: g.int(1..=100),
        most_hit_points: 100,
        mana: 100,
        more_mana: g.int(0..=50),
        movement: g.int(0..=100),
        more_movement: g.int(0..=50),
        drunk,
        full,
        quenched: full,
        birth: NOW.0 - 20 * SECONDS_IN_A_YEAR,
        constitution: 10,
        race: 0,
        meditation: 0,
    }
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let monster = n >= RAT;
    let (words, name) = PEOPLE[n];
    Character {
        room: Some(if g.bool_with(0.7) {
            0
        } else {
            g.int(0..=rooms - 1)
        }),
        words: words.into(),
        name: name.into(),
        // Such a number can be in a save, or a god sets it.
        guild: if monster {
            0
        } else {
            *g.pick(&[0, 1, 1, 1, 2, 2, 2, 26, 99_999_999, -1])
        },
        title: if monster { "" } else { "the $CGreen, 5$ a day" }.into(),
        body: match monster {
            true => ACT_ISNPC | some_of(g, &[(ACT_IMMORTAL, 0.1), (IT, 0.1)]),
            false => some_of(g, &[(IT, 0.3)]),
        },
        flags: match monster {
            // The server gives it to each.
            true => PLR_ECHO,
            false => some_of(
                g,
                &[
                    (PLR_ECHO, 0.5),
                    (PLR_COLOR, 0.2),
                    (PLR_AFK, 0.1),
                    (PLR_NOSHOUT, 0.05),
                    (PLR_STEALTH, 0.1),
                    (PLR_BRUJAH, 0.5),
                ],
            ),
        },
        affected: some_of(
            g,
            &[
                (AFF_CHARM, if monster { 0.3 } else { 0.02 }),
                (AFF_INVISIBLE, 0.1),
                (AFF_DETECT_INVISIBLE, 0.3),
                (AFF_SILENCE, 0.05),
            ],
        ),
        trust: match words {
            "zeus" => *g.pick(&[1, 2, 7, 8, 9]),
            _ => 0,
        },
        level: *g.pick(&[1, 15, 16, 40]),
        position: if g.bool_with(0.8) {
            STANDING
        } else {
            g.int(3..=8)
        },
        sex: g.int(0..=2),
        vitals: Some(some_vitals(g, monster)),
        ..Character::default()
    }
}

/// The first one carries this.
fn thing(words: &str, kind: i64, action: &str) -> Thing {
    Thing {
        words: words.into(),
        name: words.into(),
        kind,
        action: action.into(),
        place: Place::Carried(0),
        ..Thing::default()
    }
}

fn some_scene(g: &mut Source) -> Scene {
    let rooms = g.int(1..=3);
    let mut characters: Vec<_> = (0..g.int(3..=PEOPLE.len()))
        .map(|n| some_character(g, n, rooms))
        .collect();
    // Ben has taken the shape of a rat.
    let is_shape = characters.len() > RAT && g.bool_with(0.2);
    if is_shape {
        takes_shape(&mut characters, 1, RAT, None);
    }
    let all = 0..characters.len();
    let connections = all
        .clone()
        .filter(|who| g.bool_with(if *who < RAT { 0.95 } else { 0.5 }));
    let connections = connections.filter(|who| !(is_shape && *who == 1));
    let connections = connections.map(Some).collect();
    let writing = all.clone().filter(|_| g.bool_with(0.05)).collect();
    let follows = match characters.len() > RAT && g.bool_with(0.5) {
        true => vec![(RAT, 0)],
        false => Vec::new(),
    };
    let blocks = all.clone().map(|_| match g.bool_with(0.4) {
        true => BITS.iter().filter(|_| g.bool_with(0.2)).sum(),
        false => 0,
    });
    let blocks = blocks.collect();
    let room = |g: &mut Source| Room {
        flags: some_of(g, &[(SILENCE, 0.08)]),
        is_swept: g.bool_with(0.4),
        ..Room::default()
    };
    let watching = all.filter(|who| *who >= RAT && g.bool_with(0.5)).collect();
    Scene {
        watching,
        blocks,
        has_quests: g.bool_with(0.7),
        land: Land {
            rooms: (0..rooms).map(|_| room(g)).collect(),
            characters,
            items: vec![
                thing("paper", NOTE, ""),
                thing("letter", NOTE, "Dear Ann"),
                thing("pen", PEN, ""),
            ],
            ..Land::default()
        },
        connections,
        writing,
        follows,
        ..Scene::default()
    }
}

/// What somebody does, or what the game says to all.
#[derive(Clone, Debug)]
enum Deed {
    Types(usize, &'static str, String),
    Announces(Announced, String),
}

const WORDS: [&str; 9] = [
    "hello there",
    "x",
    "  two  spaces ",
    "$n",
    "$$ $CRred$CN",
    "'%s'",
    "\u{e9}t\u{e9}",
    "that is 5$ a day",
    "whoever",
];

fn some_deed(g: &mut Source, people: &[Character]) -> Deed {
    let words = *g.pick(&WORDS);
    let who = loop {
        let who = g.int(0..=people.len() - 1);
        if people[who].room.is_some() {
            break who;
        }
    };
    let whom = |g: &mut Source| {
        let words = ["ann", "ben", "cat", "zeus", "rat", "wolf", "self", "nobody"];
        *g.pick(&words)
    };
    let (command, argument) = match g.int(0..=24) {
        0 => {
            let what = *g.pick(&[Announced::Auction, Announced::Vote]);
            return Deed::Announces(what, format!("$Cc{words}$CN\n\r"));
        }
        1 | 2 => (*g.pick(&["say", "'", "rpsay"]), words.to_owned()),
        3 | 4 => {
            let whom = whom(g);
            (*g.pick(&["whisper", "ask"]), format!("{whom} {words}"))
        }
        5 => {
            let some = |g: &mut Source| *g.pick(&["paper", "Pen", "letter", "crayon", ""]);
            let on = *g.pick(&["", "on "]);
            let both = format!("{on}{} with {}", some(g), some(g));
            return Deed::Types(0, "write", both);
        }
        6 => ("channels", String::new()),
        7 => ("deafen", String::new()),
        8 => {
            let how = *g.pick(&["", "help", "act", "de", "Deactivate", "nothing"]);
            ("qcontrol", how.to_owned())
        }
        9 => {
            let words = if g.bool_with(0.25) { "" } else { words };
            (*g.pick(&["emote", ":"]), words.to_owned())
        }
        10 | 11 => ("tag", whom(g).to_owned()),
        12 => {
            let words = if g.bool_with(0.5) { "" } else { words };
            ("report", words.to_owned())
        }
        13 => {
            let how = *g.pick(&["", "", " ", "on", "OFF", "off", "on ", "\ton", "nothing"]);
            // Hardly anybody else can.
            let monster = people.len() > RAT && g.bool_with(0.8);
            let who = if monster { RAT } else { who };
            return Deed::Types(who, "guard", how.to_owned());
        }
        _ => {
            let words = match g.int(0..=4) {
                0 => "",
                1 => "who",
                _ => words,
            };
            (*g.pick(&CHANNELS), words.to_owned())
        }
    };
    Deed::Types(who, command, argument)
}

/// What takes several things at once to come about: a monster watches and is told to stop, somebody
/// speaks to a player who is away, or Ann writes on paper.
fn something_seldom(g: &mut Source, people: &mut [Character]) -> Vec<Deed> {
    let is_shape = people.get(RAT).is_some_and(|rat| rat.shape_of.is_some());
    let meet = |people: &mut [Character], who: usize| {
        for one in [0, who] {
            people[one].room = Some(0);
            people[one].position = STANDING;
            people[one].affected = 0;
        }
    };
    match g.int(0..=19) {
        0 | 1 if people.len() > RAT && !is_shape => {
            meet(people, RAT);
            let how = *g.pick(&["", "off", "OFF"]);
            let guard = |how: &str| Deed::Types(RAT, "guard", how.to_owned());
            vec![guard("on"), guard(how)]
        }
        2 => {
            // Ben may be a rat now.
            let by = if is_shape { RAT } else { 1 };
            meet(people, by);
            people[0].flags |= PLR_AFK;
            let command = *g.pick(&["whisper", "ask"]);
            let words = format!("ann {}", g.pick(&WORDS));
            vec![Deed::Types(by, command, words)]
        }
        3 => {
            meet(people, 1);
            vec![Deed::Types(0, "write", "on paper with pen".to_owned())]
        }
        _ => Vec::new(),
    }
}

const OUTCOMES: [&str; 31] = [
    "somebody says something",
    "somebody whispers",
    "somebody asks",
    "somebody writes",
    "somebody cannot make a sound",
    "nothing to write with",
    "a channel is heard",
    "a channel is blocked",
    "a channel is heard again",
    "somebody unseen speaks",
    "gods read who it is",
    "too low on energy",
    "somebody would not hear themselves",
    "who listens",
    "all channels are blocked",
    "a list of channels",
    "an announcement",
    "quests begin or end",
    "a charmed one speaks",
    "somebody is away",
    "a program notices something",
    "somebody does as they say",
    "nothing to do",
    "in a guild that there is not",
    "somebody is tagged",
    "somebody is not it",
    "nobody to tag",
    "somebody reports",
    "a monster watches somebody",
    "a monster watches nobody",
    "a monster watches no more",
];

fn types(who: usize, command: &str, argument: &str) -> Say {
    let argument = match argument.is_empty() {
        true => Text::default(),
        false => format!(" {argument}").into_bytes().into(),
    };
    let command = Command::find(command.as_bytes()).expect(command);
    Say::Do(Does {
        who,
        command,
        argument,
    })
}

/// After any commands by anybody, everybody has read the same in both servers, and listens to the
/// same channels.
#[test]
fn everybody_hears_the_same_as_in_the_server() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let mut scene = some_scene(g);
        let first = something_seldom(g, &mut scene.land.characters);
        let tired: Vec<_> = (0..scene.land.characters.len())
            .map(|_| if g.bool_with(0.3) { g.int(80..=100) } else { 0 })
            .collect();
        let steps = 0..g.int(1..=12);
        let deeds = steps.map(|_| some_deed(g, &scene.land.characters));
        let deeds: Vec<_> = first.into_iter().chain(deeds).collect();
        (scene, tired, deeds)
    };
    reaches(&OUTCOMES, 1500, scenes, |(scene, tired, deeds)| {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        for (who, by) in tired.iter().enumerate() {
            let who = ours.land.characters[who];
            let world = &mut ours.land.world;
            let left = world.character(who).unwrap().energy().mana();
            world.pay_mana(who, left.min(*by).into());
        }
        server.takes_points_of(&ours);
        assert_eq!(ours.voices(), server.voices(), "at the beginning");
        for deed in deeds {
            let before = ours.voices();
            let (we, they) = match &deed {
                Deed::Types(who, command, argument) => {
                    let say = types(*who, command, argument);
                    (ours.say(&say), server.say(&say))
                }
                Deed::Announces(what, text) => (
                    ours.announce(*what, text.as_bytes()),
                    server.announce(*what, text.as_bytes()),
                ),
            };
            assert_eq!(we, they, "{deed:?}");
            let after = ours.voices();
            assert_eq!(after, server.voices(), "after {deed:?}");
            covers(&deed, &they, &before, &after);
            if let Deed::Types(who, "gcomm", _) = deed {
                let guild = scene.land.characters[who].guild;
                let vain = Event::Read(who, "You wouldn't be able to hear yourself.\n\r".into());
                let has_number = guild != 0 && Guild::from_number(guild).is_none();
                cover(has_number && they.contains(&vain), OUTCOMES[23]);
            }
        }
    });
}

fn covers(deed: &Deed, events: &[Event], before: &Voices, after: &Voices) {
    let read = |text: &str| {
        events.iter().any(|event| match event {
            Event::Read(_, read) => {
                let mut parts = read.as_bytes().windows(text.len());
                parts.any(|part| part == text.as_bytes())
            }
            _ => false,
        })
    };
    let Deed::Types(actor, command, argument) = deed else {
        return cover(!events.is_empty(), OUTCOMES[16]);
    };
    let is_channel = CHANNELS.contains(command);
    let said = events.iter().any(|event| matches!(event, Event::Said(..)));
    cover(said, OUTCOMES[0]);
    cover(read(" whispers to you, "), OUTCOMES[1]);
    let does = matches!(*command, "emote" | ":");
    let of_others = |event: &Event| matches!(event, Event::Read(who, _) if who != actor);
    cover(does && events.iter().any(of_others), OUTCOMES[21]);
    cover(read("But what?"), OUTCOMES[22]);
    cover(read(" asks you "), OUTCOMES[2]);
    cover(before.people[0].paper != after.people[0].paper, OUTCOMES[3]);
    cover(read("you can't make a sound"), OUTCOMES[4]);
    cover(read("is no good for writing with"), OUTCOMES[5]);
    let others = events.iter().filter(|event| match event {
        Event::Read(_, text) => !text.as_bytes().starts_with(b"You"),
        _ => false,
    });
    cover(
        is_channel && !matches!(argument.trim(), "" | "who") && others.count() > 1,
        OUTCOMES[6],
    );
    cover(read("anymore."), OUTCOMES[7]);
    cover(read("You will now hear"), OUTCOMES[8]);
    cover(is_channel && read("Someone"), OUTCOMES[9]);
    cover(
        is_channel && argument != "who" && read(" (a brown rat)"),
        OUTCOMES[10],
    );
    cover(read("too low on energy"), OUTCOMES[11]);
    cover(read("able to hear yourself"), OUTCOMES[12]);
    cover(
        is_channel && argument == "who" && read("5$ a day"),
        OUTCOMES[13],
    );
    cover(read("not hear mortal channels"), OUTCOMES[14]);
    cover(read("trivia "), OUTCOMES[15]);
    cover(before.has_quests != after.has_quests, OUTCOMES[17]);
    cover(read("You are charmed!"), OUTCOMES[18]);
    cover(read(" is AFK"), OUTCOMES[19]);
    let saw = events.iter().any(|event| matches!(event, Event::Saw(..)));
    cover(saw, OUTCOMES[20]);
    cover(read("and yell 'You're it!'"), OUTCOMES[24]);
    cover(read("unless you're it"), OUTCOMES[25]);
    cover(
        read("anyone like that") || read("catch someone"),
        OUTCOMES[26],
    );
    cover(read("You report '"), OUTCOMES[27]);
    cover(read(" alertly watches you."), OUTCOMES[28]);
    cover(read(" alertly watches $N."), OUTCOMES[29]);
    cover(read(" relaxes."), OUTCOMES[30]);
}

/// Players in one room, who all listen to everything. The last one is a god.
fn hall(people: &[(&str, &str)]) -> Scene {
    let person = |(n, (words, name)): (usize, &(&str, &str))| Character {
        room: Some(0),
        words: (*words).into(),
        name: (*name).into(),
        flags: PLR_ECHO,
        title: "the Listener".into(),
        trust: if n + 1 == people.len() { 9 } else { 0 },
        level: 40,
        position: STANDING,
        ..Character::default()
    };
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: people.iter().enumerate().map(person).collect(),
            ..Land::default()
        },
        connections: (0..people.len()).map(Some).collect(),
        ..Scene::default()
    }
}

/// What both servers answer to this.
fn answer(server: &mut Server, ours: &mut Ours, say: &Say) -> Vec<Event> {
    let (we, they) = (ours.say(say), server.say(say));
    assert_eq!(we, they, "{say:?}");
    assert_eq!(ours.voices(), server.voices(), "after {say:?}");
    they
}

/// Nobody hears a channel while they write. A god can have them begin a note meanwhile. Then the first
/// text ends (patch 0292), and they hear the channels: `IS_WRITING` does not know of paper.
#[test]
fn whoever_begins_a_note_hears_the_channels() {
    let mut scene = hall(&[("ann", "Ann"), ("zeus", "Zeus")]);
    scene.writing = vec![0];
    scene.land.items = vec![thing("paper", NOTE, ""), thing("pen", PEN, "")];
    let (mut server, mut ours) = both(&scene);
    let steps = [
        types(1, "shout", "hello"),
        types(0, "write", "paper with pen"),
        types(1, "shout", "hello"),
    ];
    let [before, _, after] = steps.map(|step| answer(&mut server, &mut ours, &step));
    let ann_hears = |events: &[Event]| {
        let mut heard = events.iter();
        heard.any(|event| matches!(event, Event::Read(0, _)))
    };
    assert_eq!((ann_hears(&before), ann_hears(&after)), (false, true));
}

fn both(scene: &Scene) -> (Server, Ours<'_>) {
    let mut server = Server::new(program());
    server.lay_out(scene);
    let ours = Ours::new(scene);
    server.takes_points_of(&ours);
    (server, ours)
}

/// Names and titles as long as the longest of the shipped monsters, and far longer.
#[test]
fn a_name_of_any_length_is_heard() {
    for length in [41, 300, 4_000] {
        let long = "x".repeat(length);
        let mut scene = hall(&[("ann", "Ann"), ("beast", &long), ("zeus", "Zeus")]);
        let characters = &mut scene.land.characters;
        characters[0].title = long.as_str().into();
        characters[1].body = ACT_ISNPC;
        let (mut server, mut ours) = both(&scene);
        let events = answer(&mut server, &mut ours, &types(1, "rumor", "hello"));
        let expected = |who, name: &str| {
            let text = format!("{name} rumors 'hello'\n\r");
            Event::Read(who, text.as_str().into())
        };
        assert!(events.contains(&expected(0, &long)), "{events:?}");
        assert!(
            events.contains(&expected(2, &format!("beast ({long})"))),
            "{events:?}"
        );
        let events = answer(&mut server, &mut ours, &types(2, "rumor", "who"));
        for line in [format!("ann {long}\n\r"), format!("{long} (beast)\n\r")] {
            let line = Event::Read(2, line.as_str().into());
            assert!(events.contains(&line), "{events:?}");
        }
    }
}

/// Whoever says something reads it as they typed it, and so do those who hear it.
#[test]
fn everybody_reads_the_words() {
    let scene = hall(&[("ann", "Ann"), ("zeus", "Zeus")]);
    let (mut server, mut ours) = both(&scene);
    let expected: [(&str, &str, [&str; 2]); 3] = [
        (
            "whisper",
            "ann it is 5$",
            [
                "You whisper to Ann, 'it is 5$'\n\r",
                "Zeus whispers to you, 'it is 5$'\n\r",
            ],
        ),
        (
            "ask",
            "ann is it 5$",
            [
                "You ask Ann, 'is it 5$'\n\r",
                "Zeus asks you 'is it 5$'\n\r",
            ],
        ),
        ("write", "paper quill", ["You have no paper.\n\r", ""]),
    ];
    for (command, argument, [own, theirs]) in expected {
        let events = answer(&mut server, &mut ours, &types(1, command, argument));
        assert!(events.contains(&Event::Read(1, own.into())), "{events:?}");
        let heard = Event::Read(0, theirs.into());
        assert!(theirs.is_empty() || events.contains(&heard), "{events:?}");
    }
    let mut scene = scene;
    scene.land.characters[0].trust = 9;
    let (mut server, mut ours) = both(&scene);
    let events = answer(&mut server, &mut ours, &types(1, "log", "it is done"));
    let heard = Event::Read(0, "[zeus it is done]\n\r".into());
    assert!(events.contains(&heard), "{events:?}");

    // A skill can leave less than zero. A shout needs mana and a rumor needs none.
    let scene = hall(&[("ann", "Ann"), ("ben", "Ben"), ("zeus", "Zeus")]);
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    let ann = ours.land.characters[0];
    let world = &mut ours.land.world;
    let left = world.character(ann).unwrap().energy().mana();
    world.pay_mana(ann, i32::from(left) + 1);
    server.takes_points_of(&ours);
    let tired = "You are too low on energy to do that.\n\r";
    let shout = answer(&mut server, &mut ours, &types(0, "shout", "here"));
    assert_eq!(shout, [Event::Read(0, tired.into())]);
    assert_eq!(server.voices().people[0].mana, -1);
    let rumor = answer(&mut server, &mut ours, &types(0, "rumor", "here"));
    assert_eq!(rumor.len(), 3);
    for whom in [1, 2] {
        assert!(rumor.contains(&Event::Read(whom, "ann rumors 'here'\n\r".into())));
    }
    assert_eq!(server.voices().people[0].mana, -1);
}
