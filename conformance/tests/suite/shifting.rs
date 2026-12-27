//! `shift`: a shifter becomes what a corpse was that lies there, or what a sample is of. Who may, what is found
//! by what they type, what each corpse gives, what it costs, and what they have and are in their new body,
//! with the server's own `do_shift` beside `game::skills`. And `palm`, which had the same fault.

use conformance::spells::{At, Body, CORPSE, Dead, Event, Person, Place, Scene, Thing};
use ephyra::Source;
use game::class::{Class, Classes};
use game::skills::Skill;
use game::skills::feats::feat;
use game::world::flags::{AffectFlags, ItemFlags};
use game::world::number::{ItemNumber, MonsterNumber};
use rules::position::Position;

use crate::spells::{in_a_field, rarely, rig, somebody};
use crate::{cover, feats, reaches};

/// What a sample is: `do_sample` makes them of this kind, with this mark. They are an apple here by their name.
const SAMPLE: ItemNumber = ItemNumber(544);
const OF_A_CORPSE: i32 = 4;
const BAG: ItemNumber = ItemNumber(3032);
/// There are so many samples of a corpse, or more, that nothing is left to become.
const USED_UP: i32 = 3;
/// No monster in the world is of this kind.
const NOBODY: MonsterNumber = MonsterNumber(99_999);

/// A monster of any level from 1 to 88, with a race that wears armor or not.
fn kind(g: &mut Source) -> MonsterNumber {
    MonsterNumber(g.int(50..=108))
}

fn corpse(g: &mut Source) -> Thing {
    let mut corpse = Thing::new(At::OnTheFloor(Place::Here), CORPSE);
    corpse.values = [
        35,
        0,
        // At 0 it is only called so.
        *g.weighted(&[(4, 1), (2, 2), (2, USED_UP), (1, -1), (2, 0)]),
        0,
    ];
    let kind = kind(g);
    corpse.died = *g.weighted(&[
        (10, Some(Dead::Monster(kind))),
        (1, None),
        (1, Some(Dead::Monster(NOBODY))),
    ]);
    corpse
}

fn sample(g: &mut Source) -> Thing {
    let mut sample = Thing::new(At::OnTheFloor(Place::Here), SAMPLE);
    let kind = kind(g);
    let MonsterNumber(kind) = *g.weighted(&[(6, kind), (1, MonsterNumber(0)), (1, NOBODY)]);
    let mark = if rarely(g, 8) { 0 } else { OF_A_CORPSE };
    sample.values = [0, 0, kind, mark];
    sample
}

/// Somebody types `shift` where corpses, samples and other things lie. Mostly nothing keeps them from it but
/// what they mean.
fn scene(g: &mut Source) -> (Scene, String, u64) {
    let melt = feat(Skill::Melt).expect("it is in the table");
    let (mut scene, _, seed) = feats::scene(g, Skill::Shift, melt, "shift");
    if !rarely(g, 5) {
        let me = &mut scene.people[0];
        // Whoever fights cannot do it.
        (me.position, me.mana, me.fights) = (Position::Standing, 200, None);
        for flag in [
            AffectFlags::BLIND,
            AffectFlags::CHARM,
            AffectFlags::PARALYSIS,
        ] {
            me.affected = me.affected.without(flag);
        }
        scene.is_dark = false;
    }
    if let Some(other) = scene.people.get_mut(1)
        && other.place == Place::Here
        && rarely(g, 3)
    {
        other.fights = Some(0);
    }
    let mut names = Vec::new();
    for _ in 0..g.int(1..=3) {
        let (name, mut one) = match g.weighted(&[(5, 0), (4, 1), (1, 2)]) {
            0 => ("corpse", corpse(g)),
            1 => ("apple", sample(g)),
            _ => {
                let mut bag = Thing::new(At::OnTheFloor(Place::Here), BAG);
                // It has the number that makes a corpse of what is called so.
                bag.values[2] = i32::from(!rarely(g, 4));
                ("bag", bag)
            }
        };
        if rarely(g, 12) {
            one.flags = one.flags.with(ItemFlags::INVISIBLE);
        }
        scene.things.push(one);
        if name == "corpse" && rarely(g, 3) {
            let within = At::Inside(scene.things.len() - 1);
            scene.things.push(Thing::new(within, ItemNumber(3042)));
        }
        names.push(name);
    }
    let name = *g.pick(&names);
    let is_second = names.iter().filter(|other| **other == name).count() > 1 && g.bool();
    let name = match g.weighted(&[(8, 0), (1, 1), (1, 2), (1, 3), (1, 4)]) {
        0 if is_second => format!("2.{name}"),
        0 => name.to_owned(),
        1 => format!("the {name}"),
        2 => format!("{name} more"),
        3 => String::new(),
        _ => (*g.pick(&["deer dead", "person1", "3.corpse"])).to_owned(),
    };
    let between = *g.weighted(&[(6, " "), (1, "  ")]);
    (scene, format!("shift{between}{name}"), seed)
}

