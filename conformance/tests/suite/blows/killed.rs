//! What comes of a killing, in the server and in `game::fight`: who gets what for it, who hears of it,
//! and what the killer takes from the dead.

use conformance::blow::{
    Body, Bond, Came, Flight, HUMAN, Ours, Setting, Step, Thing, Where, theirs,
};
use conformance::combat::Event;
use ephyra::Source;
use game::effects::race;
use game::fight::{Means, Strike};
use game::slot::Slot;
use game::world::code::ItemKind;
use game::world::flags::{ItemFlags, MonsterFlags, PlayerFlags, RoomFlags};

use super::death::{estate, gets_what_ends};
use super::round::beginning;
use super::server;
use super::whole::{
    dies_with, is_in_a_shape, no_flag_from_both, once, plain, played, setting, somebody_has_a_shape,
};
use crate::{cover, reaches};

/// Whoever kills, and whom.
type Two = (usize, usize);

/// Two players, and one kills the other, who has many things on. Most often somebody is where a
/// demon takes the corpse, and now and then the dead can lose nothing but their bow and its missile.
fn is_a_murder(g: &mut Source, setting: &mut Setting, (killer, dead): Two) {
    for who in [killer, dead] {
        let one = &mut setting.people[who];
        one.played.get_or_insert_with(|| played(g));
        one.race = HUMAN;
        // A program is for the death of a monster.
        one.habits.does = [Flight::Stays; 8];
    }
    if let Some(played) = &mut setting.people[dead].played {
        played.is_god = false;
    }
    let many = setting.people.len();
    if let Some(other) = (0..many).find(|who| ![killer, dead].contains(who))
        && !once(g, 3)
    {
        setting.people[other].at = Where::Morgue;
    }
    let is_archer = once(g, 5);
    if is_archer {
        setting.things.retain(|thing| thing.by != dead);
    }
    let mut free: Vec<Slot> = Slot::ALL.to_vec();
    free.retain(|slot| {
        let mut things = setting.things.iter();
        !things.any(|thing| thing.by == dead && thing.on == *slot)
    });
    for on in free {
        if !is_archer && once(g, 4) {
            continue;
        }
        let is_bow = [Slot::Wielded, Slot::Loaded].contains(&on);
        let flags = match is_archer {
            true if on == Slot::Loaded => ItemFlags::NODROP.0,
            true => 0,
            false => *g.pick(&[0, 0, 0, ItemFlags::NODROP.0]),
        };
        setting.things.push(Thing {
            by: dead,
            on,
            kind: ItemKind::Trash,
            values: [0; 4],
            weight: 1,
            flags: ItemFlags(flags),
            is_kept: if is_archer { !is_bow } else { once(g, 6) },
            falls: !is_bow && once(g, 6),
            rent: 0,
            effects: Vec::new(),
            comes_last: false,
        });
    }
}

/// One leaves a corpse, and two each a carcass, dust and remains.
const LEFT_BY: [i16; 7] = [
    HUMAN,
    race::SHERRINPIP,
    race::SHERRINPIP,
    race::UNDEAD,
    race::HEAVEN,
    race::GOLEM,
    race::ELEMENTAL,
];

/// A monster dies, of whatever race, and most often of a player who takes what it leaves.
fn is_a_hunt(g: &mut Source, setting: &mut Setting, (killer, dead): Two) {
    let prey = &mut setting.people[dead];
    prey.played = None;
    prey.race = *g.pick(&LEFT_BY);
    if !once(g, 8) {
        let hunter = &mut setting.people[killer];
        let played = hunter.played.get_or_insert_with(|| played(g));
        let looted = PlayerFlags::AUTOLOOT.with(PlayerFlags::AUTOGOLD);
        let looks_for = match g.int(0..7) {
            0..4 => PlayerFlags::AUTOLOOT,
            4..6 => PlayerFlags::AUTOGOLD,
            _ => PlayerFlags(0),
        };
        played.flags = played.flags.without(looted).with(looks_for);
    }
    if !once(g, 4) {
        for who in [killer, dead] {
            setting.people[who].habits.does = [Flight::Stays; 8];
        }
    }
}

