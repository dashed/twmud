//! What an effect or a worn item changes of a character, in the server's own functions
//! (`drive/effects.c`) and in `game::effects`, while it is there and when it is gone again.
//!
//! What a login and a save make of all 256 places and of amounts beyond the ends of the numbers is
//! for the tests of the saves.

use std::collections::BTreeSet;

use conformance::effects::{Server, State};
use conformance::repo;
use conformance::world::files;
use ephyra::gens;
use game::effects::change::{Change, Flags, On};
use game::effects::numbers::{Numbers, skill};
use game::world::flags::WearFlags;
use game::world::template::{self, ItemTemplate};
use rules::abilities::{CutAbilities, Limit};

use super::steps::program;
use crate::{cover, reaches};

/// `MAX_SKILLS` in spells.h.
const SKILLS: usize = 490;

/// What is seen of a character with these own numbers and flags, who has learned every skill so well,
/// and whom all of this changes.
fn expect(own: &State, learned: u8, changes: &[Change]) -> (Numbers, Flags, Vec<(usize, u8)>) {
    let flags = own.as_flags().with_all(changes);
    let learned = (0..SKILLS).map(|number| (number, skill(number, learned, changes)));
    let learned = learned.filter(|(_, learned)| *learned != 0).collect();
    (own.as_numbers().changed(changes), flags, learned)
}

fn seen(state: &State) -> (Numbers, Flags, Vec<(usize, u8)>) {
    (state.as_numbers(), state.as_flags(), state.skills.clone())
}

fn wear(place: usize, changes: &[Change]) -> String {
    let each = changes.iter().map(|c| format!(" {} {}", c.on, c.by));
    format!("wear {place} 11 0 1{}", each.collect::<String>())
}

fn cast(change: Change) -> String {
    let Change { on, by, flags } = change;
    format!("effect 1 5 {by} {on} {flags} 0 0 0 0")
}

/// Each place that an effect or an item can name changes the same, and nothing is left of it.
#[test]
fn each_place_is_that_of_the_original() {
    let mut server = Server::new(program());
    server.ask("player 58");
    server.ask("set strength 18");
    server.ask("set more 40");
    let own = server.ask("set skilled 30");
    let mut changing = 0;
    for on in i8::MIN..=i8::MAX {
        let worn = Change {
            on,
            by: 5,
            flags: 0,
        };
        // Some of its flags are those of the race.
        let effect = Change {
            flags: 0x4801,
            ..worn
        };
        let after = server.ask(&wear(5, &[worn]));
        assert_eq!(seen(&after), expect(&own, 30, &[worn]), "worn, {on}");
        assert_eq!(seen(&server.ask("take 5")), seen(&own), "taken off, {on}");
        changing += usize::from(seen(&after) != seen(&own));
        let after = server.ask(&cast(effect));
        assert_eq!(seen(&after), expect(&own, 30, &[effect]), "cast, {on}");
        assert_eq!(seen(&server.ask("end 0")), seen(&own), "ended, {on}");
    }
    // All of `APPLY_*` but the 9 that do nothing here, and 66, which the server does not know.
    assert_eq!(changing, 66);
}

/// Puts on or casts something, or takes off or ends the one with this number. By 0 nothing would
/// change: they begin to know skills then, with all of it upon them.
type Step = (bool, i64, i64, i64);

