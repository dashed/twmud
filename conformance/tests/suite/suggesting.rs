//! A bard talks a monster into something: `do_suggestion` beside `game::skills::mind`. What the monster
//! does then is told here, and not done: it is whatever command there is.

use conformance::drive::Program;
use conformance::spells::{At, Body, Event, Person, Scene, Seen, Thing};
use ephyra::Source;
use game::class::Class;
use game::commands::{Command, says_nothing};
use game::skills::Skill;
use game::skills::feats::feat;
use game::slot::Slot;
use game::world::number::ItemNumber;

use crate::feats::scene;
use crate::spells::{in_a_field, rarely, rig, somebody};
use crate::{cover, reaches};

pub(super) const LUTE: ItemNumber = ItemNumber(32314);

/// What comes of it, by how the text begins that says so.
const TOLD: [(&str, &str); 11] = [
    ("holds nothing", "You must hold an instrument"),
    ("holds no instrument", "You cannot play on"),
    ("says too little", "Whom do you wish to suggest"),
    ("nobody is there", "Try suggesting to someone"),
    ("to a god", "Do you really think you can influence"),
    ("to a player", "You can just keep your suggestions"),
    (
        "to somebody busy or asleep",
        "You decide against persuading",
    ),
    ("makes them angry", "The now angry "),
    ("does not persuade them", "$N is not persuaded."),
    ("something else than one may", "You can't suggest that"),
    ("persuades them", "Ok."),
];

/// The user plays, more often than not, and says to somebody what they could do.
fn some_case(g: &mut Source) -> (Scene, String, u64) {
    let named = feat(Skill::Kick).expect("it is for somebody who is named");
    let (mut scene, line, seed) = scene(g, Skill::Suggestion, named, "suggestion");
    let held = *g.weighted(&[(8, Some(LUTE)), (1, Some(ItemNumber(3022))), (1, None)]);
    scene
        .things
        .retain(|thing| thing.at != At::Worn(0, Slot::Held));
    scene
        .things
        .extend(held.map(|held| Thing::new(At::Worn(0, Slot::Held), held)));
    // A monster of a named kind, or somebody in its shape, has that kind's abilities.
    if !rarely(g, 4) && matches!(scene.people[0].body, Body::Player | Body::Monster) {
        scene.people[0].abilities = [18; 5];
    }
    let commands: Vec<Command> = Command::all().filter(Command::is_original).collect();
    let command = g.pick(&commands).name();
    let part = &command[..g.int(1..=command.len())];
    let what = match g.int(0..12) {
        0 => String::new(),
        1 => "the".to_owned(),
        2 => "xyzzy".to_owned(),
        3 => format!("the {command} now"),
        4 => command.to_uppercase(),
        5 => part.to_owned(),
        6 => format!("{command} $N $$ %s"),
        _ => command.to_owned(),
    };
    (scene, format!("{line} {what}"), seed)
}

fn compared(scene: &Scene, server: &mut Program, line: &str, seed: u64) -> (Seen, Vec<String>) {
    let (theirs, said) = scene.server_reads(server, line, seed);
    assert_eq!(scene.ours_reads(line, seed), theirs, "{line}");
    (theirs, said)
}

#[test]
fn whoever_is_persuaded_does_it() {
    let outcomes: Vec<&str> = TOLD.iter().map(|(outcome, _)| *outcome).collect();
    let mut server = rig();
    reaches(&outcomes, 2_000, some_case, |(scene, line, seed)| {
        let (theirs, said) = compared(&scene, &mut server, &line, seed);
        for (outcome, begins) in TOLD {
            cover(said.iter().any(|text| text.starts_with(begins)), outcome);
        }
        let obeys = { theirs.events.iter() }.any(|event| matches!(event, Event::Obeys { .. }));
        assert_eq!(
            obeys,
            said.iter().any(|text| text.starts_with("Ok.")),
            "{line}"
        );
    });
}

/// Each command of the table, until one attempt goes well: some can be suggested, and the others cannot.
#[test]
fn the_same_commands_can_be_suggested() {
    let mut bard = Person {
        mana: 200,
        abilities: [18; 5],
        knows: vec![(Skill::Suggestion, 100)],
        ..somebody()
    };
    bard.is_also(Class::Bard, 100);
    let scene = Scene {
        things: vec![Thing::new(At::Worn(0, Slot::Held), LUTE)],
        ..in_a_field(vec![bard, somebody().into_monster()])
    };
    let mut server = rig();
    let mut may = 0;
    for command in Command::all() {
        // The range checked by the proof excludes the end marker and empty entries.
        assert!((1..10_000).contains(&command.number().0));
        if !command.is_original() {
            assert!(!game::skills::mind::may_suggest(command.number()));
            continue;
        }
        let line = format!("suggestion person1 {}", command.name());
        if says_nothing(command.name().as_bytes()) {
            let (seen, said) = compared(&scene, &mut server, &line, 0);
            let asks = |text: &String| text.starts_with("Whom do you wish to suggest");
            assert!(said.iter().any(asks), "{line}");
            assert!(!seen.events.iter().any(|e| matches!(e, Event::Obeys { .. })));
            continue;
        }
        let attempts = (0..200).map(|seed| compared(&scene, &mut server, &line, seed).1);
        let well = attempts.filter_map(|said| {
            let says = |begins: &str| said.iter().any(|text| text.starts_with(begins));
            match says("Ok.") {
                true => Some(true),
                false => says("You can't suggest that").then_some(false),
            }
        });
        let well = { well }
            .next()
            .unwrap_or_else(|| panic!("{line}: it never goes well"));
        may += u32::from(well);
    }
    assert!(may > 200, "{may} can be suggested");
}
