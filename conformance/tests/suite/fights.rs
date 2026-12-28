//! Who fights and who charges whom, and who has a turn in a round: the server's own functions
//! (`drive/combat.c`) and the `World` of `game` do what spec/fights.spock says.

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::Server;
use conformance::compile::{Build, driver};
use conformance::fights::{Cpp, Outcome, Rust, Side, Step, Who};
use conformance::life::{god, player};
use conformance::places::Lowest;
use conformance::places::definitions;
use conformance::spock::{agrees, differs};
use conformance::world::NOW;
use ephyra::Source;
use game::class::{Class, Levels};
use game::world::live::{CannotAim, Charm, Things, World};
use game::world::number::{Direction, MonsterNumber};

use crate::{cover, reaches, spock_test};

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("combat", Build::Normal))
}

/// Spock has people begin and stop, go, die and leave, before a round and between two turns of it,
/// in the C++ server and in Rust, and compares who fights whom, in which order, and who has had
/// their turn, with the model after each step.
#[test]
fn both_do_what_the_spec_says() {
    spock_test("spec/fights.spock")
        .driver("fights-driver", env!("CARGO_BIN_EXE_fights-driver"))
        .env("COMBAT", program())
        .gives(&[
            agrees("fights_cpp").without(&["Fights::die"]),
            agrees("fights_rust"),
            agrees("fights_refused"),
            agrees("charges_rust"),
            differs("fights_from_afar", "Fights::turn", &["aims", "aiming"]),
        ]);
}

const LEAVES: &str = "somebody leaves whom others wait to strike";
const BEGINS: &str = "somebody begins in a round";
const STOPS: &str = "somebody stops who waits for their turn";
const APART: &str = "somebody has a turn, and the other one is elsewhere";
const BACK: &str = "whoever is struck fights back";
const SADDLE: &str = "somebody stops on a mount";
const LONG: &str = "a round of four turns or more";
const CHARGED: &str = "somebody leaves whom two are to charge";
const ANOTHER: &str = "somebody is to charge another one instead";

/// A number for what somebody does, and two for who and to whom.
type Wish = (u8, usize, usize);

fn wishes(g: &mut Source) -> Vec<Wish> {
    let mut wishes = vec![(0, 0, 0); g.int(4..=8)];
    let more = g.int(20..=70);
    wishes.extend((0..more).map(|_| (g.int(0..25), g.int(0..8), g.int(0..8))));
    wishes
}

/// What of it can be done now. Nobody fights their own mount: with the first blow they would fall.
fn step(wish: Wish, rust: &Rust, riding: &[Who], going: bool) -> Option<Step> {
    let seen = rust.seen();
    let there: Vec<Who> = (0..seen.people.len())
        .filter(|who| seen.people[*who].is_some())
        .collect();
    let (kind, who, whom) = wish;
    if kind == 0 {
        return Some(Step::Come);
    }
    if there.is_empty() {
        return None;
    }
    let (who, whom) = (there[who % there.len()], there[whom % there.len()]);
    let body = |who: Who| seen.people[who].expect("somebody there");
    let rides = |who| riding.contains(&who);
    match kind {
        1..=6 => {
            let is_pair = riding
                .chunks(2)
                .any(|pair| pair == [who, whom] || pair == [whom, who]);
            let can = who != whom && body(who).aims_at.is_none() && !is_pair;
            can.then_some(Step::Begin(who, whom))
        }
        7 => body(who).aims_at.map(|_| Step::Stop(who)),
        8..=10 => (!rides(who)).then_some(Step::Move(who)),
        11 => (!rides(who)).then_some(Step::Leave(who)),
        12 => {
            let fight = body(who).aims_at == Some(whom) || body(whom).aims_at == Some(who);
            let together = who != whom && body(who).room == body(whom).room;
            let can = together && !fight && !rides(who) && !rides(whom);
            can.then_some(Step::Ride(who, whom))
        }
        // How a charge ends is for the blow, so there is none when a round begins.
        // Often many are to charge the same one, who often leaves then.
        13..=15 => {
            let whom = match seen.charges.first() {
                Some((_, first)) if kind > 13 => *first,
                _ => whom,
            };
            (who != whom && !going).then_some(Step::Charge(who, whom))
        }
        _ if !going => match seen.charges.first() {
            Some((_, charged)) if kind < 20 && !rides(*charged) => Some(Step::Leave(*charged)),
            Some((who, _)) => Some(Step::Halt(*who)),
            None => (!seen.list.is_empty()).then_some(Step::Round),
        },
        _ if seen.waiting.is_empty() => Some(Step::End),
        _ => Some(Step::Turn),
    }
}

