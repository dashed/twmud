//! A whole round, in the server and in `game::fight::round`: who has a turn and when, how many blows it
//! has and with which hand, whom somebody turns to, who holds whom, and who arrives to charge.

use conformance::blow::{Body, Came, Flight, Habits, Ours, Person, Setting, Step, Where, theirs};
use conformance::combat::Event;
use ephyra::Source;
use game::class::Class;
use game::effects::change::Change;
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::ItemKind;
use game::world::flags::{AffectFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags};
use rules::position::Position;

use super::server;
use super::whole::{Mark, once, plain, played, saves_a_life, setting, somebody_has_a_shape};
use crate::{cover, reaches};

const MELEE: [Skill; 11] = [
    Skill::Melee1,
    Skill::Melee2,
    Skill::Melee3,
    Skill::Melee4,
    Skill::Melee5,
    Skill::Melee6,
    Skill::Melee7,
    Skill::Melee8,
    Skill::Melee9,
    Skill::Melee10,
    Skill::Melee11,
];

fn flight(g: &mut Source) -> Flight {
    match g.int(0..30) {
        0 => Flight::Leaves,
        1 => Flight::OtherLeaves,
        2 => Flight::Gets(Where::Near),
        _ => Flight::Stays,
    }
}

/// What counts in a round and in no single blow.
fn gets_habits(g: &mut Source, one: &mut Person) {
    if g.int(0..3) > 0 {
        one.most_hit_points = 300;
        one.hit_points = 300;
    }
    let mut does = one.habits.does;
    for besides in &mut does[..5] {
        *besides = flight(g);
    }
    one.habits = Habits {
        attacks: g.int(-1..=5),
        more_blows: *g.pick(&[0, 0, 0, 0, 1, 4, -2]),
        held_back: *g.pick(&[0, 0, 0, 7]),
        does,
        rushes_to: *g.pick(&[
            None,
            Some(Where::Here),
            Some(Where::Here),
            Some(Where::Near),
            Some(Where::Near),
        ]),
        dozes: once(g, 8),
    };
    if g.bool() {
        one.flags = one.flags.with(MonsterFlags::SPEC);
    }
    if once(g, 3) && !one.own.affected.has(AffectFlags::POISON) {
        for _ in 0..g.int(1..=2) {
            let by = *g.pick(&[1, 20, 90, 300]);
            one.under.push((Skill::Poison, drains(by)));
        }
    }
    for flag in [MoreAffectFlags::HASTE, MoreAffectFlags::SLOW] {
        if once(g, 5) {
            one.own.more = one.own.more.with(flag);
        }
    }
    let Some(played) = &mut one.played else {
        return;
    };
    if once(g, 6) {
        played.flags = played.flags.with(PlayerFlags::AGGR);
    }
    let learned = *g.pick(&[0, 0, 40, 100]);
    let melee = MELEE.map(|skill| (skill, learned));
    played.learned.extend(melee);
    for skill in [Skill::DualWield, Skill::Bind] {
        let learned = *g.pick(&[0, 40, 90, 100]);
        played.learned.push((skill, learned));
    }
    if once(g, 4) {
        played.learned.push((Skill::Limb, *g.pick(&[0, 60, 100])));
        let level = *g.pick(&[1, 49, 50, 99, 100, 110]);
        one.others.push((Class::Shifter, level));
        let nothing = Change {
            on: 0,
            by: 0,
            flags: 0,
        };
        one.under.push((Skill::Limb, nothing));
    }
}

/// Several people who fight, hate and charge each other, and some who hold whom they fight.
pub(super) fn beginning(g: &mut Source, setting: &Setting) -> Vec<Step> {
    let many = setting.people.len();
    let another = |g: &mut Source, who: usize| (who + g.int(1..many)) % many;
    let mut steps = Vec::new();
    let mut fights = vec![None; many];
    for who in 0..many {
        // Also whoever lies there dying, and then no fight comes of it.
        if !once(g, 4) {
            // Often the one who fights them already.
            let back = (0..who).find(|other| fights[*other] == Some(who));
            let whom = match back {
                Some(back) if g.bool() => back,
                _ => another(g, who),
            };
            fights[who] = Some(whom);
            steps.push(Step::Begins(who, whom));
        }
        if once(g, 3) {
            steps.push(Step::Hates(who, another(g, who)));
        }
        if once(g, 4) {
            steps.push(Step::Charges(who, another(g, who)));
        }
    }
    let mut is_bound = vec![false; many];
    for who in 0..many {
        let Some(whom) = fights[who] else {
            continue;
        };
        // Whoever is held may lie there too badly hurt to fight back, or fight somebody else since.
        let one_in = if fights[whom] == Some(who) { 3 } else { 6 };
        if !is_bound[who] && !is_bound[whom] && once(g, one_in) {
            is_bound[who] = true;
            is_bound[whom] = true;
            steps.push(Step::Holds(who));
        }
    }
    steps
}

