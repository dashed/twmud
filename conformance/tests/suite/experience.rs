//! What somebody learns and forgets, in the C++ server (`drive/combat.c`) and in the `World` of `game`:
//! one gain, one loss, one death, and one kill by a group.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::combat::{Answer, Event, Server};
use conformance::compile::{Build, driver};
use conformance::reward::{
    Body, LEAST_WORTH, Member, Victim, handed_over_in_cpp, handed_over_in_rust, kill_in_cpp,
    kill_in_rust, life_in_rust,
};
use ephyra::Source;
use game::class::{Class, Levels};
use rules::experience::{self, Learned};

use crate::{cover, reaches};

const CLASSES: usize = Class::ALL.len();
const COLORED: &str = "tell_colored";

fn server() -> Server {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    Server::new(PROGRAM.get_or_init(|| driver("combat", Build::Normal)))
}

/// Somebody alone in a room, of these levels.
fn somebody(server: &mut Server, levels: Levels, experience: i64) {
    for request in ["new", "room 0 0", "character 0"] {
        server.set(request);
    }
    for (class, level) in levels.0.into_iter().enumerate() {
        server.set(format_args!("be 0 level_{class} {level}"));
    }
    server.set(format_args!("be 0 experience {experience}"));
}

/// Whom somebody is with when they learn something.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Company {
    /// Or somebody whom they follow or lead, but not as a group.
    Nobody,
    Group,
}

/// What somebody reads who learns this much, but for the titles of their next levels.
fn text(learned: Learned, company: Company) -> Vec<String> {
    let (gets, limits) = match company {
        Company::Nobody => (
            "You get",
            "Due to a maximum of 300k exp per kill and/or reaching maximum experience,",
        ),
        Company::Group => (
            "You get your share of",
            "Due to maximum of 300k exp per share and/or to reaching maximum exp.",
        ),
    };
    let Learned { gained, wasted, .. } = learned;
    let mut lines = vec![format!("$Cw{gets}$CG {gained}$Cw experience.$CN\n\r")];
    if wasted > 0 {
        lines.push(format!(
            "  {limits}\n\r  You lost$CY {wasted}$CN experience.\n\r"
        ));
    }
    if learned.full {
        let line = "$CGYou must go gain before you can gain any more experience.$CN\n\r";
        lines.push(line.to_owned());
    }
    lines
}

/// Whom one of these people is with.
fn company(people: &[Member], who: usize) -> Company {
    let follows = |one: &Member| one.follows;
    let is_with_others = if who == 0 {
        people[1..].iter().any(follows)
    } else {
        people[who].follows
    };
    if is_with_others && people[who].is_grouped {
        Company::Group
    } else {
        Company::Nobody
    }
}

fn read(answer: &Answer, who: usize) -> Vec<String> {
    let told = answer.events.iter().filter_map(|event| match event {
        Event::Told(how, Some(one), text) if how == COLORED && *one == who => Some(text.clone()),
        _ => None,
    });
    // Of titles, and of who killed how many players.
    let others = [
        "$CgYou have received enough exp",
        "$Cg  Or a",
        "You just gained $CW1$CN pkill point.",
    ];
    let is_other = |line: &String| others.iter().any(|other| line.starts_with(other));
    told.filter(|line| !is_other(line)).collect()
}

/// `exp_table`, entry by entry: what stops somebody of each level from learning more is the sum for
/// their next two levels, and what a death leaves is one less than for the next one.
#[test]
fn every_level_needs_as_much_as_in_the_server() {
    let mut server = server();
    for level in 1..u8::MAX {
        let levels = Levels::one(Class::Warrior, level);
        let limit = experience::limit(levels.learner());
        somebody(&mut server, levels, limit);
        let full = server.does("gain 0 1");
        assert_eq!(full.seen.body(0).experience, limit - 1, "level {level}");
        assert!(read(&full, 0).len() > 1, "level {level} can learn more");
        somebody(&mut server, levels, limit - 3);
        let more = server.does("gain 0 1");
        assert!(more.seen.body(0).experience > limit - 3, "level {level}");

        somebody(&mut server, levels, limit);
        let dead = server.does("die 0");
        let left = experience::after_death(limit, levels.learner());
        assert_eq!(dead.parts("dead"), [[0, left]], "level {level}");
    }
}

const FULL: &str = "somebody is full";
const JUST_FULL: &str = "one point less, and somebody could learn more";
const AT_THE_LIMIT: &str = "somebody has exactly as much as they may";
const TOO_MUCH: &str = "too much at once, and too much in all";
const TWO: &str = "of two classes";
const MANY: &str = "of three classes or more";
const BEGINNER: &str = "a beginner";
const ALL_LOST: &str = "a death costs everything";
const ONE_LESS: &str = "a death costs what is above the next level";

