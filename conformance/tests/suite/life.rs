//! Who lives and who dies, and what a death leaves: the server's own functions (`drive/combat.c`)
//! and the `World` of `game` do the same, and what spec/life.spock says.

use rules::position::{Condition, Position};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::number::{ACT_ISNPC, MAX_WEAR};
use conformance::combat::{Answer, Server};
use conformance::compile::{self, Build, driver};
use conformance::life::{
    Body, Comes, Cpp, HEALTHY, Means, Next, Outcome, POSITIONS, Rust, STANDING, Seen, Step, WORTH,
    Whose,
};
use conformance::movement::flag::{EX_CLOSED, EX_ISDOOR};
use conformance::spock::{agrees, differs};
use ephyra::Source;
use game::skills::Skill;
use game::world::code::Code;

use crate::{cover, reaches, spock_test};

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("combat", Build::Normal))
}

/// Spock has people hurt, healed, killed and buried in the C++ server and in Rust, and compares who
/// is there and who has what with the model after each step.
#[test]
fn both_do_what_the_spec_says() {
    spock_test("spec/life.spock")
        .driver("life-driver", env!("CARGO_BIN_EXE_life-driver"))
        .env("COMBAT", program())
        .gives(&[
            agrees("corpses_cpp"),
            agrees("corpses_rust"),
            agrees("arena_cpp"),
            agrees("arena_rust"),
            agrees("lives_rust"),
            differs(
                "lives_too_long",
                "Lives::hurt",
                &["there", "corpses", "with", "inside", "paid"],
            ),
        ]);

    // Rust can wait between the death and its settlement. A monster can come
    // from a file already down, with positive hit points. No such position
    // may bring it back before the world spends the first death.
    for position in POSITIONS {
        let mut world = Rust::new(Next::Later);
        let done = Outcome::Done { paid: 0 };
        let new = Comes {
            position,
            paralysed: false,
        };
        assert_eq!(world.step(Step::Come(new)), done);
        for _ in 0..2 {
            assert_eq!(world.step(Step::End(0)), done);
            assert_eq!(world.step(Step::End(0)), Outcome::Refused);
            assert_eq!(world.step(Step::Wake(0)), done);
            assert_eq!(world.step(Step::Wake(0)), Outcome::Refused);
        }
    }
}

