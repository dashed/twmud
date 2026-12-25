//! Who lives and who dies, and what a death leaves: the server's own functions (`drive/combat.c`)
//! and the `World` of `game` do the same, and what spec/life.spock says.

use rules::position::Position;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::Server;
use conformance::combat::number::MAX_WEAR;
use conformance::compile::{self, Build, driver};
use conformance::life::{
    Body, Comes, Cpp, HEALTHY, Means, Next, Outcome, POSITIONS, Rust, STANDING, Seen, Step, WORTH,
    Whose,
};
use ephyra::Source;

use crate::{cover, reaches, spock_test};

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("combat", Build::Normal))
}

/// Spock has people hurt, healed, killed and buried in the C++ server and in Rust, and compares who
/// is there and who has what with the model after each step.
#[test]
fn both_do_what_the_spec_says() {
    let driver = concat!("life-driver=", env!("CARGO_BIN_EXE_life-driver"));
    let results = spock_test("spec/life.spock", |spock| {
        spock.args(["--entry-bin", driver]).env("COMBAT", program());
    });
    let expected = [
        ("corpses_cpp", "ok"),
        ("corpses_rust", "ok"),
        ("arena_cpp", "ok"),
        ("arena_rust", "ok"),
        ("lives_rust", "ok"),
        ("lives_too_long", "diverges"),
    ];
    assert_eq!(results, expected.map(|(n, r)| (n.to_owned(), r.to_owned())));
}

/// What somebody does or suffers, and to which of those who live: see [`meant`].
type Choice = (u8, u8, u8);

/// From this kind on, a choice is an hour for all: up to how many hit points is the last number.
const HOUR: u8 = 21;
/// Each outcome comes up in 8% of the histories or more, so that 200 of them reach it.
const KINDS: u8 = 24;

const DIED: &str = "somebody died of a wound";
const KILLED: &str = "somebody died, and not of a wound";
const DOWN: &str = "somebody was hurt who lay there";
const HEALED: &str = "somebody was healed who lay there";
const LEFT: &str = "somebody left";
const AS_MADE: &str = "somebody lay there without a wound, and was hurt";
const PARALYSED: &str = "somebody had hit points again, and could not get up";
const STUNNED: &str = "somebody was stunned who has hit points";
const NOT_LIFTED: &str = "somebody was stunned who lay there worse";
const RESTED: &str = "an hour got somebody up";
const CUT: &str = "an hour took hit points from somebody";
const KEEPS_MORE: &str = "a cure left somebody what they had above their most";
const BOTH: &str = "a corpse with things that were worn, and things that were carried";
const OUTCOMES: [&str; 13] = [
    DIED, KILLED, DOWN, HEALED, LEFT, AS_MADE, PARALYSED, STUNNED, NOT_LIFTED, RESTED, CUT,
    KEEPS_MORE, BOTH,
];

/// The step that a choice means now. None if there is nobody for it, or if the C++ server has no
/// meaning for it.
fn meant(now: &Seen, worn: &[(usize, usize)], (kind, who, more): Choice) -> Option<Step> {
    let there: Vec<usize> = (0..now.people.len())
        .filter(|who| now.people[*who].is_some())
        .collect();
    if kind < 2 {
        return Some(Step::Come(Comes {
            position: POSITIONS[usize::from(more) % POSITIONS.len()],
            paralysed: who % 4 == 3,
        }));
    }
    let who = *there.get(usize::from(who) % there.len().max(1))?;
    let more = usize::from(more);
    Some(match kind {
        2..=8 => {
            let slot = more % (2 * MAX_WEAR as usize);
            let free = slot < MAX_WEAR as usize && !worn.contains(&(who, slot));
            Step::Give(who, free.then_some(slot))
        }
        9..=12 => Step::Hurt(who, i32::try_from(more % 18).unwrap()),
        13..=15 => Step::Heal(who),
        16 => Step::End(who),
        17 | 18 => Step::Stun(who),
        _ => {
            let has = |thing: &Option<Whose>| *thing == Some(Whose::With(who));
            if now.things.iter().any(has) {
                return None;
            }
            Step::Leave(who)
        }
    })
}