/// A player takes all that is in what is left of a monster, or the gold.
fn is_a_good_hunt(g: &mut Source, setting: &mut Setting, (killer, dead): Two) {
    is_a_hunt(g, setting, (killer, dead));
    setting.flags = RoomFlags(0);
    let left_by = [
        (5, race::UNDEAD),
        (2, HUMAN),
        (2, race::SHERRINPIP),
        (2, race::GOLEM),
    ];
    setting.people[dead].race = *g.weighted(&left_by);
    let hunter = &mut setting.people[killer];
    let played = hunter.played.get_or_insert_with(|| played(g));
    let looted = PlayerFlags::AUTOLOOT.with(PlayerFlags::AUTOGOLD);
    let looks_for = *g.pick(&[PlayerFlags::AUTOLOOT, PlayerFlags::AUTOGOLD]);
    played.flags = played.flags.without(looted).with(looks_for);
    for who in [killer, dead] {
        setting.people[who].habits.does = [Flight::Stays; 8];
    }
}

/// One of two players is in another shape: it is that of a third one, if there is one. Whoever is in
/// the shape is alone, and so are all here. Gives back that third one and the body.
fn one_has_a_shape(
    g: &mut Source,
    setting: &mut Setting,
    (killer, dead): Two,
) -> Option<[usize; 2]> {
    let body = if once(g, 4) { killer } else { dead };
    for (who, one) in setting.people.iter_mut().enumerate() {
        (one.follows, one.rides) = (None, None);
        if who == body {
            one.played = None;
        } else {
            one.played.get_or_insert_with(|| played(g));
        }
    }
    let mut all = 0..setting.people.len();
    let own = all.find(|who| ![killer, dead].contains(who))?;
    Some([own, body])
}

/// Everybody but the dead is in the group of the killer, or a monster kills for its master.
fn are_together(g: &mut Source, setting: &mut Setting, (killer, dead): Two) {
    let leader = if dead == 0 { 1 } else { 0 };
    let is_pet = killer != leader && g.bool();
    for who in leader + 1..setting.people.len() {
        if who == dead {
            continue;
        }
        let one = &mut setting.people[who];
        one.follows = Some(leader);
        one.bond = Bond::Grouped;
        if is_pet && who == killer {
            one.bond = Bond::Charmed;
            one.played = None;
        }
    }
    if is_pet {
        setting.people[leader]
            .played
            .get_or_insert_with(|| played(g));
    }
}