/// In whatever order several things come and go, only those that are there now count. That is so for a
/// skill, too, when they take more than was learned, or give more than a number of 8 bits holds: before
/// patch 0251 whoever had learned nothing and wore something that makes them worse by 10 percent could
/// do it to 246 percent.
#[test]
fn only_what_is_there_counts() {
    let step = (
        gens::bool(),
        gens::int(-20i64..=78),
        gens::int(-12i64..=12),
        gens::int(0i64..=11),
    );
    let steps = gens::vec(step).len(4..=24);
    let strengths = (gens::int(3i64..=30), gens::bool());
    let learned = gens::int(0u8..=100);
    let mut server = Server::new(program());
    reaches(
        &[
            "through 18",
            "two on one place",
            "a flag of the race",
            "a skill below nothing",
            "a skill above all",
            "skills come later",
        ],
        150,
        (strengths, learned, steps),
        |((strength, monster), learned, steps): ((i64, bool), u8, Vec<Step>)| {
            // By ones up to 18, ten steps, and by ones again. A monster has none of the steps.
            let (points, percent) = match strength {
                _ if monster => (strength.min(25), 0),
                ..=18 => (strength, 0),
                19..=28 => (18, (strength - 18) * 10),
                _ => (strength - 10, 100),
            };
            server.ask("player 58");
            server.ask(&format!("set strength {points}"));
            server.ask(&format!("set skilled {learned}"));
            let own = server.ask(&format!("set more {percent}"));
            let mut worn: Vec<Option<Change>> = vec![None; 12];
            let mut cast_on: Vec<Change> = Vec::new();
            for (item, on, by, which) in steps {
                let which = which as usize;
                // Often the strength, which goes up and down by steps of its own.
                let on = on.max(1);
                let on = on as i8;
                let of_a_skill = matches!(On::of(on), On::Skill(_));
                let change = Change {
                    on,
                    by: if of_a_skill { by * 25 } else { by },
                    flags: if item { 0 } else { 1 << which },
                };
                let state = if by == 0 {
                    cover(!worn.iter().all(Option::is_none), "skills come later");
                    server.ask(&format!("set skilled {learned}"))
                } else if item {
                    let there = worn[which].take();
                    match there {
                        Some(_) => server.ask(&format!("take {which}")),
                        None => {
                            worn[which] = Some(change);
                            server.ask(&wear(which, &[change]))
                        }
                    }
                } else if which.is_multiple_of(3) && !cast_on.is_empty() {
                    let which = which % cast_on.len();
                    cast_on.remove(which);
                    server.ask(&format!("end {which}"))
                } else {
                    cast_on.insert(0, change);
                    server.ask(&cast(change))
                };
                let all = cast_on.iter().chain(worn.iter().flatten());
                let all: Vec<Change> = all.copied().collect();
                let expected = expect(&own, learned, &all);
                assert_eq!(seen(&state), expected);

                let (before, now) = (own.as_numbers().strength, expected.0.strength);
                cover((before.points < 18) != (now.points < 18), "through 18");
                let mut places: Vec<i8> = all.iter().map(|change| change.on).collect();
                places.sort();
                cover(
                    places.windows(2).any(|two| two[0] == two[1]),
                    "two on one place",
                );
                cover(
                    all.iter().any(|c| c.flags & 0x800 != 0),
                    "a flag of the race",
                );
                let sums = all
                    .iter()
                    .filter(|of| matches!(On::of(of.on), On::Skill(_)));
                let sums = sums.map(|of| {
                    let same = all.iter().filter(|other| other.on == of.on);
                    i64::from(learned) + same.map(|change| change.by).sum::<i64>()
                });
                for sum in sums {
                    cover(sum < 0, "a skill below nothing");
                    cover(sum > 255, "a skill above all");
                }
            }
        },
    );
}

/// Whoever takes a ring of another guild off is in their own again, also if a god has put them into
/// another one since the first time.
#[test]
fn the_own_guild_is_kept() {
    let mut server = Server::new(program());
    server.ask("player 0");
    let ring = Change {
        on: 44,
        by: 1,
        flags: 0,
    };
    let mut after = Vec::new();
    for guild in [5, 7] {
        let own = server.ask(&format!("set guild {guild}")).as_numbers();
        let worn = server.ask(&wear(1, &[ring])).as_numbers();
        assert_eq!((worn, worn.guild), (own.changed(&[ring]), 1));
        after.push(server.ask("take 1").as_numbers().guild);
        assert_eq!(own.changed(&[]).guild, guild);
    }
    assert_eq!(after, [5, 7]);
}

/// Each place of `drive/effects.c` where something is worn, by the flag that an item needs for it.
const PLACES: [WearFlags; 18] = [
    WearFlags::WEAR_LIGHT,
    WearFlags::WEAR_FINGER,
    WearFlags::WEAR_FINGER,
    WearFlags::WEAR_NECK,
    WearFlags::WEAR_NECK,
    WearFlags::WEAR_BODY,
    WearFlags::WEAR_HEAD,
    WearFlags::WEAR_LEGS,
    WearFlags::WEAR_FEET,
    WearFlags::WEAR_HANDS,
    WearFlags::WEAR_ARMS,
    WearFlags::WEAR_SHIELD,
    WearFlags::WEAR_ABOUT,
    WearFlags::WEAR_WAISTE,
    WearFlags::WEAR_WRIST,
    WearFlags::WEAR_WRIST,
    WearFlags::WIELD,
    WearFlags::HOLD,
];

/// What this item changes.
fn changes_of(item: &ItemTemplate) -> Vec<Change> {
    let change = |effect: &template::Effect| Change {
        on: effect.on as i8,
        by: effect.by,
        flags: 0,
    };
    item.effects.iter().map(change).collect()
}

