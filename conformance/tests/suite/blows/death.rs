//! What comes of a death, from the program of the zone to the way out, in the server and in
//! `game::fight`.

use conformance::blow::{
    Body, Came, Estate, Lying, Ours, Person, Setting, Step, Verdict, Where, theirs,
};
use conformance::combat::Event;
use ephyra::Source;
use game::effects::change::Change;
use game::effects::race;
use game::skills::Skill;
use game::world::flags::{AffectFlags, DoorFlags, ItemFlags, MoreAffectFlags, RoomFlags};
use game::world::number::Direction;

use super::round::beginning;
use super::server;
use super::whole::{Mark, once, setting, somebody_has_a_shape};
use crate::{cover, reaches};

/// Some of what a death ends, with the flag that it gives.
const ENDS: [(Skill, AffectFlags); 14] = [
    (Skill::Sanctuary, AffectFlags::SANCTUARY),
    (Skill::FireShield, AffectFlags::FIRESHIELD),
    (Skill::Invisibility, AffectFlags::INVISIBLE),
    (Skill::Blindness, AffectFlags::BLIND),
    (Skill::Paralyze, AffectFlags::PARALYSIS),
    (Skill::Poison, AffectFlags::POISON),
    (Skill::Sleep, AffectFlags::SLEEP),
    (Skill::Fly, AffectFlags::FLYING),
    (Skill::Bless, AffectFlags(0)),
    (Skill::Armor, AffectFlags(0)),
    (Skill::Curse, AffectFlags(0)),
    (Skill::Web, AffectFlags(0)),
    (Skill::Weakness, AffectFlags(0)),
    (Skill::StoneSkin, AffectFlags(0)),
];

/// With a corpse of their own.
const RACES: [i16; 5] = [
    race::UNDEAD,
    race::HEAVEN,
    race::SHERRINPIP,
    race::GOLEM,
    race::ELEMENTAL,
];

pub(super) fn estate(g: &mut Source) -> Estate {
    // From a save it can be any number.
    let condition = |g: &mut Source| match once(g, 8) {
        true => g.int(-128..=127),
        false => *g.pick(&[-1, 0, 7, 24]),
    };
    Estate {
        gold: *g.pick(&[0, 1, 700]),
        in_bank: *g.pick(&[0, 30]),
        experience: *g.pick(&[0, 1, 5_000, 90_000_000, 999_999_999]),
        weight: g.int(1..=255),
        conditions: [condition(g), condition(g), condition(g)],
        carried: (0..g.int(0..4))
            .map(|_| *g.pick(&[-1, 0, 5, 40_000]))
            .collect(),
        is_packed: once(g, 2),
        spares: once(g, 12),
        sees_to: *g.pick(&[
            Verdict::Taken,
            Verdict::Done,
            Verdict::Nothing,
            Verdict::Nothing,
            Verdict::Nothing,
        ]),
        alignment: *g.pick(&[-1000, -600, 0, 0, 600, 1000]),
        is_unsaved: once(g, 5),
        hears_no_shouts: false,
    }
}

pub(super) fn gets_what_ends(g: &mut Source, one: &mut Person) {
    if one.played.is_none() && once(g, 3) {
        one.race = *g.pick(&RACES);
    }
    one.warrior = *g.pick(&[1, 2, 30, 60, 90, 91, 125, 126]);
    for _ in 0..g.int(0..4) {
        let (of, flag) = *g.pick(&ENDS);
        // One spell of a kind at a time, and nothing that they have by birth: see `setting`.
        if one.under.iter().any(|(other, _)| *other == of) || one.own.affected.has(flag) {
            continue;
        }
        let flags = flag.0.cast_signed();
        one.under.push((
            of,
            Change {
                on: 0,
                by: 0,
                flags,
            },
        ));
    }
    if once(g, 4) {
        one.own.more = one.own.more.with(MoreAffectFlags::HASTE);
    }
}