fn killings(g: &mut Source) -> (Setting, Vec<Step>, Vec<u32>) {
    let mut setting = setting(g);
    let many = setting.people.len();
    let killer = g.index(many);
    let dead = (killer + g.int(1..many)) % many;
    let two = (killer, dead);
    setting.flags = *g.pick(&[
        RoomFlags(0),
        RoomFlags(0),
        RoomFlags(0),
        RoomFlags::NO_MAGIC,
        RoomFlags::ARENA,
    ]);
    setting.is_free_for_all = once(g, 5);
    setting.is_chaos_night = once(g, 8);
    for one in &mut setting.people {
        one.estate = estate(g);
        one.estate.hears_no_shouts = once(g, 5);
        one.habits.does = dies_with(g);
        gets_what_ends(g, one);
        if one.played.is_none() && once(g, 4) {
            one.flags = one.flags.with(MonsterFlags::SCAVENGER);
        }
        if let Some(played) = &mut one.played
            && g.bool()
        {
            played.flags = played.flags.with(PlayerFlags::AUTOLOOT);
        }
    }
    let kind = g.int(0..16);
    match kind {
        0..7 => is_a_murder(g, &mut setting, two),
        7..10 => is_a_hunt(g, &mut setting, two),
        10..14 => is_a_good_hunt(g, &mut setting, two),
        _ => (),
    }
    let mut shaped = None;
    if kind < 4 {
        shaped = one_has_a_shape(g, &mut setting, two);
    } else if once(g, 2) {
        are_together(g, &mut setting, two);
    }
    // Some who were monsters are players now.
    no_flag_from_both(&mut setting.people, &setting.things);
    if once(g, 6) {
        let one = &mut setting.people[killer];
        one.warrior = 1;
        one.estate.carried = vec![0; g.int(44..50)];
    }
    let victim = &mut setting.people[dead];
    plain(victim);
    victim.flags = MonsterFlags(victim.flags.0 & !MonsterFlags::IMMORTAL.0);
    victim.hit_points = g.int(1..=20);
    let is_far = once(g, 6);
    let one = &mut setting.people[killer];
    one.at = if is_far { Where::Near } else { Where::Here };
    one.position = rules::position::Position::Standing;
    one.hit_points = one.most_hit_points;
    one.rides = None;
    for one in &mut setting.people {
        one.rides = one.rides.filter(|mount| *mount != dead && *mount != killer);
    }

    let mut steps = beginning(g, &setting);
    steps.retain(|step| !matches!(step, Step::Holds(_)));
    let means = match g.int(0..3) {
        0 => Means::Suffering,
        _ => Means::Strike(*g.pick(&Strike::ALL)),
    };
    let blow = match is_far || g.bool() {
        true => Step::Shoots(killer, dead, 900, means),
        false => Step::Hurts(killer, dead, 900, means),
    };
    steps.extend([blow; 2]);
    match shaped {
        Some([own, body]) => {
            // They are where their shape is.
            setting.people[own].at = setting.people[body].at;
            is_in_a_shape(&mut setting, &mut steps, [own, body]);
        }
        None => {
            somebody_has_a_shape(g, &mut setting, &mut steps);
        }
    }
    let choices = (0..90).map(|_| g.int(0..100_000)).collect();
    (setting, steps, choices)
}

/// What comes of a killing and is not so in every other one: by a text of this kind.
const TEXTS: [(&str, &str, &str); 24] = [
    ("a lawful murder", "log_kill", "<Legal Player Kill>"),
    ("a murder", "log_kill", "<Illegal Player kill>"),
    ("a murder by a pet", "log_kill", "under the command of"),
    ("a monster boasts", "read", " brags, '"),
    ("everybody hears of it", "read", "   ### "),
    ("in red", "read", "\u{1b}[31m\n\r   ### "),
    ("somebody dies in an arena", "read", "rena"),
    ("a player takes something", "read", "'s dead corpse"),
    ("a thing is cursed", "read", "it must be CURSED!"),
    ("a missile is cursed", "read", "The missile is CURSED!"),
    ("somebody has their hands full", "read", "hands full."),
    ("one point", "read", "pkill point."),
    ("more points", "read", "pkill points."),
    ("somebody gets all of a corpse", "get", "all corpse"),
    ("somebody gets the gold", "get", "all.gold-coins corpse"),
    (
        "somebody gets the gold in dust",
        "get",
        "all.gold-coins dust",
    ),
    ("somebody gets all in dust", "get", "all dust"),
    ("somebody gets all of a carcass", "get", "all carcass"),
    ("somebody gets all in remains", "get", "all remains"),
    ("somebody learns", "read", "You get "),
    ("some of it is lost", "read", "You lost"),
    (
        "somebody learns with others",
        "read",
        "You get your share of",
    ),
    ("somebody has learned enough", "read", "You must go gain"),
    ("a demon takes a corpse", "read", "a demon arrives"),
];
const VANISHED: &str = "a monster vanishes as it dies";
const KILLER_LEFT: &str = "a program takes the killer out of the game";
const BETTER: &str = "somebody is better or worse for it";
const OUTLAW: &str = "somebody is an outlaw now";
const ABSOLVED: &str = "somebody has paid for what they did";
const TAKEN: &str = "somebody has a thing of the dead";
const TWO: &str = "a player takes two things";
const FALLS: &str = "a program lays it on the floor before they have it";
const COUNTS: &str = "a killing in another shape counts";
const COUNTED: &str = "somebody is killed in another shape, and it is counted";