/// Rust can hold a departure across another death. Only that death can end
/// the wait, whether the earlier departure was from a trap or an ordinary kill.
#[test]
fn an_earlier_departure_cannot_clear_a_pending_death() {
    use conformance::life::player;
    use conformance::places::{Lowest, MONSTER, blank, definitions};
    use conformance::world::NOW;
    use game::class::Levels;
    use game::world::live::life::LaidOut;
    use game::world::live::{CannotLeave, CharacterId, World};
    use game::world::number::{ItemNumber, RoomNumber};

    fn leaving(world: &mut World, who: CharacterId, trap: bool) -> LaidOut {
        if trap {
            return world.lay_down(who).unwrap();
        }
        let first = world.kill(who).unwrap();
        let (home, _) = world.comes_home(first.unrewarded());
        let lost = world.loses_nothing(home);
        let laid = world
            .lay_out(lost, blank(ItemNumber::NONE), 10, &mut Lowest)
            .unwrap();
        assert!(laid.corpse().is_some());
        laid
    }

    fn while_pending(
        world: &mut World,
        who: CharacterId,
        finish: impl FnOnce(&mut World) -> Result<(), CannotLeave>,
    ) -> CannotLeave {
        let pending = world.kill(who).unwrap();
        let before = *world.character(who).unwrap().life();
        assert!(before.is_dead());
        let result = finish(world);
        assert!(world.kill(who).is_none(), "second death during departure");
        assert_eq!(*world.character(who).unwrap().life(), before);
        world.revive(pending.unrewarded());
        assert!(!world.character(who).unwrap().life().is_dead());
        assert!(world.check().is_empty());
        result.unwrap_err()
    }

    for trap in [true, false] {
        let mut world = World::new(definitions().clone());
        let room = world.find_room(RoomNumber(1)).unwrap();
        let own = player(&mut world, 0, Levels::default());
        let monster = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        for who in [own, monster] {
            let _ = world.enter(who, room).unwrap();
        }
        // A genuine failed save leaves them alive, even from a trap at zero.
        assert!(world.hurt(own, HEALTHY).is_none());
        assert_eq!(world.character(own).unwrap().life().hit_points(), 0);
        let laid = leaving(&mut world, own, trap);
        let _ = world.starts_again(laid).unwrap();
        assert_eq!(world.character(own).unwrap().life().hit_points(), 1);

        // A failed save, a missing save and a monster that needs no save.
        let laid = leaving(&mut world, own, trap);
        let refused = while_pending(&mut world, own, |w| w.starts_again(laid).map(drop));
        assert_eq!(refused, CannotLeave::Dead);
        for (who, why) in [(own, CannotLeave::Unsaved), (monster, CannotLeave::Dead)] {
            let laid = leaving(&mut world, who, trap);
            let refused = while_pending(&mut world, who, |w| w.let_go(laid, None).map(drop));
            assert_eq!(refused, why);
        }
        // The waiting body cannot leave while its shape has a death pending.
        let laid = leaving(&mut world, own, trap);
        let _ = world.take_shape(own, monster, NOW).unwrap();
        let refused = while_pending(&mut world, monster, |w| {
            assert!(w.lay_down(own).is_none());
            w.starts_again(laid).map(drop)
        });
        assert_eq!(refused, CannotLeave::Dead);
    }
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

/// Whoever is paralysed lies stunned, whoever is bashed or falls off a mount sits, whoever is attacked
/// fights, and whoever is afraid gets to their feet. None of that lifts anybody whom their wounds have
/// put lower: an hour helps the stunned and who sits, and would save who is dying.
#[test]
fn nothing_but_healing_lifts_the_dying() {
    for by in [
        Means::Paralysis,
        Means::Bash,
        Means::Fall,
        Means::Attack,
        Means::Fear,
    ] {
        brings_to(by);
    }
}

fn brings_to(by: Means) {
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
        theirs.bring_to(who, by);
        ours.bring_to(who, by);
        let lies = match by {
            _ if before.hit_points < 1 => lay,
            Means::Paralysis => Some(Position::Stunned),
            Means::Bash | Means::Fall => Some(Position::Sitting),
            Means::Attack => Some(Position::Fighting),
            Means::Fear => Some(Position::Standing),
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

/// A door that bursts open and the evil eye of the palmreader take hit points without a blow (patch
/// 0326). Whoever has none left lies there or dies as with any other wound: they stood, or fought on, and
/// the next hour gave them one.
#[test]
fn a_wound_without_a_blow_is_a_wound() {
    const LOCKED: i64 = 1 << 2;
    const PICKPROOF: i64 = 1 << 5;
    let mut server = Server::new(program());
    for request in ["room 0 0", "room 0 0", "character 0"] {
        server.set(request);
    }
    let mut last = 0;
    let mut comes = |server: &mut Server, hit: i32, most: i32| {
        last += 1;
        server.set("character 0");
        for (what, value) in [
            ("body", ACT_ISNPC),
            ("max_hit", most.into()),
            ("hit", hit.into()),
            // A god can load a standing player with a saved wound.
            ("position", i64::from(Position::Standing.number())),
        ] {
            server.set(format_args!("be {last} {what} {value}"));
        }
        last
    };
    let is = |answer: &Answer, who: usize| {
        let body = answer.seen.body(who);
        (body.hit, body.position)
    };

    // One to five for a door that bursts, and twice one to ten for one that holds, which stuns.
    let bursts = (1..=5).map(|by| (by - 1, by, EX_ISDOOR | EX_CLOSED));
    let holds = (1..=10).map(|by| (by - 1, 2 * by, EX_ISDOOR | EX_CLOSED | LOCKED | PICKPROOF));
    for (choice, by, exit) in bursts.chain(holds) {
        for hit in [-11, -3, 0].into_iter().chain(1..=21) {
            let who = comes(&mut server, hit, 21);
            let skill = Skill::DoorBash.number();
            for set in [format!("skill_{skill} 100"), "move 100".to_owned()] {
                server.set(format_args!("be {who} {set}"));
            }
            server.set(format_args!("exit 0 0 1 {exit}"));
            // The door gives way, it takes so much, and they do not fall through it. One that holds
            // asks only for the second.
            let held = exit & PICKPROOF != 0;
            server.set(match held {
                true => format!("choices {choice}"),
                false => format!("choices 0 {choice} 0"),
            });
            let answer = server.does(format_args!("burst {who}"));
            let left = (hit - by).max(0);
            let position = lies(if held { 0 } else { left });
            assert_eq!(is(&answer, who), (left.into(), position), "{hit} - {by}");
            server.does(format_args!("leave {who}"));
        }
    }

    // The same C++ eye comparison as before, now with the Rust fight beside it.
    crate::blows::palm_reader(lies);
}

/// The number of the position in which somebody with so many hit points lies there or stands.
fn lies(hit_points: i32) -> i64 {
    let position = Position::Standing.updated(Condition {
        hit_points,
        paralysed: false,
        mounted: false,
    });
    i64::from(position.number())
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