/// By how much these change what is at this place.
fn all_by(on: i8, changes: &[Change]) -> i64 {
    let there = changes.iter().filter(|change| change.on == on);
    there.map(|change| change.by).sum()
}

/// What makes somebody better at something never makes them worse, and the other way round, with all
/// things that the game has: each by itself, and in each place the one that changes this most. Before
/// patch 0251 a splintmail that hinders whoever hides made all of them hide who had never learned it,
/// and a dagger for backstabbing made those worse who could do it. The strongest of all were the
/// weakest, with a spell of strength upon them, too.
#[test]
fn what_makes_better_never_makes_worse() {
    let mut server = Server::new(program());
    let loaded = template::load(&files(&repo().join("lib"))).unwrap_or_else(|e| panic!("{e}"));
    let items: Vec<_> = loaded.definitions.items.iter().collect();
    // What `spell_strength` gives at the highest level.
    let spell = Change {
        on: 1,
        by: 10,
        flags: 0,
    };
    let abilities = |numbers: &Numbers| {
        let cut = CutAbilities::of(numbers, Limit::GodOrMonster);
        [
            (1, cut.strength()),
            (2, cut.dexterity()),
            (3, cut.intelligence()),
            (4, cut.wisdom()),
            (5, cut.constitution()),
            (50, cut.charisma()),
        ]
    };
    let mut turned = BTreeSet::new();
    for learned in [0, 5, 95] {
        server.ask("player 0");
        server.ask("set strength 18");
        server.ask("set more 0");
        let own = server.ask(&format!("set skilled {learned}"));
        let mut wears = |on: i8, sets: &[(usize, Vec<Change>)], cast_too: bool| {
            let mut state = own.clone();
            for (place, changes) in sets {
                state = server.ask(&wear(*place, changes));
            }
            if cast_too {
                state = server.ask(&cast(spell));
            }
            let mut all: Vec<Change> = sets.iter().flat_map(|(_, all)| all.clone()).collect();
            all.extend(cast_too.then_some(spell));
            assert_eq!(seen(&state), expect(&own, learned, &all), "{on}: {sets:?}");
            let by = all_by(on, &all);
            let (before, after): (u8, u8) = match On::of(on) {
                On::Skill(number) => {
                    let at = |state: &State| {
                        let there = state.skills.iter().find(|(skill, _)| *skill == number);
                        there.map_or(0, |(_, learned)| *learned)
                    };
                    if !(0..=255).contains(&(i64::from(learned) + by)) {
                        turned.insert(on);
                    }
                    (at(&own), at(&state))
                }
                _ => {
                    let of = |state: &State| {
                        let all = abilities(&state.as_numbers());
                        all.into_iter().find(|(which, _)| *which == on).unwrap().1
                    };
                    (of(&own), of(&state))
                }
            };
            let is_right = if by < 0 {
                after <= before
            } else {
                after >= before
            };
            assert!(is_right, "{on} by {by}: from {before} to {after}, {sets:?}");
            if cast_too {
                server.ask("end 0");
            }
            for (place, _) in sets {
                state = server.ask(&format!("take {place}"));
            }
            assert_eq!(seen(&state), seen(&own), "{on}: all is off again");
        };

        let skills = (i8::MIN..=i8::MAX).filter(|on| matches!(On::of(*on), On::Skill(_)));
        for on in skills.chain([1, 2, 3, 4, 5, 50]) {
            let there: Vec<_> = items
                .iter()
                .filter(|item| all_by(on, &changes_of(item)) != 0)
                .collect();
            for item in &there {
                wears(on, &[(17, changes_of(item))], false);
            }
            for sign in [1, -1] {
                let best = |(place, flag): (usize, &WearFlags)| {
                    let fits = there.iter().filter(|item| item.wear.has(*flag));
                    let by = |item: &&&&ItemTemplate| sign * all_by(on, &changes_of(item));
                    let most = fits.filter(|item| by(item) > 0).max_by_key(by);
                    most.map(|item| (place, changes_of(item)))
                };
                let set: Vec<_> = PLACES.iter().enumerate().filter_map(best).collect();
                wears(on, &set, on == 1 && sign == 1);
            }
        }
    }
    // Backstab, sneak, hide, bash and steal are among them.
    assert!(
        [32, 34, 35, 36, 38].iter().all(|on| turned.contains(on)),
        "{turned:?}"
    );
}