/// Somebody has died among others, and now and then another one after them, or the same one again.
fn deaths(g: &mut Source) -> (Setting, Vec<Step>, Vec<u32>) {
    let mut setting = setting(g);
    let flags = [
        RoomFlags(0),
        RoomFlags(0),
        RoomFlags::NO_MAGIC,
        RoomFlags::ARENA,
    ];
    setting.flags = *g.pick(&flags);
    setting.is_free_for_all = once(g, 3);
    setting.is_chaos_night = once(g, 4);
    for way in Direction::ALL {
        if once(g, 3) {
            let closed = DoorFlags::ISDOOR.with(DoorFlags::CLOSED);
            let flags = *g.pick(&[DoorFlags(0), DoorFlags::ISDOOR, closed]);
            let to = *g.pick(&[Where::Near, Where::Near, Where::Here, Where::Temple]);
            setting.exits.push((way, to, flags));
        }
    }
    let many = setting.people.len();
    for one in &mut setting.people {
        one.estate = estate(g);
        gets_what_ends(g, one);
        if once(g, 5) {
            one.at = *g.pick(&[Where::Near, Where::Morgue, Where::Temple]);
        }
    }
    for thing in &mut setting.things {
        thing.rent = *g.pick(&[-1, 0, 5, 700]);
        if once(g, 3) {
            thing.flags = thing.flags.with(ItemFlags::RARE);
        }
    }
    let mut steps = beginning(g, &setting);
    steps.retain(|step| !matches!(step, Step::Holds(_)));
    for _ in 0..g.int(1..=2) {
        let who = g.index(many);
        steps.push(match once(g, 6) {
            true => Step::IsTrapped(who),
            false => Step::Dies {
                who,
                hit_points: g.int(-40..=-11),
                is_murdered: once(g, 3),
            },
        });
    }
    if let Some(shaped) = somebody_has_a_shape(g, &mut setting, &mut steps) {
        // A player who waits still does so when the shape is gone.
        setting.people[shaped[0]].habits.held_back = *g.pick(&[0, 7]);
        if once(g, 3) {
            for who in shaped {
                setting.people[who].at = Where::Field;
            }
        }
    }
    let choices = (0..60).map(|_| g.int(0..100_000)).collect();
    (setting, steps, choices)
}

/// What comes of a death and is not so in every other one.
const OUTCOMES: [(&str, Mark); 11] = [
    ("a program of the zone is asked", Mark::Part("zone_death")),
    ("somebody dies in an arena", Mark::Part("arena")),
    (
        "somebody wakes up in the temple",
        Mark::Text("A man in black appears"),
    ),
    ("a demon is seen", Mark::Text("a demon arrives")),
    ("a head falls", Mark::Text("head is severed")),
    (
        "somebody hears it next door",
        // Six of the thirteen cries.
        Mark::Text("Your blood freezes as someone dies!"),
    ),
    (
        "nobody can write their file",
        Mark::Text("!!!SAVE FAILED!!!"),
    ),
    ("somebody leaves the game", Mark::Part("left")),
    ("a glow fades", Mark::Text("The white glow around")),
    ("a player is laid out", Mark::Part("corpse_saved")),
    (
        "somebody is followed no more",
        Mark::Text("stops following you"),
    ),
];

const DUST: &str = "somebody is dust";
const CARCASS: &str = "somebody leaves a carcass";
const REMAINS: &str = "somebody leaves remains";
const GOLD: &str = "there is gold in a corpse";
const FULL: &str = "there are things in a corpse";
const LEFT_OUT: &str = "a thing that nobody can keep is not in the corpse";
const PACKED: &str = "what nobody can keep stays in a bag, and is in the corpse";
const DEAR: &str = "a corpse costs something in the morgue";
const LEFT_BY_SCRIPT: &str = "the one who died is gone without the usual departure";
const HELPED: &str = "a program sees to somebody";
const DECLINED: &str = "somebody an arena declines looks around at the portal";
const TAKEN: &str = "a program takes somebody out of the game who has died in an arena";
const RESTORED: &str = "somebody stays in a night of chaos, with all their strength";
const AGAIN: &str = "somebody dies twice";
const PAID: &str = "somebody pays for their death";
const SHAPE: &str = "somebody dies in another shape";
const GOES_ON: &str = "a shape goes on after a death";
const TRAPPED: &str = "a room kills somebody";
const WITH_THE_MOUNT: &str = "a room kills somebody who came on a mount";

fn lie(came: &Came) -> impl Iterator<Item = &Lying> {
    came.then.lies.iter().flat_map(|(_, all)| all)
}