/// Two fight, and the first of them holds the second, who has fallen asleep. That comes about on the way
/// of a charge, and nobody charges who is held.
fn holds_a_sleeper(setting: &mut Setting) -> Vec<Step> {
    setting.flags = RoomFlags(0);
    for one in &mut setting.people[..2] {
        plain(one);
        one.habits.does = [Flight::Stays; 8];
        (one.habits.attacks, one.habits.more_blows) = (1, 0);
    }
    let sleeper = &mut setting.people[1].habits;
    (sleeper.rushes_to, sleeper.dozes) = (Some(Where::Here), true);
    vec![
        Step::Begins(0, 1),
        Step::Begins(1, 0),
        Step::Charges(1, 0),
        Step::Round,
        Step::Holds(0),
    ]
}

/// A draw of this kind and with these bounds.
fn draws(came: &Came, bounds: [i64; 2]) -> usize {
    let is_one = |event: &&Event| matches!(event, Event::Drew(how, has, _) if how == "number" && *has == bounds);
    came.events.iter().filter(is_one).count()
}

/// `APPLY_DRAIN_LIFE` in structs.h.
const DRAINS_LIFE: i8 = 52;

/// Each dose of this poison takes so many hit points.
fn drains(by: i32) -> Change {
    Change {
        on: DRAINS_LIFE,
        by: by.into(),
        flags: AffectFlags::POISON.0.cast_signed(),
    }
}

const OUTCOMES: [(&str, Mark); 13] = [
    ("somebody dies", Mark::Part("death1")),
    ("a special procedure", Mark::Part("special")),
    ("a program of a monster", Mark::Part("fight2")),
    ("a program of an item", Mark::Part("items")),
    (
        "somebody struggles free",
        Mark::Text("as you struggle free"),
    ),
    ("somebody struggles", Mark::Text("You thrash violently")),
    (
        "somebody cannot even struggle",
        Mark::Text("completely immobilized"),
    ),
    (
        "somebody arrives and strikes",
        Mark::Text("sees you, and attacks!"),
    ),
    (
        "somebody arrives, and nobody is there",
        Mark::Text("starts searching for"),
    ),
    ("a god is hated", Mark::Text("Someone hates you")),
    ("somebody breaks a weapon", Mark::Part("scrap")),
    ("somebody flees", Mark::Part("flee")),
    ("somebody comes to their senses", Mark::Text("comes to")),
];
const OFF_HAND: &str = "somebody strikes with the other hand";
const WITHOUT_END: &str = "a missed last blow of the other hand gives more of them";
const TURNS: &str = "somebody turns to another one";
const PARTS: &str = "two who fight are apart";
const LETS_GO: &str = "somebody lets go whom they held";
const HOLDS_THE_DYING: &str = "somebody holds one who cannot fight back";
const TURNS_AWAY: &str = "whoever is held fights somebody else";
const SHAPE: &str = "somebody fights in another shape";
const POISONED: &str = "poison takes hit points";
const TO_THE_LAST: &str = "poison leaves somebody the last hit point";
const LIES: &str = "poison finds somebody who lies there wounded";
const KEEPS: &str = "poison leaves a life saver whole";