/// Up to five monsters per friend fit in an ordinary fight. One Heroic Rescue brings them all
/// against the Paladin. The combat driver runs both the skill and the real set_fighting.
fn heroic_rescue(server: &mut Server) {
    use conformance::combat::{Answer, Event, number::ACT_ISNPC};
    use conformance::spells::{KINDS, in_a_field, somebody};
    use game::skills::Skill;
    use game::world::flags::AffectFlags;

    const FRIENDS: usize = 32;
    let group = AffectFlags::GROUP;
    let skill = Skill::HeroicRescue.number();
    for attackers in [127, 128, 129] {
        server.set("new");
        server.set("room 0 0");
        let last = FRIENDS + attackers;
        let mut people = Vec::new();
        for who in 0..=last {
            server.set("character 0");
            let mut one = somebody();
            one.is_also(Class::Warrior, 1);
            if who <= FRIENDS {
                if who == 0 {
                    one.is_also(Class::Paladin, 9);
                    one = one.in_shape_of(KINDS[0].0);
                    one.knows.push((Skill::HeroicRescue, 101));
                    server.set(format_args!("be 0 class {}", one.classes.set.0));
                    server.set(format_args!("be 0 level_{} 9", Class::Paladin as u8));
                    server.set(format_args!("be 0 skill_{skill} 101"));
                } else {
                    one.follows = Some(0);
                    server.set(format_args!("follow {who} 0"));
                }
                one.affected = group;
                server.set(format_args!("be {who} affected {}", group.0));
            } else {
                let friend = (who - 1) % FRIENDS + 1;
                one = one.into_monster();
                one.is_away = true;
                one.fights = Some(friend);
                server.set(format_args!("be {who} body {ACT_ISNPC}"));
                server.set(format_args!("aims {who} {friend}"));
            }
            people.push(one);
        }
        server.set("mprog");
        let mut notices = Vec::new();
        let mut counts = |answer: Answer, at: usize| {
            let mut heard = String::new();
            for event in answer.events {
                if let Event::Told(how, None, text) = event
                    && how == "mprog"
                {
                    heard += &text;
                }
            }
            notices.push(heard);
            let seen = answer.seen;
            let number = usize::try_from(seen.body(at).attackers).unwrap();
            let fighting = seen
                .combat
                .iter()
                .flatten()
                .filter(|id| seen.body(**id).fights == Some(at));
            (fighting.count(), number)
        };
        let first = FRIENDS + 1;
        let before = counts(server.does(format_args!("skill 0 0 {skill}")), 0);
        let after = counts(server.does(format_args!("leave {last}")), 0);
        assert_eq!([before, after], [(attackers, 127), (attackers - 1, 126)]);
        let left = counts(server.does(format_args!("last 0 {first}")), 0);

        // Only the fights pass from one body to another here. The server needs no player file.
        let own = last + 1;
        server.set("character 0");
        let answer = server.does(format_args!("pass 0 {own}"));
        let counted = usize::from(attackers == 127);
        assert!(answer.seen.characters[0].is_none());
        assert_eq!(
            answer.seen.body(first).fights,
            (counted == 1).then_some(own)
        );
        let passed = counts(answer, own);
        assert_eq!([left, passed], [(1, counted), (counted, counted)]);
        let high = "[more than 126 people attacking one target]\n\r";
        let low = "[too few people attacking]\n\r";
        let twice = high.repeat(2);
        let expected = match attackers {
            127 => ["", "", "", ""],
            128 => [high, "", "", low],
            129 => [&twice[..], "", low, low],
            _ => unreachable!(),
        };
        assert_eq!(notices, expected, "C++ log with {attackers} attackers");
        let (ours, heard) = in_a_field(people).after_rescue(first, last);
        assert_eq!(
            heard,
            notices[..],
            "Heroic Rescue log with {attackers} attackers"
        );
        assert_eq!(
            ours,
            [before, after, left, passed],
            "Heroic Rescue with {attackers} attackers"
        );
    }
}