/// All goes the same way in both servers, and each of these comes up.
#[test]
fn a_corpse_gives_the_same_shape_as_in_the_server() {
    let outcomes = [
        "nothing is meant",
        "nothing like that",
        "only called a corpse",
        "only a number like a corpse",
        "badly",
        "no such body",
        "too weak",
        "nothing left of it",
        "out of a corpse",
        "out of a sample",
        "out of the second one",
        "one that wears armor",
        "one that does not",
        "out of another shape",
        "nobody follows them",
        "they follow no longer",
        "what is upon them comes along",
        "with their things",
        "what lay in it is gone",
        "somebody fights them",
    ];
    let mut server = rig();
    // A crystal spider sheds light even while an apprentice tries in vain to become one.
    for (level, words) in [
        (8, "Person0 attempts to shift but is not powerful enough."),
        (50, "Person0 stops following you."),
    ] {
        let mut shifter = somebody();
        shifter.is_also(Class::Shifter, level);
        shifter.knows = vec![(Skill::Shift, 102)];
        shifter.follows = Some(1);
        let mut dark = in_a_field(vec![shifter, somebody()]);
        dark.is_dark = true;
        let mut crystal = Thing::new(At::OnTheFloor(Place::Here), SAMPLE);
        crystal.values = [0, 0, 66, OF_A_CORPSE];
        dark.things.push(crystal);
        let line = "shift apple";
        let (seen, _) = dark.server_reads(&mut server, line, 1);
        assert!(
            seen.events
                .iter()
                .any(|e| { matches!(e, Event::Reads { who: 1, text } if text.contains(words)) }),
            "{:?}",
            seen.events
        );
        assert_eq!(dark.ours_reads(line, 1), seen);
    }
    reaches(&outcomes, 3_000, scene, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        assert_eq!(scene.ours_reads(&line, seed), theirs, "{line}");

        let reads = |what: &str| {
            let mut events = theirs.events.iter();
            events
                .any(|event| matches!(event, Event::Reads { who: 0, text } if text.contains(what)))
        };
        for (outcome, text) in [
            ("nothing is meant", "What corpse do you wish"),
            ("nothing like that", "no corpse of that here"),
            ("badly", "lose your concentration"),
            ("no such body", "technical difficulty"),
            ("too weak", "not powerful enough"),
            ("nothing left of it", "cannot find enough material"),
        ] {
            cover(reads(text), outcome);
        }
        if reads("not a corpse") {
            let is_a_bag =
                line.contains("bag") && scene.things.iter().any(|thing| thing.values[2] == 1);
            cover(line.contains("corpse"), "only called a corpse");
            cover(is_a_bag, "only a number like a corpse");
        }
        let Some(built) = theirs.built.first() else {
            return;
        };
        let me = &scene.people[0];
        let new = i64::try_from(scene.people.len()).unwrap();
        let had = |number| scene.things.iter().any(|thing| thing.number == number);
        let is_left = |who: &Person| who.follows == Some(0);
        let of_mine = |thing: &Thing| matches!(thing.at, At::Worn(0, _) | At::Carried(0));
        let gone = scene.things.len() - theirs.things.len();
        let is_bare = (built.dice, built.sides, built.armor) == (1, 2, 100);
        for (outcome, is_so) in [
            ("out of a corpse", !line.contains("apple")),
            ("out of a sample", line.contains("apple") && had(SAMPLE)),
            ("out of the second one", line.contains("2.")),
            ("one that wears armor", is_bare),
            ("one that does not", !is_bare),
            ("out of another shape", matches!(me.body, Body::ShapeOf(_))),
            ("nobody follows them", scene.people.iter().any(is_left)),
            ("they follow no longer", me.follows.is_some()),
            (
                "what is upon them comes along",
                !theirs.people[scene.people.len()].effects.is_empty(),
            ),
            (
                "with their things",
                scene.things.iter().any(of_mine)
                    && theirs.things.iter().any(|thing| thing.at == [-1, new]),
            ),
            ("what lay in it is gone", gone > 1),
            (
                "somebody fights them",
                scene.people.iter().any(|who| who.fights == Some(0)),
            ),
        ] {
            cover(is_so, outcome);
        }
    });
}