/// Hit points, positions, who dies of what, and the order of all that lies in a corpse.
#[test]
fn people_live_and_die_as_in_the_server() {
    let mut last = None;
    let histories = |g: &mut Source| -> Vec<Choice> {
        let steps = g.int(1..=50);
        let any = |g: &mut Source| g.int(0..=u8::MAX);
        let then: Vec<_> = (0..steps)
            .map(|_| (g.int(0..KINDS), any(g), any(g)))
            .collect();
        [vec![(0, 0, 0)], then].concat()
    };
    reaches(&OUTCOMES, 200, histories, |choices| {
        // One that ended is not asked again.
        let server = last.take().unwrap_or_else(|| Server::new(program()));
        let mut theirs = Cpp::new(server, Next::Corpse);
        let mut ours = Rust::new(Next::Corpse);
        let mut worn = Vec::new();
        let mut reached = BTreeSet::new();
        for choice in choices {
            let now = ours.seen();
            if let (HOUR.., luck, most) = choice {
                let most = i32::from(most % 12);
                ours.hour(most, &theirs.hour(most, luck));
                let then = ours.seen();
                assert_eq!(theirs.seen(), then, "an hour of {now:?}, up to {most}");
                reached.extend(came_of_hour(&now, &then));
                continue;
            }
            let Some(step) = meant(&now, &worn, choice) else {
                continue;
            };
            if let Step::Give(who, Some(slot)) = step {
                worn.push((who, slot));
            }
            let outcome = ours.step(step);
            assert_eq!(theirs.step(step), outcome, "{step:?} of {now:?}");
            let then = ours.seen();
            assert_eq!(theirs.seen(), then, "{step:?} of {now:?}");
            reached.extend(came_of(&now, step, outcome));
            let lies = |body: &Body| body.hit_points > 0 && body.position == 3;
            let is_healed =
                matches!(step, Step::Heal(who) if then.people[who].as_ref().is_some_and(lies));
            reached.extend(is_healed.then_some(PARALYSED));
            let hit_points = |of: &Seen, who: usize| of.people[who].map(|body| body.hit_points);
            if let Step::Heal(who) = step {
                assert!(hit_points(&then, who) >= hit_points(&now, who), "{now:?}");
                let has_more = hit_points(&now, who) > Some(HEALTHY.into());
                reached.extend(has_more.then_some(KEEPS_MORE));
            }
            if then.corpses.len() > now.corpses.len() {
                let (who, inside) = then.corpses.last().unwrap();
                let worn = worn.iter().filter(|(other, _)| other == who).count();
                reached.extend((0 < worn && worn < inside.len()).then_some(BOTH));
            }
        }
        for outcome in OUTCOMES {
            cover(reached.contains(outcome), outcome);
        }
        last = Some(theirs.server());
    });
}

/// Whoever dies in the arena is up again, with one hit point and all they learned, whatever they died of and however they
/// lay there.
#[test]
fn the_arena_gives_back_one_hit_point() {
    let mut theirs = Cpp::new(Server::new(program()), Next::Arena);
    let mut ours = Rust::new(Next::Arena);
    let ends: [fn(usize) -> Step; 3] = [
        |who| Step::Hurt(who, 16),
        |who| Step::Hurt(who, 1_000),
        Step::End,
    ];
    let mut who = 0;
    for position in POSITIONS {
        for end in ends {
            let paralysed = false;
            for step in [
                Step::Come(Comes {
                    position,
                    paralysed,
                }),
                end(who),
            ] {
                assert_eq!(theirs.step(step), ours.step(step), "{step:?}, {position}");
            }
            let up = Some(Body {
                experience: WORTH,
                hit_points: 1,
                position: STANDING.position.into(),
            });
            assert_eq!(theirs.seen().people[who], up, "{position}");
            assert_eq!(ours.seen().people[who], up, "{position}");
            who += 1;
        }
    }
}

/// In the whole server, `heal` alone gives hit points to somebody who is in the game: it sees to it
/// that whoever lay there gets up, and that nobody loses any. Only the hours have their own way, as
/// they help nobody who is incapacitated, and those that somebody has spent at an inn. Somebody new
/// comes with theirs.
#[test]
fn hit_points_come_from_one_place() {
    let (mut gives, mut calls) = (Vec::new(), 0);
    for (file, line) in compile::lines(Build::Normal) {
        let line: String = line.split_whitespace().collect();
        let line = line.replace("points.hitroll", "");
        let of = ["GET_HIT(", "points.hit"];
        let given = line.split(';').any(|part| {
            let Some((into, what)) = part.split_once('=') else {
                return false;
            };
            let all = ["MIN(", "MAX(had", "hit_limit(", "come_back("]
                .iter()
                .any(|all| what.starts_with(all));
            let all = all || what.starts_with("GET_MAX_HIT(") && what.ends_with(')');
            of.iter().any(|of| into.contains(of)) && (into.ends_with('+') || all)
        });
        if given {
            gives.push(format!("{file}: {line}"));
        }
        calls += usize::from(line.contains("heal(") || line.contains("heal_fully("));
    }
    let owner = [
        // This only takes some away, from a save with more than a god can give.
        "db.player.c: GET_HIT(ch)=MIN(GET_HIT(ch),most_that_can_be_set(\"hitpts\"));",
        "fight.c: GET_HIT(ch)=MAX(had,MIN(had+points,most));",
        "interpreter.c: GET_HIT(ch)=come_back(GET_HIT(ch),gain,time_off,limit);",
        "periodic.c: GET_HIT(i)=come_back(GET_HIT(i),hit_gain(i),1,hit_limit(i));",
    ];
    gives.sort_unstable();
    assert_eq!(gives, owner);
    assert!(calls > 15, "only {calls} places heal");
}