/// Levels of some classes, what somebody has, and what they gain: anything, or what brings them to
/// about as much as they may have, or more than anybody gets at once.
fn a_gain(g: &mut Source) -> (Levels, i64, i32) {
    let mut levels = Levels::default();
    let highest = [6, 60, 125][g.int(0..=2_usize)];
    for _ in 0..g.int(1..=4) {
        levels.0[g.int(0..CLASSES)] = g.int(1..=highest);
    }
    let limit = experience::limit(levels.learner());
    let most = i32::try_from(limit.min(1_000_000_000)).unwrap();
    let by = match g.int(0..4) {
        // Twice as much, for a beginner, is more than an int of the server holds. Nobody gives more.
        0 => g.int(1_000_000_000..=i32::MAX / 2),
        _ => g.int(0..=most),
    };
    let gained = experience::learned(0, levels.learner(), by).gained;
    let before = match g.int(0..4) {
        0 => (limit - gained + g.int(-1..=2_i64)).max(0),
        _ => g.int(0..limit),
    };
    (levels, before, by)
}

#[test]
fn everybody_learns_and_forgets_as_in_the_server() {
    let mut server = server();
    let outcomes = [
        FULL,
        JUST_FULL,
        AT_THE_LIMIT,
        TOO_MUCH,
        TWO,
        MANY,
        BEGINNER,
        ALL_LOST,
        ONE_LESS,
    ];
    reaches(&outcomes, 400, a_gain, |(levels, before, by)| {
        let (learned, lost, dead) = life_in_rust(levels, before, by);
        somebody(&mut server, levels, before);
        let theirs = server.does(format_args!("gain 0 {by}"));
        assert_eq!(theirs.seen.body(0).experience, learned.experience);
        assert_eq!(read(&theirs, 0), text(learned, Company::Nobody));
        let theirs = server.does(format_args!("gain 0 {}", -by));
        assert_eq!(theirs.seen.body(0).experience, lost);
        somebody(&mut server, levels, before);
        assert_eq!(server.does("die 0").parts("dead"), [[0, dead]]);

        let of = levels.learner();
        let limit = experience::limit(of);
        cover(learned.full, FULL);
        cover(before + learned.gained == limit + 1, JUST_FULL);
        cover(before + learned.gained == limit, AT_THE_LIMIT);
        cover(
            learned.full && experience::learned(0, of, by).wasted > 0,
            TOO_MUCH,
        );
        cover(of.classes() == 2, TWO);
        cover(of.classes() > 2, MANY);
        cover(of.highest() < 5, BEGINNER);
        cover(dead == 0 && before > 0, ALL_LOST);
        cover(0 < dead && dead < before, ONE_LESS);
    });
}

/// Whoever kills reads how much they learn, whomever they are with. Each time the leader is 0.
#[test]
fn everybody_reads_how_much_they_learn() {
    let gains = |follows, is_grouped, killer: usize| {
        let mut server = server();
        let member = |follows| Member {
            levels: Levels::one(Class::Warrior, 20),
            body: Body::Player,
            is_god: false,
            is_grouped,
            is_there: true,
            follows,
        };
        let people = [member(false), member(follows)];
        let victim = Victim {
            body: Body::Monster,
            experience: 90,
        };
        let answer = kill_in_cpp(&mut server, &people, &[1_000; 2], killer, victim);
        read(&answer, killer).concat()
    };
    let alone = "$CwYou get$CG 90$Cw experience.$CN\n\r";
    for (who, follows, killer) in [
        ("somebody alone", false, 0),
        ("a follower without a group", true, 1),
        ("a leader without a group", true, 0),
    ] {
        assert_eq!(gains(follows, false, killer), alone, "{who}");
    }
    for killer in [0, 1] {
        let share = gains(true, true, killer);
        assert!(share.starts_with("$CwYou get your share of$CG "), "{share}");
    }
}

const ALONE: &str = "somebody kills alone";
const FOLLOWS: &str = "somebody kills who follows, but is in no group";
const LEADS: &str = "somebody kills who leads, but is in no group";
const NOBODY_ELSE: &str = "a leader is in a group without anybody";
const SHARED: &str = "a group shares";
const LOWER: &str = "somebody gets less for their level";
const ELSEWHERE: &str = "the leader is somewhere else";
/// What such a group lost everything by, before patch 0140.
const HUGE: &str = "a group gets more than an int holds";
const TAMED: &str = "a monster leads";
const SHAPED: &str = "a player in the shape of a monster learns";
const GOD: &str = "a god has a part in it";
const MURDER: &str = "a player dies";

/// The most that a monster in the files can be worth: an Avatar with all the hit points it can get.
const MOST_WORTH: i64 = 34_862_400;