#[test]
fn a_whole_round_is_as_in_the_server() {
    let mut outcomes = OUTCOMES.map(|(outcome, _)| outcome).to_vec();
    outcomes.extend([OFF_HAND, WITHOUT_END, TURNS, PARTS, LETS_GO, SHAPE]);
    outcomes.extend([HOLDS_THE_DYING, TURNS_AWAY]);
    outcomes.extend([POISONED, TO_THE_LAST, LIES, KEEPS]);
    let fights = |g: &mut Source| {
        let mut setting = setting(g);
        for one in &mut setting.people {
            gets_habits(g, one);
        }
        // The next dose finds somebody badly hurt, whose life saver it must not break.
        if once(g, 4) {
            let who = g.index(setting.people.len());
            let one = &mut setting.people[who];
            one.hit_points = *g.pick(&[-3, 0, 2, 15]);
            // What somebody has of their own stays here when an item that gives the same breaks, and goes
            // in the server: see FIXES.md. So nobody has it from both.
            if !(setting.things.iter()).any(|thing| thing.by == who && saves_a_life(thing)) {
                one.own.affected = one.own.affected.with(AffectFlags::LIFE_PROT);
            }
            one.under.push((Skill::Poison, drains(300)));
        }
        // Only a weapon strikes from the other hand.
        for thing in &mut setting.things {
            if thing.on == Slot::Held && once(g, 3) {
                thing.kind = ItemKind::Light;
            }
        }
        let mut steps = if once(g, 20) {
            holds_a_sleeper(&mut setting)
        } else {
            let mut steps = beginning(g, &setting);
            somebody_has_a_shape(g, &mut setting, &mut steps);
            steps
        };
        steps.extend(vec![Step::Round; g.int(1..=3)]);
        // In the third nobody has it who does not fight.
        steps.push(Step::Poison(*g.pick(&[0, 55, 11, 297])));
        let choices: Vec<u32> = (0..150).map(|_| g.int(0..100_000)).collect();
        (setting, steps, choices)
    };
    let mut server = server();
    let mut rounds = 0;
    held_in_the_arena(&mut server);
    thrown_in_a_fight(&mut server);
    reaches(&outcomes, 400, fights, |(setting, steps, choices)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &choices);
        let mut people: Vec<Option<Body>> = Vec::new();
        let mut is_bound = vec![false; setting.people.len()];
        for (at, step) in steps.iter().copied().enumerate() {
            let fights = |who: usize| people.get(who)?.as_ref()?.fights;
            // Not everybody has begun, and nobody holds whom they do not fight. Whoever is in another
            // shape now may be asked twice.
            if let Step::Holds(who) = step {
                match fights(who) {
                    Some(whom) if !is_bound[who] && !is_bound[whom] => {
                        (is_bound[who], is_bound[whom]) = (true, true);
                    }
                    _ => continue,
                }
            }
            let theirs = theirs(&mut server, step, fights);
            let ours = ours.does(step);
            assert_eq!(ours, theirs, "{step:?}, {at} of {steps:?}\nin {setting:#?}");
            let then = &ours.then;
            if step == Step::Round {
                rounds += 1;
                for (outcome, mark) in &OUTCOMES {
                    cover(mark.is_in(&ours.events), *outcome);
                }
                sees(&setting, &people, &then.people, &ours);
            }
            if matches!(step, Step::Poison(_)) {
                poisons(&people, &ours);
            }
            people.clone_from(&then.people);
        }
    });
    println!("{rounds} rounds");
}

fn arena() -> Setting {
    let mut one = super::whole::monster();
    one.played = Some(conformance::blow::Played {
        is_god: false,
        flags: PlayerFlags(0),
        wimpy: 0,
        home: 0,
        learned: Vec::new(),
    });
    Setting {
        flags: RoomFlags::ARENA,
        sector: game::world::code::Sector::Inside,
        exits: Vec::new(),
        lead_back: false,
        is_free_for_all: false,
        is_chaos_night: false,
        people: vec![one; 2],
        things: Vec::new(),
    }
}