/// What only shows in how all were before and are now.
fn sees(setting: &Setting, before: &[Option<Body>], came: &Came, (killer, dead): Two) {
    let has_a_shape = |who: usize| setting.people[who].shape_of.is_some();
    let now = &came.then.people;
    let died = came
        .events
        .iter()
        .any(|event| matches!(event, Event::Part(name, _) if name == "death1"));
    let is_buried = came
        .events
        .iter()
        .any(|event| matches!(event, Event::Part(name, _) if name == "left" || name == "make"));
    cover(died && now[dead].is_none() && !is_buried, VANISHED);
    let takes = |event: &Event| match event {
        Event::Told(_, _, read) => read.matches("You take ").count(),
        _ => 0,
    };
    cover(came.events.iter().map(takes).sum::<usize>() == 2, TWO);
    let is_fall = |event: &Event| matches!(event, Event::Part(name, _) if name == "falls");
    cover(came.events.iter().any(is_fall), FALLS);
    // Nothing is known of how they were if the blow is the first that anybody does.
    let was = |who: usize| before.get(who).and_then(Option::as_ref);
    let was_dead = was(dead);
    let was = was(killer);
    let is = now[killer].as_ref();
    cover(died && was.is_some() && is.is_none(), KILLER_LEFT);
    if let (Some(was), Some(is)) = (was, is) {
        cover(was.alignment != is.alignment, BETTER);
        cover(
            !was.deeds.has(PlayerFlags::PKILLER) && is.deeds.has(PlayerFlags::PKILLER),
            OUTLAW,
        );
        cover(is.carries > was.carries, TAKEN);
        cover(has_a_shape(killer) && is.kills[0] > was.kills[0], COUNTS);
    }
    if let (Some(was), Some(is)) = (was_dead, &now[dead]) {
        cover(was.deeds != is.deeds, ABSOLVED);
    }
    let own = setting.people[dead].shape_of;
    let own = own.and_then(|own| now[own].as_ref());
    cover(own.is_some_and(|own| own.kills[1] > 0), COUNTED);
}

#[test]
fn whoever_kills_gets_what_they_get_in_the_server() {
    let texts = TEXTS.map(|(outcome, ..)| outcome);
    let seen = [
        VANISHED,
        KILLER_LEFT,
        BETTER,
        OUTLAW,
        ABSOLVED,
        TAKEN,
        TWO,
        FALLS,
        COUNTS,
        COUNTED,
    ];
    let outcomes: Vec<_> = texts.into_iter().chain(seen).collect();
    let mut server = server();
    let (mut all, mut killed) = (0, 0);
    reaches(&outcomes, 400, killings, |(setting, steps, choices)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &choices);
        let mut before: Vec<Option<Body>> = Vec::new();
        for step in steps {
            let is_there = |who: usize| before.get(who).is_none_or(Option::is_some);
            let two = match step {
                Step::Hurts(killer, dead, ..) | Step::Shoots(killer, dead, ..) => {
                    if !is_there(killer) || !is_there(dead) {
                        continue;
                    }
                    Some((killer, dead))
                }
                _ => None,
            };
            let theirs = theirs(&mut server, step, |_| None);
            let came = ours.does(step);
            assert_eq!(came, theirs, "{step:?}\nin {setting:#?}");
            if let Some(two) = two {
                all += 1;
                for (outcome, how, text) in TEXTS {
                    let is_in = |event: &Event| matches!(event, Event::Told(is, _, read) if is == how && read.contains(text));
                    cover(came.events.iter().any(is_in), outcome);
                }
                killed += usize::from(
                    came.events
                        .iter()
                        .any(|event| matches!(event, Event::Part(name, _) if name == "death1")),
                );
                sees(&setting, &before, &came, two);
            }
            before.clone_from(&came.then.people);
        }
    });
    println!("{all} blows, {killed} deaths");
    assert!(killed * 3 > all, "{killed} of {all}");
}