/// Whoever gets better at a skill does so in `learns` alone, which knows whose it is. All others that
/// write how well somebody knows one do something else: a god or a file says how it is, things that are
/// worn come and go, a shape takes over what its player knows, and monsters begin to know something.
#[test]
fn a_skill_gets_better_in_one_place() {
    let mut writes = BTreeMap::new();
    for (file, line) in compile::lines(Build::Normal) {
        let line: String = line.split_whitespace().collect();
        let of = [".learned", "->learned"];
        let of = of.iter().flat_map(|of| line.split(of).skip(1));
        let sets = of.filter(|after| {
            let after = after.trim_start_matches(['+', '-']);
            after.starts_with('=') && !after.starts_with("==")
        });
        let sets = sets.count();
        if sets > 0 {
            *writes.entry(file).or_insert(0) += sets;
        }
    }
    let all = [
        ("act.wizard.c", 3),
        ("db.player.c", 5),
        ("enginit.c", 1),
        ("englogic.c", 1),
        ("handler.c", 36),
        ("magicutils.c", 1),
        ("spec_mobs.c", 5),
        ("utility.c", 1),
    ];
    let all = all.map(|(file, many)| (file.to_owned(), many));
    assert_eq!(writes, BTreeMap::from(all));
}

/// What somebody does moves their alignment in `lean` alone, which keeps it between -1000 and 1000.
/// All others say what it is from now on, whatever it was.
#[test]
fn an_alignment_moves_in_one_place() {
    let (mut moves, mut calls) = (Vec::new(), 0);
    for (file, line) in compile::lines(Build::Normal) {
        let line: String = line.split_whitespace().collect();
        for part in line.split(';') {
            let Some((into, what)) = part.split_once('=') else {
                continue;
            };
            let sets = ["GET_ALIGNMENT(", "specials.alignment"]
                .iter()
                .any(|of| into.contains(of));
            let is_test = into.ends_with(['=', '!', '<', '>']) || what.starts_with('=');
            let is_moved = into.ends_with(['+', '-']) || what.contains("MAX(");
            if sets && !is_test && is_moved {
                moves.push(format!("{file}: {part}"));
            }
        }
        calls += usize::from(line.starts_with("lean("));
    }
    let owner = "fight.c: GET_ALIGNMENT(ch)=MAX(-1000,MIN(1000,GET_ALIGNMENT(ch)+by))";
    assert_eq!(moves, [owner]);
    assert_eq!(calls, 6);
}

/// Items take 300 hit points from the most that somebody can have, and more. No cure takes anything
/// from whoever has more than that.
#[test]
fn a_cure_takes_nothing() {
    let mut theirs = Cpp::new(Server::new(program()), Next::Corpse);
    let mut ours = Rust::new(Next::Corpse);
    for (who, (most, wound)) in [-666, -300, -11, -10, -1, 0, 1, 2, 4, 5, 6]
        .into_iter()
        .flat_map(|most| (0..=15).map(move |wound| (most, wound)))
        .enumerate()
    {
        for step in [Step::Come(STANDING), Step::Hurt(who, wound)] {
            assert_eq!(theirs.step(step), ours.step(step));
        }
        let before = ours.seen().people[who].expect("nobody dies of 15");
        theirs.cure(who, most);
        ours.cure(who, most);
        let after = theirs.seen().people[who].expect("nobody is taken away");
        assert_eq!(
            Some(after),
            ours.seen().people[who],
            "{before:?}, up to {most}"
        );
        assert!(
            after.hit_points >= before.hit_points,
            "{before:?}, up to {most}"
        );
        assert_eq!(theirs.step(Step::Leave(who)), ours.step(Step::Leave(who)));
    }
}

/// Whoever is paralysed lies stunned, and whoever is bashed or falls off a mount sits. None of that
/// lifts anybody whom their wounds have put lower: an hour helps the stunned and who sits, and would
/// save who is dying.
#[test]
fn what_brings_down_lifts_nobody() {
    for by in [Means::Paralysis, Means::Bash, Means::Fall] {
        brings_down(by);
    }
}