/// A dose throws a player in a shape from the saddle. The fall delays
/// commands. Only the monster's delay keeps it from using its special and
/// programs. Whichever fights first, its program removes the monster.
fn thrown_in_a_fight(server: &mut conformance::combat::Server) {
    let mut setting = arena();
    setting.people.truncate(1);
    setting.people.resize(4, super::whole::monster());
    setting.people[0].under.push((Skill::Poison, drains(8)));
    let rider = &mut setting.people[1];
    rider.rides = Some(3);
    rider.position = Position::Mounted;
    rider.shape_of = Some(0);
    rider.habits.attacks = 1;
    rider.habits.does[2] = Flight::OtherLeaves;
    let opponent = &mut setting.people[2];
    opponent.flags = MonsterFlags::SPEC;
    opponent.habits.held_back = 7;
    opponent.habits.does[4] = Flight::Leaves;
    setting.people[3].flags = MonsterFlags::STEED;
    // The shape takes the player's movement. Poison counts as a blow to
    // oneself, so exhaustion cuts even this damage to two thirds.
    for (first, last, movement, damage) in [
        (1, 2, i16::MAX, 8),
        (2, 1, i16::MAX, 8),
        (1, 2, 0, 8 * 2 / 3),
        (2, 1, 0, 8 * 2 / 3),
    ] {
        setting.people[0].movement = movement;
        let mut ours = Ours::new(&setting);
        ours.enter(server, &[0; 80]);
        let mut compare = |step| {
            let there = theirs(server, step, |_| None);
            assert_eq!(ours.does(step), there, "{step:?} with {first} first");
            there
        };
        let before = compare(Step::Poison(121));
        let rider = before.then.people[1].as_ref().unwrap();
        assert_eq!(rider.mount, Some(3));
        compare(Step::Begins(last, first));
        compare(Step::Begins(first, last));
        // At pulse 132 the dose and round coincide.
        let during = compare(Step::Poison(132));
        let fallen = during.then.people[1].as_ref().unwrap();
        assert_eq!(fallen.hit_points, rider.hit_points - damage);
        assert_eq!(
            (fallen.mount, fallen.waits, fallen.fights),
            (None, 24, Some(2))
        );
        let after = compare(Step::Round);
        let asked = |name| Mark::Part(name).is_in(&after.events);
        assert!(!asked("special"));
        assert_eq!(asked("health"), first == 1);
        assert_eq!(asked("fight1"), first == 1);
        assert!(!asked("fight2"));
        assert_eq!(asked("items"), first == 2);
        assert!(after.then.people[2].is_none());
        let left = after.then.people[1].as_ref().unwrap();
        assert!(left.fights.is_none() && !left.attacked_first);
    }
}

/// A captive is killed and brought back elsewhere. Only one who fought back
/// stops fighting on death. Otherwise it takes the holder a turn to let go.
fn held_in_the_arena(server: &mut conformance::combat::Server) {
    let setting = arena();
    for fights_back in [false, true] {
        let mut ours = Ours::new(&setting);
        ours.enter(server, &[0; 80]);
        let mut compare = |step| {
            let there = theirs(server, step, |_| Some(1));
            assert_eq!(ours.does(step), there, "{step:?} with reply {fights_back}");
            let holder = there.then.people[0].as_ref().unwrap();
            (holder.fights, holder.holds)
        };
        compare(Step::Begins(0, 1));
        if fights_back {
            compare(Step::Begins(1, 0));
        }
        assert_eq!(compare(Step::Holds(0)), (Some(1), Some(1)));
        let dies = Step::Dies {
            who: 1,
            hit_points: -11,
            is_murdered: false,
        };
        let kept = (!fights_back).then_some(1);
        assert_eq!(compare(dies), (Some(1), kept));
        assert_eq!(compare(Step::Round), (kept, None));
        assert_eq!(compare(Step::Round), (None, None));
    }
}

fn poisons(before: &[Option<Body>], came: &Came) {
    let is_felt = Mark::Text("Poison courses through").is_in(&came.events);
    cover(is_felt, POISONED);
    for (before, now) in before.iter().zip(&came.then.people) {
        let (Some(before), Some(now)) = (before, now) else {
            continue;
        };
        let has_lost = now.hit_points < before.hit_points;
        cover(has_lost && now.hit_points == 1, TO_THE_LAST);
        let is_protected = now.affected[0] & AffectFlags::LIFE_PROT.0.cast_signed() != 0;
        cover(has_lost && now.hit_points == 1 && is_protected, KEEPS);
        let is_poisoned = before.affected[0] & AffectFlags::POISON.0.cast_signed() != 0;
        cover(is_felt && is_poisoned && before.hit_points < 1, LIES);
    }
}

