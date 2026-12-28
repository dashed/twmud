//! What people do that means nothing to the game: `game::socials` must show everybody what the
//! server's own act.social.c shows them, with the texts of the shipped files.

use conformance::telling::{Does, seeded};
use conformance::{repo, world};
use game::commands::{Command, Handler};
use game::world::template::Deeds;

use super::*;

pub(super) fn deeds() -> &'static Deeds {
    static DEEDS: OnceLock<Deeds> = OnceLock::new();
    let load = || Deeds::load(&world::files(&repo().join("lib")));
    DEEDS.get_or_init(|| load().unwrap_or_else(|e| panic!("{e}")))
}

fn all_of(handler: Handler) -> Vec<Command> {
    let has = |command: &Command| command.handler() == handler;
    Command::all().filter(has).collect()
}

/// With the shipped texts.
pub(super) fn server() -> Server {
    let mut server = Server::new(program());
    server.read_deeds(&repo().join("lib"));
    server
}

/// This scene in the server and in ours.
fn both<'a>(server: &mut Server, scene: &'a Scene, seed: u32) -> Ours<'a> {
    server.lay_out(scene);
    server.seed(seed);
    let mut ours = Ours::new(scene);
    ours.deeds = Some(deeds());
    ours.random = seeded(seed);
    ours
}

fn does(who: usize, command: Command, argument: &str) -> Say {
    Say::Do(Does {
        who,
        command,
        argument: argument.into(),
    })
}

/// Every social, alone, to somebody, to somebody who sleeps, to oneself and to nobody who is here.
#[test]
fn every_social_is_the_servers() {
    let mut server = server();
    let named = |words: &str, sex, position, name: &str| Character {
        words: words.into(),
        sex,
        position,
        flags: PLR_COLOR,
        ..somebody(name)
    };
    let scene = scene(vec![
        named("alia", 2, STANDING, "Alia"),
        named("borin", 1, STANDING, "Borin"),
        named("cat", 0, SLEEPING, "the cat"),
        named("dora", 2, STANDING, "Dora"),
    ]);
    let mut ours = both(&mut server, &scene, 1);
    let (mut shown, mut without) = (0, vec![]);
    for command in all_of(Handler::Action) {
        for argument in [
            "",
            " ",
            " borin",
            " cat",
            " me",
            " alia",
            " nobody",
            " borin me",
        ] {
            for who in [0, 1] {
                told(&mut server, &mut ours, &does(who, command, argument));
            }
        }
        match deeds().socials.find(i32::from(command.number().0)) {
            Some(_) => shown += 1,
            None => without.push(command.name()),
        }
    }
    assert_eq!(shown, 184);
    let known = [
        "nudge",
        "wonder",
        "numberonee",
        "snarl",
        "prank",
        "numberfivb",
        "numberfoua",
        "numberthrec",
        "worship",
        "zzitre",
        "gloat",
    ];
    assert_eq!(
        without, known,
        "whoever types them reads that there is no such action"
    );
}

/// The words that mean each of [`NAMES`].
const WORDS: [&str; 8] = [
    "alia", "borin", "horse", "zed", "lady", "oscar", "xerxes", "ursula",
];

fn some_command(g: &mut Source, land: &Land) -> Say {
    let here: Vec<_> = (0..land.characters.len())
        .filter(|n| land.characters[*n].room.is_some())
        .collect();
    let who = *g.pick(&here);
    let handler = match g.int(0..=9) {
        0..=1 => Handler::Insult,
        2 => Handler::Pose,
        _ => Handler::Action,
    };
    let mut commands = all_of(handler);
    if handler == Handler::Action && g.bool_with(0.3) {
        // Not for whoever lies there.
        let social = |command: &Command| deeds().socials.find(i32::from(command.number().0));
        commands.retain(|command| social(command).is_some_and(|social| social.position > 4));
    }
    let command = *g.pick(&commands);
    let argument = match g.int(0..=9) {
        0..=6 => format!(" {}", WORDS[g.int(0..=land.characters.len() - 1)]),
        7 => " me".into(),
        8 => String::new(),
        _ => g
            .pick(&["  ", " nobody", " 2.alia", " $N", " self "])
            .to_string(),
    };
    does(who, command, &argument)
}

#[test]
fn everybody_sees_what_the_server_shows_of_socials() {
    let mut server = server();
    let scenes = |g: &mut Source| {
        let mut scene = some_scene(g);
        // Somebody is in a room.
        scene.land.characters[0].room = Some(0);
        for (who, words) in scene.land.characters.iter_mut().zip(WORDS) {
            who.words = words.into();
            who.level = match g.bool_with(0.1) {
                true => deeds().poses[0].level.into(),
                false => g.int(1..=30),
            };
            if g.bool_with(0.3) {
                who.position = g.int(SLEEPING..=STANDING);
            }
        }
        let does: Vec<_> = (0..12).map(|_| some_command(g, &scene.land)).collect();
        (scene, does, g.int(0..=u32::MAX))
    };
    let outcomes = [
        "to somebody",
        "somebody unseen",
        "hidden from the other",
        "not in a proper position",
        "not here",
        "insulted",
        "posed",
        "not for them",
        "from the first pose on",
        "a program sees it",
    ];
    reaches(&outcomes, 2000, scenes, |(scene, does, seed)| {
        let mut ours = both(&mut server, &scene, seed);
        for does in &does {
            let events = told(&mut server, &mut ours, does);
            covers_social(&scene, &ours, does, &events);
        }
    });
}

fn covers_social(scene: &Scene, ours: &Ours, does: &Say, events: &[Event]) {
    let Say::Do(does) = does else {
        return;
    };
    let has = |text: &str| {
        let text = text.as_bytes();
        events.iter().any(|event| match event {
            Event::Read(_, read) => read.as_bytes().windows(text.len()).any(|part| part == text),
            _ => false,
        })
    };
    let actor = &scene.land.characters[does.who];
    let argument = does.argument.as_bytes();
    let other = WORDS
        .iter()
        .position(|word| argument == format!(" {word}").as_bytes());
    let other = other.filter(|n| scene.land.characters[*n].room == actor.room);
    let id = |n: usize| ours.land.characters[n];
    let found = other.filter(|n| *n != does.who && sight::can_see(ours, id(does.who), id(*n)));
    let handler = does.command.handler();
    let social = handler == Handler::Action;
    if let Some(other) = found {
        cover(social, "to somebody");
        cover(handler == Handler::Insult, "insulted");
        let sees = sight::can_see(ours, id(other), id(does.who));
        let reads = events
            .iter()
            .any(|event| matches!(event, Event::Read(who, _) if *who == other));
        cover(reads && !sees, "somebody unseen");
        let shown = deeds().socials.find(i32::from(does.command.number().0));
        let hidden = shown.is_some_and(|social| social.hidden);
        cover(hidden && !sees && !reads, "hidden from the other");
    }
    cover(has("not in a proper position"), "not in a proper position");
    cover(other.is_none() && social && argument.len() > 1, "not here");
    if handler == Handler::Pose {
        let refused = has("You can't do that.");
        cover(refused, "not for them");
        cover(!refused, "posed");
        let lowest = deeds().poses[0].level;
        cover(
            !refused && actor.level == i64::from(lowest),
            "from the first pose on",
        );
    }
    let sees = |event: &Event| matches!(event, Event::Saw(..));
    cover(events.iter().any(sees), "a program sees it");
}