/// People come, go, ride and fight in both. After each step the same ones fight the same ones in the
/// same order, in the same positions, and the same ones wait for their turn.
#[test]
fn people_fight_as_in_the_server() {
    let mut server = Some(Server::new(program()));
    heroic_rescue(server.as_mut().unwrap());
    let outcomes = [
        LEAVES, BEGINS, STOPS, APART, BACK, SADDLE, LONG, CHARGED, ANOTHER,
    ];
    reaches(&outcomes, 400, wishes, |wishes| {
        let mut cpp = Cpp::new(server.take().unwrap_or_else(|| Server::new(program())));
        let mut rust = Rust::new(false, false);
        let mut riding = Vec::new();
        // Whether a round goes on, and how many have had a turn in it.
        let (mut going, mut turns) = (false, 0);
        for wish in wishes {
            let Some(step) = step(wish, &rust, &riding, going) else {
                continue;
            };
            // A round of the server begins with its first turn.
            let begins_later = going && turns == 0 && !matches!(step, Step::Turn | Step::End);
            if begins_later {
                continue;
            }
            let before = rust.seen().clone();
            let outcome = rust.step(step);
            assert_eq!(cpp.step(step), outcome, "{step:?}");
            if let Outcome::Turn(who, Some(whom)) = outcome {
                let fights = |who: Who| before.people[who].is_some_and(|one| one.aims_at.is_some());
                if !fights(whom) {
                    // The blow has them do so; it is not here yet.
                    assert_eq!(rust.step(Step::Begin(whom, who)), Outcome::Done);
                    cover(true, BACK);
                }
            }
            assert_eq!(cpp.seen(), rust.seen(), "{step:?}");

            let waits = |who: &Who| before.waiting.contains(who);
            match step {
                Step::Round => (going, turns) = (true, 0),
                Step::Turn => turns += 1,
                Step::End => {
                    going = false;
                    cover(turns > 3, LONG);
                }
                Step::Ride(who, whom) => riding.extend([who, whom]),
                Step::Begin(..) => cover(going, BEGINS),
                Step::Charge(who, _) => {
                    cover(before.charges.iter().any(|(one, _)| *one == who), ANOTHER);
                }
                Step::Stop(who) => {
                    cover(waits(&who), STOPS);
                    cover(riding.iter().step_by(2).any(|one| *one == who), SADDLE);
                }
                Step::Leave(who) => {
                    let at_them = |one: &Who| {
                        before.people[*one].is_some_and(|body| body.aims_at == Some(who))
                    };
                    cover(before.waiting.iter().any(at_them), LEAVES);
                    let charge_them = before.charges.iter().filter(|(_, whom)| *whom == who);
                    cover(charge_them.count() > 1, CHARGED);
                }
                _ => {}
            }
            cover(matches!(outcome, Outcome::Turn(_, None)), APART);
        }
        server = Some(cpp.server());
    });
}

/// In the server those who call `set_fighting` look at this. Here nobody has to.
#[test]
fn some_cannot_begin() {
    let mut world = World::new(definitions().clone());
    let [one, other] = [(); 2].map(|()| player(&mut world, 0, Levels::one(Class::Warrior, 1)));
    assert_eq!(world.start_fight(one, one), Err(CannotAim::Themselves));
    assert_eq!(
        world.charge(one, one, Direction::North),
        Err(CannotAim::Themselves)
    );

    let hit_points = world.character(one).unwrap().life().hit_points();
    assert!(world.hurt(one, hit_points + 2).is_none(), "they still live");
    assert_eq!(world.start_fight(one, other), Err(CannotAim::Down));
    assert_eq!(world.fights().count(), 0);

    world.heal(one, hit_points, hit_points);
    assert_eq!(world.start_fight(one, other), Ok(()));
    assert_eq!(world.start_fight(one, other), Err(CannotAim::Fighting));
    assert_eq!(world.fights().collect::<Vec<_>>(), [(one, other)]);
    assert_eq!(world.check(), Vec::<String>::new());
}