/// Of two bags that lie there a thief grabs each by its number. It is the same hand for every observer.
#[test]
fn the_second_one_can_be_palmed() {
    let scenes = |g: &mut Source| {
        let (mut scene, _, seed) = scene(g);
        let mut thief = Person {
            body: Body::Player,
            classes: Classes::default(),
            abilities: [18; 5],
            knows: vec![(Skill::Palm, 100)],
            is_away: false,
            writes: false,
            is_god: false,
            is_lord: false,
            gold: 0,
            hit_points: 100,
            affected: AffectFlags::default(),
            position: Position::Standing,
            follows: None,
            rides: None,
            fights: None,
            falls: None,
            under: Vec::new(),
            grown: Vec::new(),
            ..scene.people.swap_remove(0)
        };
        thief.is_also(Class::Thief, 50);
        let bag = Thing::new(At::OnTheFloor(Place::Here), BAG);
        let watcher = |level, god| {
            let mut who = somebody();
            who.is_also(Class::Warrior, level);
            who.is_god = god;
            who
        };
        let mut other = watcher(60, false);
        other.abilities[2] = 4 + (seed % 15) as i8;
        scene.people = vec![
            thief,
            watcher(110, false),
            watcher(1, false),
            watcher(50, true),
            other,
        ];
        scene.things = vec![bag.clone(), bag];
        scene.is_dark = false;
        (scene, seed)
    };
    let mut server = rig();
    let outcomes = [
        "grabbed",
        "one sees it and one does not",
        "a god sees an equal",
        "the watcher sees it",
        "it escapes the watcher",
        "a pile remains a pile",
    ];
    reaches(&outcomes, 200, scenes, |(mut scene, seed)| {
        const CARRIED: [i64; 2] = [-1, 0];
        let mut grabs = |line: &str| {
            let (theirs, _) = scene.server_reads(&mut server, line, seed);
            assert_eq!(scene.ours_reads(line, seed), theirs, "{line}");
            let saw = |who| {
                theirs.events.iter().any(|event| matches!(event, Event::Reads { who: reader, text } if *reader == who && text.contains("trying to secretly grab")))
            };
            cover(saw(1) && !saw(2), "one sees it and one does not");
            cover(saw(3), "a god sees an equal");
            cover(saw(4), "the watcher sees it");
            cover(!saw(4), "it escapes the watcher");
            let things = theirs.things.iter().map(|thing| thing.at == CARRIED);
            things.collect::<Vec<_>>()
        };
        let [first, second] = ["palm bag", "palm 2.bag"].map(&mut grabs);
        assert_eq!((first, second), (vec![false, true], vec![true, false]));
        cover(true, "grabbed");

        let floor = At::OnTheFloor(Place::Here);
        let mut treasure = Thing::new(floor, ItemNumber(529));
        treasure.values[0] = 17;
        scene.things = vec![treasure, Thing::new(floor, ItemNumber(1801))];
        let (line, reply) = match seed % 4 {
            0 => ("palm", "Yes, but palm what?"),
            1 => ("palm the treasure", "You do not see that item here."),
            2 => ("palm chest", "You can't take that!"),
            _ => ("palm treasure", "You grab "),
        };
        let (theirs, _) = scene.server_reads(&mut server, line, seed);
        assert!(
            theirs
                .events
                .iter()
                .any(|event| matches!(event, Event::Reads {who: 0, text} if text.contains(reply)))
        );
        assert_eq!(scene.ours_reads(line, seed), theirs, "{line}");
        let pile = &theirs.things[0];
        let kept = pile.at == CARRIED && pile.values[0] == 17 && theirs.people[0].gold == 0;
        assert_eq!(kept, line == "palm treasure");
        cover(kept, "a pile remains a pile");
    });
}