/// What only shows in how all were before and are now.
fn sees(setting: &Setting, before: &[Option<Body>], now: &[Option<Body>], came: &Came) {
    // Whoever struggles to get free draws the same.
    let is_held = before.iter().flatten().any(|one| one.holds.is_some());
    cover(!is_held && draws(came, [1, 100]) > 0, OFF_HAND);
    let turns_away = |(who, one): (usize, &Option<Body>)| {
        let held = before[one.as_ref()?.holds?].as_ref()?;
        Some(held.fights? != who)
    };
    let mut turned = before.iter().enumerate().filter_map(turns_away);
    cover(turned.any(|is_so| is_so), TURNS_AWAY);
    for (who, (before, now)) in before.iter().zip(now).enumerate() {
        let (Some(before), Some(now)) = (before, now) else {
            continue;
        };
        let has_turned =
            before.fights.is_some() && now.fights.is_some() && before.fights != now.fights;
        cover(has_turned, TURNS);
        let lies = now.position <= i64::from(Position::Sleeping as i8);
        cover(
            before.fights.is_some() && now.fights.is_none() && !lies,
            PARTS,
        );
        cover(before.holds.is_some() && now.holds.is_none(), LETS_GO);
        let held = before
            .holds
            .and_then(|whom| came.then.people[whom].as_ref());
        if let Some(held) = held {
            cover(
                now.holds.is_some() && held.fights.is_none(),
                HOLDS_THE_DYING,
            );
        }
        let has_a_shape = setting.people[who].shape_of.is_some();
        cover(has_a_shape && before.fights.is_some(), SHAPE);
        // Whoever is of two classes has one or two of these.
        let is_mixed = setting.people[who].thief > 0;
        cover(
            !is_held && is_mixed && draws(came, [1, 100]) > 2 * setting.people.len(),
            WITHOUT_END,
        );
    }
}

const TO_THE_HATED: &str = "somebody turns to whom they hate";
const UNSEEN: &str = "somebody does not see whom they hate, and turns to who attacks them";
const TO_THE_ATTACKER: &str = "whom they hate has six around them, and somebody else attacks them";
const TO_NOBODY: &str = "all have six around them";

/// The first one strikes the second until those flee, and has blows left. There may be somebody whom
/// they hate and somebody who attacks them, each with a crowd around them.
#[test]
fn whoever_has_lost_their_opponent_turns_to_another_one() {
    let scenes = |g: &mut Source| {
        let mut setting = setting(g);
        setting.things.clear();
        setting.flags = RoomFlags(0);
        let around = [(); 2].map(|()| *g.pick(&[0, 5, 6]));
        let like = setting.people[1].clone();
        setting.people.truncate(2);
        setting.people.resize(4 + around[0] + around[1], like);
        for one in &mut setting.people {
            plain(one);
            one.played = None;
            one.habits = Habits::default();
            one.flags = MonsterFlags(0);
            (one.dice, one.sides) = (1, 2);
            one.damage_bonus = 0;
        }
        let one = &mut setting.people[0];
        (one.habits.attacks, one.hit_bonus) = (5, 40);
        let weak = &mut setting.people[1];
        (weak.hit_points, weak.flags) = (50, MonsterFlags::WIMPY);
        weak.flight = Flight::Leaves;
        let is_hidden = once(g, 4);
        if is_hidden {
            setting.people[2].own.affected = AffectFlags::INVISIBLE;
        }
        let mut steps = vec![Step::Hates(0, 2), Step::Begins(3, 0)];
        let crowd = (0..around[0] + around[1]).map(|who| {
            let whom = if who < around[0] { 2 } else { 3 };
            Step::Begins(4 + who, whom)
        });
        steps.extend(crowd);
        steps.extend([Step::Begins(0, 1), Step::Round]);
        (setting, steps, around, is_hidden)
    };
    let mut server = server();
    let outcomes = [TO_THE_HATED, UNSEEN, TO_THE_ATTACKER, TO_NOBODY];
    reaches(&outcomes, 200, scenes, |scene| {
        let (setting, steps, around, is_hidden) = scene;
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[]);
        let mut now = None;
        for step in steps {
            let theirs = theirs(&mut server, step, |_| None);
            let ours = ours.does(step);
            assert_eq!(ours, theirs, "{step:?} with {around:?} in {setting:#?}");
            now = Some(ours.then);
        }
        let Some(now) = now.filter(|now| now.people[1].is_none()) else {
            return;
        };
        let fights = now.people[0].as_ref().and_then(|one| one.fights);
        cover(fights == Some(2), TO_THE_HATED);
        cover(is_hidden && around[0] < 6 && fights == Some(3), UNSEEN);
        let is_full = !is_hidden && around[0] == 6;
        cover(is_full && fights == Some(3), TO_THE_ATTACKER);
        cover(around == [6, 6] && fights.is_none(), TO_NOBODY);
    });
}