fn a_kill(g: &mut Source) -> (Vec<Member>, usize, Victim) {
    // A large group against something great, or anybody against anybody. Most are there and belong
    // to the group.
    let is_large = g.int(0..=2) == 0;
    let (people, few, least, most) = if is_large {
        (g.int(14..=18), 40, MOST_WORTH / 2, MOST_WORTH)
    } else {
        let most = [1_000, 300_000, MOST_WORTH][g.int(0..=2_usize)];
        (g.int(1..=18), 5, LEAST_WORTH, most)
    };
    let mostly = |g: &mut Source| g.int(0..=few) > 0;
    let member = |g: &mut Source| {
        let body = match (mostly(g), g.int(0..=9)) {
            (false, _) => Body::Monster,
            (true, 0) => Body::Shape,
            (true, _) => Body::Player,
        };
        let mut levels = Levels::one(Class::Warrior, g.int(1..=125));
        if body == Body::Player && g.bool() {
            levels.0[g.int(0..CLASSES)] = g.int(1..=125);
        }
        Member {
            levels,
            body,
            is_god: body == Body::Player && g.int(0..=19) == 0,
            is_grouped: mostly(g),
            is_there: mostly(g),
            follows: mostly(g),
        }
    };
    let people: Vec<Member> = (0..people).map(|_| member(g)).collect();
    let killer = g.int(0..people.len());
    let victim = Victim {
        body: if !is_large && g.int(0..=7) == 0 {
            Body::Player
        } else {
            Body::Monster
        },
        experience: g.int(least..=most),
    };
    (people, killer, victim)
}

/// Who gets how much for a kill, in which order, what they keep of it, and what they read.
#[test]
fn a_group_shares_as_in_the_server() {
    let mut server = server();
    let outcomes = [
        ALONE,
        FOLLOWS,
        LEADS,
        NOBODY_ELSE,
        SHARED,
        LOWER,
        ELSEWHERE,
        HUGE,
        TAMED,
        SHAPED,
        GOD,
        MURDER,
    ];
    reaches(&outcomes, 400, a_kill, |(people, killer, victim)| {
        let ours = kill_in_rust(&people, killer, victim);
        let theirs = kill_in_cpp(&mut server, &people, &ours.before, killer, victim);
        let gains = theirs.parts("experience");
        let order: Vec<_> = gains.iter().map(|gain| gain[0]).collect();
        let ours_in_order = ours.parts.iter().map(|part| part.0 as i64);
        assert_eq!(order, ours_in_order.collect::<Vec<_>>());
        for (who, one) in people.iter().enumerate() {
            let part = ours.parts.iter().find(|part| part.0 == who);
            let learned = part.and_then(|part| part.1);
            assert_eq!(
                learned.is_some(),
                part.is_some() && one.body.plays() && !one.is_god
            );
            let has = learned.map_or(ours.before[who], |learned| learned.experience);
            assert_eq!(theirs.seen.body(who).experience, has);
            let expected = learned.map(|learned| text(learned, company(&people, who)));
            assert_eq!(read(&theirs, who), expected.unwrap_or_default());
        }

        let has_part = |is: fn(&Member) -> bool| {
            let mut parts = ours.parts.iter();
            parts.any(|part| is(&people[part.0]))
        };
        let shares: BTreeSet<_> = gains.iter().map(|gain| gain[1]).collect();
        let is_shared = gains.len() > 1;
        let is_grouped = people[killer].is_grouped;
        cover(gains.len() == 1 && !is_grouped, ALONE);
        let learns = people[killer].body.plays() && !people[killer].is_god && !gains.is_empty();
        let has_company = learns && !is_grouped;
        cover(has_company && killer > 0 && people[killer].follows, FOLLOWS);
        let leads = killer == 0 && people[1..].iter().any(|one| one.follows);
        cover(has_company && leads, LEADS);
        cover(is_grouped && gains.len() == 1, NOBODY_ELSE);
        cover(is_shared, SHARED);
        cover(is_shared && shares.len() > 1, LOWER);
        cover(is_shared && !order.contains(&0), ELSEWHERE);
        let plays = |part: &&(usize, _)| people[part.0].body.plays();
        let players = ours.parts.iter().filter(plays).count() as i64;
        let sum = victim.experience * (players * players - players + 4) / 3;
        cover(is_shared && sum > i64::from(i32::MAX), HUGE);
        let leader = &people[0];
        cover(is_shared && !leader.body.plays() && leader.is_there, TAMED);
        cover(has_part(|one| one.body == Body::Shape), SHAPED);
        cover(has_part(|one| one.is_god), GOD);
        cover(victim.body == Body::Player, MURDER);
        assert!(victim.body == Body::Monster || gains.is_empty());
    });
}

/// Ann and a pet are in the group of Ben, and then Ben goes over to the group of Cat. Before patch
/// 0214 Ben still had a part in what Ann killed, and Ann had none in what Ben did.
#[test]
fn who_shares_with_somebody_has_a_part_of_theirs() {
    let mut server = server();
    let [cat, ben, ann, pet] = [0, 1, 2, 3];
    let parts = [cat, ben, ann, pet].map(|killer| {
        let ours = handed_over_in_rust(killer);
        (ours, handed_over_in_cpp(&mut server, killer))
    });
    // What the pet kills is for Ben.
    let expected = [vec![cat, ben], vec![cat, ben], vec![ann], vec![ben]];
    assert_eq!(parts, expected.map(|parts| (parts.clone(), parts)));
}
