//! What an effect or a worn item changes of a character, in the server's own functions
//! (`drive/effects.c`) and in `game::effects`, while it is there and when it is gone again.
//!
//! What a login and a save make of all 256 places and of amounts beyond the ends of the numbers is
//! for the tests of the saves.

use conformance::effects::{Server, State};
use ephyra::{cover, gens};
use game::effects::change::{Change, Flags, On};
use game::effects::numbers::{Numbers, skill};

use super::steps::program;
use crate::reaches;

/// `MAX_SKILLS` in spells.h.
const SKILLS: usize = 490;

/// What is seen of a character with these own numbers and flags, whom all of this changes.
fn expect(own: &State, changes: &[Change]) -> (Numbers, Flags, Vec<(usize, u8)>) {
    let all = || changes.iter().copied();
    let flags = all().map(Change::flags).fold(own.as_flags(), Flags::with);
    let learned = (0..SKILLS).map(|number| (number, skill(number, 0, all())));
    let learned = learned.filter(|(_, learned)| *learned != 0).collect();
    (own.as_numbers().changed(all()), flags, learned)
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
    let own = server.ask("set more 40");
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
        assert_eq!(seen(&after), expect(&own, &[worn]), "worn, {on}");
        assert_eq!(seen(&server.ask("take 5")), seen(&own), "taken off, {on}");
        changing += usize::from(seen(&after) != seen(&own));
        let after = server.ask(&cast(effect));
        assert_eq!(seen(&after), expect(&own, &[effect]), "cast, {on}");
        assert_eq!(seen(&server.ask("end 0")), seen(&own), "ended, {on}");
    }
    // All of `APPLY_*` but the 9 that do nothing here, and 66, which the server does not know.
    assert_eq!(changing, 66);
}

/// Puts on or casts something, or takes off or ends the one with this number.
type Step = (bool, i64, i64, i64);

/// In whatever order several things come and go, only those that are there now count.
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
    let mut server = Server::new(program());
    reaches(
        &["through 18", "two on one place", "a flag of the race"],
        150,
        (strengths, steps),
        |((strength, monster), steps): ((i64, bool), Vec<Step>)| {
            // By ones up to 18, ten steps, and by ones again. A monster has none of the steps.
            let (points, percent) = match strength {
                _ if monster => (strength.min(25), 0),
                ..=18 => (strength, 0),
                19..=28 => (18, (strength - 18) * 10),
                _ => (strength - 10, 100),
            };
            server.ask("player 58");
            server.ask(&format!("set strength {points}"));
            let own = server.ask(&format!("set more {percent}"));
            let mut worn: Vec<Option<Change>> = vec![None; 12];
            let mut cast_on: Vec<Change> = Vec::new();
            for (item, on, by, which) in steps {
                let which = which as usize;
                // Often the strength, which goes up and down by steps of its own.
                let on = on.max(1);
                // One guild at a time: the game has only one item that gives one.
                let there = worn.iter().flatten().chain(&cast_on);
                let a_guild = by == 0 || there.clone().any(|change| On::of(change.on) == On::Guild);
                let on = match On::of(on as i8) {
                    On::Guild if a_guild => 0,
                    _ => on,
                };
                let change = Change {
                    on: on as i8,
                    by,
                    flags: if item { 0 } else { 1 << which },
                };
                let state = if item {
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
                let all: Vec<Change> = worn.iter().flatten().chain(&cast_on).copied().collect();
                let expected = expect(&own, &all);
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
            }
        },
    );
}

/// The one thing that is not as in the C++ server: that remembers the guild that somebody was in
/// when they first put on a ring of another guild.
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
        assert_eq!((worn, worn.guild), (own.changed([ring]), 1));
        after.push(server.ask("take 1").as_numbers().guild);
        assert_eq!(own.changed([]).guild, guild);
    }
    assert_eq!(after, [5, 5]);
}