/// How somebody is when the time has come to charge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Now {
    Stands,
    Sits,
    Fallen,
    Sleeps,
    Paralysed,
    /// Somebody holds them.
    Held,
    /// On the way they fall asleep.
    Dozes,
}

const CHARGERS: [(Now, &str); 7] = [
    (Now::Stands, "somebody charges who stands"),
    (Now::Sits, "somebody gets up and charges"),
    (Now::Fallen, "somebody has fallen, and does not charge"),
    (Now::Sleeps, "somebody sleeps, and does not charge"),
    (Now::Paralysed, "somebody is paralysed, and does not charge"),
    (Now::Held, "somebody is held, and does not charge"),
    (Now::Dozes, "somebody falls asleep on the way"),
];

/// This was wrong in the server, once in some hundreds of the rounds above: `0249` in compat/. So it
/// has scenes of its own.
#[test]
fn whoever_cannot_run_forgets_the_charge() {
    let outcomes = CHARGERS.map(|(_, outcome)| outcome);
    let scenes = |g: &mut Source| {
        let mut setting = setting(g);
        setting.things.clear();
        // Neither dark nor peaceful.
        setting.flags = RoomFlags(0);
        let now = g.pick(&CHARGERS).0;
        for one in &mut setting.people {
            plain(one);
            one.habits = Habits::default();
        }
        let to = *g.pick(&[Where::Here, Where::Near]);
        let whom = *g.pick(&[Where::Here, Where::Near]);
        // A player reads who comes for them, and a monster hunts who is not there.
        setting.people[1].at = whom;
        setting.people[1].played = Some(played(g));
        let one = &mut setting.people[0];
        one.played = None;
        one.habits.rushes_to = Some(to);
        one.habits.dozes = now == Now::Dozes;
        match now {
            Now::Sits => one.hit_points = *g.pick(&[300, 150, 50]),
            Now::Fallen => one.hit_points = g.int(-9..=0),
            Now::Paralysed => one.own.affected = AffectFlags::PARALYSIS,
            _ => {}
        }
        one.position = match now {
            Now::Sits => *g.pick(&[Position::Sitting, Position::Resting]),
            Now::Fallen => Position::Stunned,
            Now::Sleeps => Position::Sleeping,
            _ => Position::Standing,
        };
        let mut steps = vec![Step::Charges(0, 1)];
        if now == Now::Held {
            let holder = setting.people[1].clone();
            setting.people.push(holder);
            let holder = setting.people.len() - 1;
            setting.people[holder].at = Where::Here;
            // Few get out of the grip of somebody so good at it, and only shifters are.
            let holds = &mut setting.people[holder];
            holds.others.push((Class::Shifter, 110));
            if let Some(played) = &mut holds.played {
                played.learned.push((Skill::Bind, 100));
            }
            let holds = [
                Step::Begins(0, holder),
                Step::Begins(holder, 0),
                Step::Holds(holder),
            ];
            steps.extend(holds);
        }
        steps.push(Step::Round);
        (setting, steps, now)
    };
    let mut server = server();
    reaches(&outcomes, 200, scenes, |(setting, steps, now)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[]);
        let mut came = None;
        for step in steps {
            // Only who holds the first one is asked for, and they fight them.
            let theirs = theirs(&mut server, step, |_| Some(0));
            let ours = ours.does(step);
            assert_eq!(ours, theirs, "{step:?} of {now:?} in {setting:#?}");
            came = Some(ours);
        }
        let came = came.unwrap();
        let then = &came.then;
        let runs = Mark::Part("move").is_in(&came.events);
        let strikes = Mark::Text("sees you, and attacks!").is_in(&came.events);
        let hunts = then.people[0].as_ref().unwrap().roams;
        // Whoever has struggled free first can run like anybody else.
        let is_free =
            now == Now::Held && then.people.iter().flatten().all(|one| one.holds.is_none());
        let can_run = is_free || [Now::Stands, Now::Sits, Now::Dozes].contains(&now);
        assert_eq!(runs, can_run, "{now:?}");
        assert_eq!(strikes || hunts, can_run && now != Now::Dozes, "{now:?}");
        assert!(then.charging.is_empty(), "all charges are over");
        let outcome = CHARGERS.iter().find(|(one, _)| *one == now);
        cover(!is_free, outcome.unwrap().1);
    });
}