fn note(setting: &Setting, who: usize, came: &Came) {
    for (outcome, mark) in &OUTCOMES {
        cover(mark.is_in(&came.events), *outcome);
    }
    let is_called = |name: &str| lie(came).any(|lies| lies.names[0].starts_with(name));
    cover(is_called("dust pile"), DUST);
    cover(is_called("carcass "), CARCASS);
    cover(is_called("remains "), REMAINS);
    let holds = |what: &dyn Fn(&Lying) -> bool| lie(came).any(|lies| lies.within.iter().any(what));
    let is_thing = |lies: &Lying| lies.names[0].starts_with("thing");
    cover(holds(&|lies| !is_thing(lies)), GOLD);
    cover(holds(&is_thing), FULL);
    let is_packed = |bag: &Lying| bag.within.iter().any(|lies| lies.rent < 0);
    cover(holds(&|lies| is_thing(lies) && is_packed(lies)), PACKED);
    cover(
        lie(came).any(|lies| is_thing(lies) && lies.rent < 0),
        LEFT_OUT,
    );
    // `PC_CORPSE`, and a tenth of what a day there costs.
    let is_dear = |lies: &Lying| lies.values[2] == 2 && lies.values[3] > 1;
    cover(lie(came).any(is_dear), DEAR);
    let is_there = came.then.people[who].is_some();
    let died = &setting.people[who];
    let is_mortal = (2..=125).contains(&died.warrior.max(died.thief));
    let has_paid = died.played.is_some() && is_mortal && !is_there;
    cover(has_paid, PAID);
    let is_out = !is_there && !Mark::Part("left").is_in(&came.events);
    cover(is_out, LEFT_BY_SCRIPT);
    // The program may concern a player who has just left the shape that died.
    // Read whom it was actually asked about and what became of that body.
    let asked = came.events.iter().find_map(|event| match event {
        Event::Part(name, about) if name == "arena" => Some(usize::try_from(about[0]).unwrap()),
        _ => None,
    });
    let answer = asked.map(|body| {
        let answer = setting.people[body].estate.sees_to;
        let survives = came.then.people[body].is_some();
        let looks = came.events.iter().any(|event| {
            matches!(event, Event::Part(name, about) if name == "look" && about[0] == body as i64)
        });
        assert_eq!(survives, answer != Verdict::Taken);
        assert_eq!(looks, answer == Verdict::Nothing);
        answer
    });
    cover(answer == Some(Verdict::Nothing), DECLINED);
    cover(answer == Some(Verdict::Done), HELPED);
    cover(answer == Some(Verdict::Taken), TAKEN);
    let is_restored = setting.is_chaos_night && Mark::Text("SAVE FAILED").is_in(&came.events);
    cover(is_restored, RESTORED);
    let has_a_shape = setting.people[who].shape_of.is_some();
    let goes_on = has_a_shape && is_there;
    cover(has_a_shape && !goes_on, SHAPE);
    cover(goes_on, GOES_ON);
}

#[test]
fn whoever_dies_leaves_all_as_in_the_server() {
    let mut outcomes = OUTCOMES.map(|(outcome, _)| outcome).to_vec();
    outcomes.extend([
        DUST,
        CARCASS,
        REMAINS,
        GOLD,
        FULL,
        LEFT_OUT,
        PACKED,
        DEAR,
        LEFT_BY_SCRIPT,
        DECLINED,
        HELPED,
        TAKEN,
        RESTORED,
        AGAIN,
        PAID,
        SHAPE,
        GOES_ON,
        TRAPPED,
        WITH_THE_MOUNT,
    ]);
    let mut server = server();
    // Of all deaths, those of somebody who is gone.
    let (mut all, mut of_the_gone) = (0, 0);
    reaches(&outcomes, 400, deaths, |(setting, steps, choices)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &choices);
        let mut has_died = vec![false; setting.people.len()];
        let mut is_gone = has_died.clone();
        let everybody = 0..setting.people.len();
        let mut mounts: Vec<_> = everybody.map(|who| setting.mount_of(who)).collect();
        for step in steps {
            if let Step::Dies { who, .. } | Step::IsTrapped(who) = step {
                all += 1;
                if is_gone[who] {
                    of_the_gone += 1;
                    continue;
                }
                cover(has_died[who], AGAIN);
                has_died[who] = true;
            }
            let theirs = theirs(&mut server, step, |_| None);
            let came = ours.does(step);
            assert_eq!(came, theirs, "{step:?}\nin {setting:#?}");
            match step {
                Step::Dies { who, .. } => note(&setting, who, &came),
                Step::IsTrapped(who) => {
                    cover(true, TRAPPED);
                    cover(mounts[who].is_some(), WITH_THE_MOUNT);
                }
                _ => {}
            }
            let people = &came.then.people;
            is_gone = people.iter().map(Option::is_none).collect();
            let mount = |one: &Option<Body>| one.as_ref().and_then(|one| one.mount);
            mounts = people.iter().map(mount).collect();
        }
    });
    println!("{all} deaths, {of_the_gone} of the gone");
    assert!(of_the_gone * 3 < all, "{of_the_gone} of {all}");
}