/// `mob_wait_state`, and the loop of main.c in which each monster waits one pulse less. A player gets
/// no command instead, which their connection has to know.
#[test]
fn a_monster_waits_as_many_pulses_as_it_is_told() {
    let mut world = World::new(definitions().clone());
    let monster = world.new_monster(MonsterNumber(1), NOW, &mut Lowest);
    let monster = monster.expect("the server has this one, too");
    let player = player(&mut world, 0, Levels::one(Class::Warrior, 1));
    for (before, pulses) in (0..30).flat_map(|before| (0..30).map(move |pulses| (before, pulses))) {
        world.holds_back(monster, before);
        // The last word counts, also if it is less.
        world.holds_back(monster, pulses);
        world.holds_back(player, before);
        world.holds_back(player, pulses);
        assert_eq!(world.takes_delays(), [(player, pulses)]);
        assert_eq!(world.takes_delays(), [], "it is told once");
        for gone in 0..32 {
            let left = pulses.saturating_sub(gone);
            assert_eq!(world.held_back(monster), left, "{gone} of {pulses}");
            assert_eq!(world.held_back(player), 0);
            world.monsters_recover();
        }
    }
}

/// Whoever answers for a player waits for them, and a god for nobody: `charm_master`. Players, their
/// shapes and gods are compared with the server where they walk. A monster that a god has borrowed is
/// not, as nobody walks in one there.
#[test]
fn the_player_waits_who_answers_for_somebody() {
    let mut world = World::new(definitions().clone());
    let mut monster = || {
        let monster = world.new_monster(MonsterNumber(1), NOW, &mut Lowest);
        monster.expect("the server has this one, too")
    };
    let (pet, borrowed) = (monster(), monster());
    let levels = Levels::one(Class::Warrior, 1);
    let [master, servant] = [0, 1].map(|name| player(&mut world, name, levels));
    let god = god(&mut world, 0, levels);

    world.charm(pet, master, Charm::ForGood).unwrap();
    world.holds_back(pet, 7);
    assert_eq!((world.held_back(pet), world.takes_delays()), (7, vec![]));

    world.charm(servant, master, Charm::ForGood).unwrap();
    world.holds_back(servant, 7);
    assert_eq!(world.takes_delays(), [(master, 7)]);

    // The god waits, though they would not in their own body.
    world.borrow(god, borrowed).unwrap();
    world.stop_following(servant).unwrap();
    world.charm(servant, borrowed, Charm::ForGood).unwrap();
    world.holds_back(servant, 7);
    assert_eq!(world.takes_delays(), [(borrowed, 7)]);
    world.holds_back(borrowed, 7);
    let both = (world.held_back(borrowed), world.takes_delays());
    assert_eq!(both, (7, vec![]));

    // Whoever comes back before the next command waits in their own body.
    let wolf = world
        .new_monster(MonsterNumber(1), NOW, &mut Lowest)
        .unwrap();
    let shaped = player(&mut world, 2, levels);
    let _ = world.take_shape(shaped, wolf, NOW).unwrap();
    world.holds_back(wolf, 7);
    assert_eq!(world.takes_delays(), [(wolf, 7)]);
    world.holds_back(wolf, 7);
    let _ = world.come_back(wolf, NOW).unwrap();
    assert_eq!(world.takes_delays(), [(shaped, 7)]);

    // Nobody waits in the body that they have left, or in the game that they have left.
    world.holds_back(god, 7);
    assert_eq!(world.takes_delays(), []);
    world.holds_back(master, 7);
    let _ = world.extract_unsaved(master, Things::Go).unwrap();
    world.holds_back(master, 7);
    assert_eq!(world.takes_delays(), []);
}