fn brings_down(by: Means) {
    let mut theirs = Cpp::new(Server::new(program()), Next::Corpse);
    let mut ours = Rust::new(Next::Corpse);
    let positions = POSITIONS.into_iter().flat_map(|position| {
        // From all their hit points to the last that is no death.
        (0..=HEALTHY + 10).map(move |wound| (position, wound))
    });
    for (who, (position, wound)) in positions.enumerate() {
        let paralysed = false;
        let come = Step::Come(Comes {
            position,
            paralysed,
        });
        for step in [come, Step::Hurt(who, wound)] {
            assert_eq!(theirs.step(step), ours.step(step));
        }
        let before = ours.seen().people[who].expect("nobody dies of 15");
        let lay = ours.position(who);
        theirs.bring_down(who, by);
        ours.bring_down(who, by);
        let lies = match by {
            _ if before.hit_points < 1 => lay,
            Means::Paralysis => Some(Position::Stunned),
            Means::Bash | Means::Fall => Some(Position::Sitting),
        };
        assert_eq!(theirs.position(who), lies, "{before:?}, {by:?}");
        assert_eq!(ours.position(who), lies, "{before:?}, {by:?}");
        assert_eq!(theirs.seen(), ours.seen(), "{before:?}, {by:?}");
        ours.hour(HEALTHY, &theirs.hour(HEALTHY, 0));
        let later = theirs.seen().people[who];
        assert_eq!(
            later,
            ours.seen().people[who],
            "{before:?}, an hour after {by:?}"
        );
        assert_eq!(theirs.step(Step::Leave(who)), ours.step(Step::Leave(who)));
    }
}

/// Wounds decide who is down, and nobody gets up from that by wanting to.
#[test]
fn nobody_stands_up_from_their_wounds() {
    const DOWN: [Position; 4] = [
        Position::Dead,
        Position::MortallyWounded,
        Position::Incapacitated,
        Position::Stunned,
    ];
    const UP: [Position; 6] = [
        Position::Sleeping,
        Position::Resting,
        Position::Sitting,
        Position::Fighting,
        Position::Standing,
        Position::Mounted,
    ];
    let mut world = Rust::new(Next::Later);
    world.step(Step::Come(STANDING));
    for position in UP {
        assert!(world.takes(0, position));
        assert_eq!(world.position(0), Some(position));
    }
    for position in DOWN {
        assert!(!world.takes(0, position), "{position:?} without a wound");
        assert_eq!(world.position(0), Some(Position::Mounted));
    }
    // 0 hit points, then -4, -8 and -12.
    for (by, down) in [HEALTHY, 4, 4, 4].into_iter().zip(DOWN.into_iter().rev()) {
        world.step(Step::Hurt(0, by));
        for position in UP.into_iter().chain(DOWN) {
            assert!(!world.takes(0, position), "{position:?} of who is {down:?}");
            assert_eq!(world.position(0), Some(down));
        }
    }
    world.step(Step::Bury(0));
    assert!(!world.takes(0, Position::Standing), "who is gone");
}

fn came_of(now: &Seen, step: Step, outcome: Outcome) -> Option<&'static str> {
    let was_down = |who: usize| now.people[who].is_some_and(|body| body.hit_points < 1);
    let lies = |who: usize| now.people[who].is_some_and(|body| body.position < 4);
    let is_worse = |who: usize| now.people[who].is_some_and(|body| body.position < 3);
    match step {
        Step::Hurt(..) if outcome == (Outcome::Done { paid: 1 }) => Some(DIED),
        Step::Hurt(who, by) if by > 0 && was_down(who) => Some(DOWN),
        Step::Hurt(who, _) if lies(who) => Some(AS_MADE),
        Step::Heal(who) if was_down(who) => Some(HEALED),
        Step::Stun(who) if !lies(who) => Some(STUNNED),
        Step::Stun(who) if was_down(who) && is_worse(who) => Some(NOT_LIFTED),
        Step::End(_) => Some(KILLED),
        Step::Leave(_) => Some(LEFT),
        _ => None,
    }
}

fn came_of_hour(now: &Seen, then: &Seen) -> Vec<&'static str> {
    let both = now
        .people
        .iter()
        .flatten()
        .zip(then.people.iter().flatten());
    let of = |(now, then): (&Body, &Body)| {
        if then.hit_points < now.hit_points {
            Some(CUT)
        } else if now.position < then.position {
            Some(RESTED)
        } else {
            None
        }
    };
    both.filter_map(of).collect()
}
