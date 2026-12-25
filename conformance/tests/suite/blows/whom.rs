//! Whom a monster picks in a room full of people, in the server and in `game::monsters::prey` and
//! `game::fight`.

use conformance::blow::{Bond, Ours, Person, Pick, Setting, Step, theirs};
use ephyra::Source;
use game::class::Class;
use game::effects::change::Change;
use game::skills::Skill;
use game::world::flags::{AffectFlags, MonsterFlags, PlayerFlags, RoomFlags};
use rules::position::Position;

use super::server;
use super::whole::{once, plain, setting};
use crate::{cover, reaches};

const CLASSES: [Class; 11] = [
    Class::Mage,
    Class::Cleric,
    Class::Paladin,
    Class::Druid,
    Class::Psionicist,
    Class::Ranger,
    Class::Shifter,
    Class::Monk,
    Class::Bard,
    Class::Mage,
    Class::Cleric,
];

/// `APPLY_INT`
const INTELLIGENCE: i8 = 3;

/// What makes a monster want somebody more or less, or not at all.
fn gets_looks(g: &mut Source, one: &mut Person, who: usize) {
    plain(one);
    one.race = g.int(0..=2);
    one.thief = 0;
    let wits = Change {
        on: INTELLIGENCE,
        by: g.int(-14..=12),
        flags: 0,
    };
    one.under.push((Skill::Haste, wits));
    if once(g, 6) {
        one.position = Position::Sleeping;
    }
    for flag in [
        AffectFlags::SNEAK,
        AffectFlags::INVISIBLE,
        AffectFlags::PARALYSIS,
    ] {
        if once(g, 10) {
            one.own.affected = one.own.affected.with(flag);
        }
    }
    if let Some(played) = &mut one.played {
        played.is_god = once(g, 12);
        for (flag, times) in [(PlayerFlags::AGGR, 8), (PlayerFlags::NOHASSLE, 10)] {
            if once(g, times) {
                played.flags = played.flags.with(flag);
            }
        }
        if g.bool() {
            one.thief = 5;
        }
        for _ in 0..g.int(0..3) {
            one.others.push((*g.pick(&CLASSES), 5));
        }
        if who > 0 && once(g, 5) {
            one.follows = Some(0);
            one.bond = Bond::Grouped;
        }
        return;
    }
    one.flags = MonsterFlags(0);
    for (flag, times) in [
        (MonsterFlags::AGGRESSIVE, 2),
        (MonsterFlags::META_AGG, 2),
        (MonsterFlags::WIMPY, 3),
        (MonsterFlags::ANNOYING, 10),
        (MonsterFlags::LIQUID, 10),
    ] {
        if once(g, times) {
            one.flags = one.flags.with(flag);
        }
    }
    if who > 0 && once(g, 3) {
        one.follows = Some(0);
        one.bond = *g.pick(&[Bond::Grouped, Bond::Charmed, Bond::Follows, Bond::Follows]);
    }
}

const NOBODY: [&str; 3] = [
    "an aggressive monster finds nobody",
    "one that is against all finds nobody",
    "nobody attacks somebody",
];
const SOMEBODY: [&str; 3] = [
    "an aggressive monster finds somebody",
    "one that is against all finds somebody",
    "somebody has attackers",
];
const FIGHTS: &str = "whoever is asked fights already";
const FOLLOWS: &str = "somebody would attack whom they follow";

/// Whom one would pick who does not follow anybody.
fn picks_alone(setting: &Setting, steps: &[Step], who: usize, pick: Pick) -> Option<usize> {
    let mut setting = setting.clone();
    setting.people[who].follows = None;
    let mut ours = Ours::new(&setting);
    for step in steps {
        ours.does(*step);
    }
    ours.picks(who, pick)
}

#[test]
fn a_monster_picks_the_same_one_as_in_the_server() {
    let mut outcomes = [NOBODY, SOMEBODY].concat();
    outcomes.extend([FIGHTS, FOLLOWS]);
    let rooms = |g: &mut Source| {
        let mut setting: Setting = setting(g);
        setting.flags = RoomFlags(0);
        setting.things.clear();
        let some = setting.people.clone();
        let more = g.index(some.len() + 1);
        setting.people.extend(some.into_iter().take(more));
        for (who, one) in setting.people.iter_mut().enumerate() {
            gets_looks(g, one, who);
        }
        let many = setting.people.len();
        // The first is asked, and often attacked.
        let mut steps = Vec::new();
        for who in 1..many {
            if g.bool() {
                let whom = if g.bool() {
                    0
                } else {
                    (who + g.int(1..many)) % many
                };
                steps.push(Step::Begins(who, whom));
            }
        }
        if once(g, 6) {
            steps.push(Step::Begins(0, 1));
        }
        (setting, steps)
    };
    let mut server = server();
    reaches(&outcomes, 400, rooms, |(setting, steps)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[]);
        let attacks: Vec<usize> = (steps.iter())
            .filter_map(|step| match step {
                Step::Begins(who, _) => Some(*who),
                _ => None,
            })
            .collect();
        for step in &steps {
            assert_eq!(
                ours.does(*step),
                theirs(&mut server, *step, |_| None),
                "{step:?}"
            );
        }
        for (which, pick) in Pick::ALL.into_iter().enumerate() {
            for (who, one) in setting.people.iter().enumerate() {
                // The server asks this only for a monster that attacks by itself.
                if !pick.is_for(one) {
                    continue;
                }
                let theirs = server.does(format_args!("pick {who} {which}"));
                let theirs = usize::try_from(theirs.answer).ok();
                let ours = ours.picks(who, pick);
                assert_eq!(ours, theirs, "{pick:?} of {who} in {setting:#?}");
                let fights = ours.is_some() && which < 2 && attacks.contains(&who);
                cover(fights, FIGHTS);
                cover(!fights && ours.is_some(), SOMEBODY[which]);
                cover(ours.is_none(), NOBODY[which]);
                if which < 2 && !fights && one.bond == Bond::Follows && one.follows.is_some() {
                    let alone = picks_alone(&setting, &steps, who, pick);
                    cover(alone.is_some() && alone == one.follows, FOLLOWS);
                }
            }
        }
    });
}
