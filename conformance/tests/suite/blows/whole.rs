//! A blow from its first draw to its last, in the server and in `game::fight`.

use conformance::blow::{
    Body, Bond, Estate, Flight, HUMAN, Habits, Ours, Person, Played, Setting, Step, Thing, Where,
    theirs,
};
use conformance::combat::Event;
use ephyra::Source;
use game::effects::change::{Change, Flags};
use game::effects::lasting::Hands;
use game::effects::numbers::Strength;
use game::fight::{Blow, Breath, Means, Strike};
use game::skills::{Aura, Skill};
use game::slot::Slot;
use game::world::code::{ItemKind, Sector};
use game::world::flags::{
    AffectFlags, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
};
use game::world::template::{Effect, Immunity};
use rules::flags::Immunities;
use rules::position::Position;

use super::server;
use crate::{cover, reaches};

/// What a fight looks at, of the first word of flags. A shield counts as often as all others.
const FIRST: [AffectFlags; 13] = [
    AffectFlags::BLIND,
    AffectFlags::INVISIBLE,
    AffectFlags::DETECT_INVISIBLE,
    AffectFlags::SANCTUARY,
    AffectFlags::PARALYSIS,
    AffectFlags::BERSERK,
    AffectFlags::ILLUSION,
    AffectFlags::SLEEP,
    AffectFlags::DODGE,
    AffectFlags::SNEAK,
    AffectFlags::HIDE,
    AffectFlags::FIRESHIELD,
    AffectFlags::LIFE_PROT,
];

const SECOND: [MoreAffectFlags; 10] = [
    MoreAffectFlags::DESPAIR,
    MoreAffectFlags::TOLERANCE,
    MoreAffectFlags::ELECSHIELD,
    MoreAffectFlags::COLDSHIELD,
    MoreAffectFlags::POISONSHIELD,
    MoreAffectFlags::ENERGYSHIELD,
    MoreAffectFlags::ACIDSHIELD,
    MoreAffectFlags::VAMPSHIELD,
    MoreAffectFlags::MANASHIELD,
    MoreAffectFlags::MOVESHIELD,
];

/// What gives such a flag for a while, and goes when somebody strikes or stops fighting.
const PASSING: [(Skill, AffectFlags); 8] = [
    (Skill::Invisibility, AffectFlags::INVISIBLE),
    (Skill::Sneak, AffectFlags::SNEAK),
    (Skill::Hide, AffectFlags::HIDE),
    (Skill::ChameleonSkin, AffectFlags::HIDE),
    (Skill::Camouflage, AffectFlags::HIDE),
    (Skill::Sleep, AffectFlags::SLEEP),
    (Skill::Berserk, AffectFlags::BERSERK),
    (Skill::Web, AffectFlags(0)),
];

/// `APPLY_*`
const HIT_BONUS: i16 = 18;
const FLAGS: i16 = 29;
const SPELL: i16 = 30;
const HIT_AND_DAMAGE: i16 = 40;

/// Once in so many times.
pub(super) fn once(g: &mut Source, times: u32) -> bool {
    g.int(0..times) == 0
}

pub(super) fn played(g: &mut Source) -> Played {
    let mut flags = PlayerFlags(0);
    for flag in [
        PlayerFlags::COLOR,
        PlayerFlags::SHOW_DAM,
        PlayerFlags::WIMPY,
        PlayerFlags::AUTOGOLD,
    ] {
        if g.bool() {
            flags = flags.with(flag);
        }
    }
    for flag in [
        PlayerFlags::PKILLER,
        PlayerFlags::LOSER,
        PlayerFlags::THIEF,
        PlayerFlags::AUTOLOOT,
    ] {
        if once(g, 5) {
            flags = flags.with(flag);
        }
    }
    Played {
        is_god: once(g, 12),
        flags,
        wimpy: *g.pick(&[0, 0, 10, 60]),
        // The temple by default, the room next door, or one that is not there.
        home: *g.pick(&[0, 3003, 9]),
        learned: vec![
            (Skill::ShieldBlock, *g.pick(&[0, 50])),
            (Skill::Dodge, *g.pick(&[0, 40, 100])),
            (Skill::BlindFighting, *g.pick(&[0, 50])),
            // A blow makes it harder, by as much as it does.
            (Skill::Ride, *g.pick(&[0, 60, 95, 150, 255])),
        ],
    }
}

fn immunity(g: &mut Source) -> Immunity {
    let mut some = || match once(g, 4) {
        true => Immunities(1 << g.int(0..Immunities::BARD.0.trailing_zeros())),
        false => Immunities(0),
    };
    Immunity {
        resistant: some(),
        immune: some(),
        susceptible: some(),
    }
}

fn own(g: &mut Source) -> Flags {
    let mut own = Flags {
        immunity: immunity(g),
        ..Flags::NONE
    };
    for _ in 0..g.int(0..3) {
        own.affected = own.affected.with(*g.pick(&FIRST));
    }
    for _ in 0..g.int(0..3) {
        own.more = own.more.with(*g.pick(&SECOND));
    }
    if once(g, 6) {
        own.affected = own.affected.with(AffectFlags::ILLUSION);
    }
    own
}

fn person(g: &mut Source, who: usize, mounts: &mut Vec<usize>) -> Person {
    let played = (g.int(0..3) > 0).then(|| played(g));
    let most_hit_points = g.int(20..=300);
    let hit_points = match g.int(0..8) {
        0..3 => most_hit_points,
        3..5 => g.int(1..=most_hit_points / 4),
        5 => g.int(-5..=0),
        _ => g.int(1..=most_hit_points),
    };
    let rides = (who > 0 && !mounts.is_empty() && once(g, 4)).then(|| {
        let which = g.index(mounts.len());
        mounts.remove(which)
    });
    mounts.push(who);
    let under = (0..g.int(0..3)).map(|_| {
        let (of, flags) = *g.pick(&PASSING);
        let change = Change {
            on: 0,
            by: 0,
            flags: flags.0.cast_signed(),
        };
        (of, change)
    });
    Person {
        under: under.collect(),
        at: if once(g, 15) {
            Where::Near
        } else {
            Where::Here
        },
        warrior: *g.pick(&[1, 9, 10, 19, 20, 35, 50, 60]),
        thief: if played.is_some() {
            *g.pick(&[0, 9, 20, 58])
        } else {
            0
        },
        others: Vec::new(),
        race: HUMAN,
        flags: match g.int(0..14) {
            0..5 => MonsterFlags::WIMPY,
            5 => MonsterFlags::IMMORTAL,
            6 | 7 => MonsterFlags::SCAVENGER,
            _ => MonsterFlags(0),
        },
        most_hit_points,
        hit_points,
        mana: *g.pick(&[-300, 0, 20, 100, 100]),
        movement: *g.pick(&[-300, 0, 3, 150, 150, 150]),
        position: match rides {
            Some(_) => Position::Mounted,
            None => *g.pick(&[
                Position::Standing,
                Position::Standing,
                Position::Standing,
                Position::Sitting,
                Position::Resting,
                Position::Sleeping,
            ]),
        },
        strength: Strength {
            points: g.int(3..=25),
            percent: g.int(0..=100),
        },
        dexterity: g.int(3..=25),
        armor: g.int(-10..=10),
        hit_bonus: *g.pick(&[-10, 0, 10, 40]),
        damage_bonus: *g.pick(&[-20, 0, 5, 40]),
        dice: g.int(0..=4),
        sides: g.int(0..=10),
        bare_hands: g
            .bool()
            .then(|| *g.pick(&[Hands::Hammers, Hands::Blades, Hands::Lances, Hands::Claws])),
        own: own(g),
        follows: (who > 0 && once(g, 4)).then(|| g.index(who)),
        bond: Bond::Follows,
        rides,
        flight: match g.int(0..5) {
            0 => Flight::Leaves,
            1 => Flight::OtherLeaves,
            2 => Flight::Stays,
            _ => Flight::Gets(Where::Near),
        },
        habits: Habits {
            does: dies_with(g),
            ..Habits::default()
        },
        estate: Estate {
            experience: *g.pick(&[0, 90, 6_000, 400_000]),
            hears_no_shouts: once(g, 5),
            ..Estate::default()
        },
        shape_of: None,
        played,
    }
}

/// What a skill set stays in the Rust game when an effect or an item ends that gives the same, and
/// goes in the server. FIXES.md has a row for it, and `effects::tables::what_a_skill_set_stays`
/// shows it. So no player here has a flag from both.
pub(super) fn no_flag_from_both(people: &mut [Person], things: &[Thing]) {
    for (who, person) in people.iter_mut().enumerate() {
        if person.played.is_none() {
            continue;
        }
        let spells = person.under.iter().map(|(_, change)| change.flags);
        let worn = things.iter().filter(|thing| thing.by == who);
        let worn = worn.flat_map(|thing| &thing.effects);
        let worn = worn.filter(|effect| effect.on == FLAGS);
        let given = spells.chain(worn.map(|effect| effect.by));
        for flags in given {
            let own = person.own.affected.0;
            person.own.affected = AffectFlags(own & !flags.cast_unsigned());
        }
    }
}

/// Now and then a player is in the body of a monster, where they do all that they would have done, and
/// others do to them. Whoever they are is alone. Gives back who, and the monster.
pub(super) fn somebody_has_a_shape(
    g: &mut Source,
    setting: &mut Setting,
    steps: &mut Vec<Step>,
) -> Option<[usize; 2]> {
    let people = &setting.people;
    // The body may have followers. The first ones come when somebody is in it, as with a charm.
    let is_alone = |who: &usize| {
        let is = &people[*who];
        let has = |other: &Person| {
            other.rides == Some(*who) || is.played.is_some() && other.follows == Some(*who)
        };
        is.follows.is_none() && is.rides.is_none() && !people.iter().any(has)
    };
    let alone = (0..people.len()).filter(is_alone);
    let (players, monsters): (Vec<_>, Vec<_>) =
        alone.partition(|who| people[*who].played.is_some());
    if players.is_empty() || monsters.is_empty() || !once(g, 2) {
        return None;
    }
    let two = [*g.pick(&players), *g.pick(&monsters)];
    is_in_a_shape(setting, steps, two);
    Some(two)
}

/// The first of the two is in the body of the second, and does all there that they would have done.
/// Both are alone.
pub(super) fn is_in_a_shape(setting: &mut Setting, steps: &mut Vec<Step>, [own, body]: [usize; 2]) {
    takes_shape(&mut setting.people, own, body);
    let mut begun = Vec::new();
    steps.retain(|step| {
        let (two, begins) = match step {
            Step::Begins(who, whom) => ((*who, *whom), true),
            Step::Hates(who, whom) => ((*who, *whom), false),
            Step::Charges(who, whom) => ((*who, *whom), false),
            Step::Strikes(_, who, whom)
            | Step::Hurts(who, whom, ..)
            | Step::Shoots(who, whom, ..) => {
                return ![(own, body), (body, own)].contains(&(*who, *whom));
            }
            _ => return true,
        };
        let is_new = two.0 != body && (!begins || !begun.contains(&two.0));
        begun.push(two.0);
        is_new && two != (own, body)
    });
    for step in steps {
        *step = step.with(|who| if who == own { body } else { who });
    }
}

fn takes_shape(people: &mut [Person], own: usize, body: usize) {
    let at = people[own].at;
    let is = &mut people[body];
    (is.at, is.shape_of) = (at, Some(own));
    // It has just been made for them, and is under nothing yet.
    is.under.clear();
    is.flags = MonsterFlags(is.flags.0 & !(MonsterFlags::SPEC.0 | MonsterFlags::IMMORTAL.0));
    is.hit_points = is.most_hit_points;
    is.position = Position::Standing;
    // Nobody takes a shape who is badly hurt, and the own body waits as it was then.
    let is = &mut people[own];
    is.hit_points = is.hit_points.max(1);
}

/// Now and then a program takes one of the two out of the game when somebody kills somebody.
pub(super) fn dies_with(g: &mut Source) -> [Flight; 8] {
    let mut does = [Flight::Stays; 8];
    for program in &mut does[5..] {
        *program = match g.int(0..15) {
            0 => Flight::Leaves,
            1 => Flight::OtherLeaves,
            2 => Flight::Gets(Where::Near),
            _ => Flight::Stays,
        };
    }
    does
}

/// Whether it breaks in place of whoever wears it.
pub(super) fn saves_a_life(thing: &Thing) -> bool {
    let gives =
        |effect: &Effect| effect.on == FLAGS && effect.by == AffectFlags::LIFE_PROT.0.cast_signed();
    thing.effects.iter().any(gives)
}

fn weapon(g: &mut Source, by: usize, on: Slot, comes_last: bool) -> Thing {
    let mut effects = Vec::new();
    for _ in 0..g.int(0..3) {
        effects.push(match g.int(0..5) {
            0 => Effect {
                on: HIT_BONUS,
                by: g.int(-1..=4),
            },
            1 => Effect {
                on: HIT_AND_DAMAGE,
                by: g.int(-1..=4),
            },
            2 => Effect { on: SPELL, by: 0 },
            _ => Effect {
                on: SPELL,
                by: *g.pick(&[5, 32]),
            },
        });
    }
    let sides = if once(g, 8) { 0 } else { g.int(1..=10) };
    Thing {
        by,
        on,
        kind: if once(g, 8) {
            ItemKind::Light
        } else {
            ItemKind::Weapon
        },
        values: [0, g.int(1..=5), sides, g.int(0..=13)],
        weight: g.int(1..=30),
        flags: if once(g, 5) {
            ItemFlags::BRITTLE
        } else {
            ItemFlags(0)
        },
        is_kept: once(g, 6),
        falls: false,
        rent: 0,
        effects,
        comes_last,
    }
}

pub(super) fn setting(g: &mut Source) -> Setting {
    let mut mounts = Vec::new();
    let many = g.int(2..=4);
    let mut people: Vec<Person> = (0..many).map(|who| person(g, who, &mut mounts)).collect();
    let mut things = Vec::new();
    for (by, person) in people.iter().enumerate() {
        for (on, times) in [(Slot::Wielded, 2), (Slot::Held, 3)] {
            if once(g, times) {
                let comes_last = person.played.is_none() && g.bool();
                things.push(weapon(g, by, on, comes_last));
            }
        }
        for (on, times) in [(Slot::Shield, 2), (Slot::Body, 3), (Slot::Head, 5)] {
            if !once(g, times) {
                continue;
            }
            let saves = Effect {
                on: FLAGS,
                by: AffectFlags::LIFE_PROT.0.cast_signed(),
            };
            things.push(Thing {
                by,
                on,
                kind: ItemKind::Armor,
                values: [g.int(0..=5), 0, 0, 0],
                weight: 1,
                flags: match g.int(0..6) {
                    0 => ItemFlags::BRITTLE,
                    1 => ItemFlags::NODROP,
                    _ => ItemFlags(0),
                },
                is_kept: once(g, 6),
                falls: false,
                rent: 0,
                effects: if on != Slot::Shield && g.bool() {
                    vec![saves]
                } else {
                    Vec::new()
                },
                comes_last: false,
            });
        }
    }
    no_flag_from_both(&mut people, &things);
    Setting {
        flags: match g.int(0..15) {
            0 => RoomFlags::PEACEFUL,
            1..4 => RoomFlags::NO_MAGIC,
            4 | 5 => RoomFlags::ARENA,
            _ => RoomFlags(0),
        },
        sector: *g.pick(&[Sector::Inside, Sector::Field, Sector::Underwater]),
        exits: Vec::new(),
        lead_back: false,
        is_free_for_all: once(g, 4),
        is_chaos_night: false,
        people,
        things,
    }
}

fn means(g: &mut Source) -> Means {
    match g.int(0..10) {
        0..4 => Means::Strike(*g.pick(&Strike::ALL)),
        4 => Means::Breath(*g.pick(&[Breath::Fire, Breath::Frost, Breath::PoisonGas])),
        5 => Means::Suffering,
        6 => Means::Skill(Skill::Poison),
        7 => Means::Skill(Skill::Pulse),
        _ => Means::Skill(*g.pick(Skill::ALL)),
    }
}

fn steps(g: &mut Source, people: &[Person]) -> Vec<Step> {
    let many = people.len();
    let two = |g: &mut Source| {
        let who = g.index(many);
        // Now and then themselves.
        let other = if once(g, 20) {
            who
        } else {
            (who + g.int(1..many)) % many
        };
        (who, other)
    };
    let mut steps = Vec::new();
    for _ in 0..g.int(0..=many) {
        let (who, whom) = two(g);
        if who != whom {
            steps.push(Step::Begins(who, whom));
        }
    }
    for _ in 0..g.int(1..=4) {
        let (by, who) = two(g);
        let points = |g: &mut Source| match g.int(0..5) {
            0 => 0,
            1 => g.int(-2..=2),
            _ => g.int(1..=150),
        };
        steps.push(match g.int(0..10) {
            0 => Step::Stops(by),
            1..3 => Step::Hurts(by, who, points(g), means(g)),
            3 => Step::Shoots(by, who, points(g), means(g)),
            4 => Step::Strikes(Blow::Missile, by, who),
            5 => Step::Strikes(Blow::Backstab, by, who),
            6 => Step::Strikes(Blow::OffHand, by, who),
            _ => Step::Strikes(Blow::Plain, by, who),
        });
    }
    steps
}

/// The first two go on for longer, for each shield acts once in five blows, and a spell in a weapon as
/// seldom: all shields and a weapon with a spell against somebody who can take it. Half the time
/// whoever has them lies there, and only a shield can get them up.
fn duel(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    for one in &mut setting.people[..2] {
        one.at = Where::Here;
        one.most_hit_points = 300;
        one.hit_points = 300;
    }
    let one = &mut setting.people[0];
    one.warrior = *g.pick(&[9, 10, 19]);
    one.thief = 0;
    one.own.affected = one.own.affected.with(AffectFlags::FIRESHIELD);
    // Behind despair and tolerance come the shields.
    for flag in SECOND.into_iter().skip(2) {
        one.own.more = one.own.more.with(flag);
    }
    let lies_there = g.bool();
    if lies_there {
        one.hit_points = g.int(-5..=0);
    }
    let things = &mut setting.things;
    things.retain(|thing| (thing.by, thing.on) != (0, Slot::Wielded));
    let mut weapon = weapon(g, 0, Slot::Wielded, false);
    weapon.effects.push(Effect { on: SPELL, by: 5 });
    things.push(weapon);
    let step = |g: &mut Source| {
        if lies_there {
            Step::Hurts(0, 1, g.int(1..=5), Means::Strike(*g.pick(&Strike::ALL)))
        } else {
            Step::Strikes(Blow::Plain, 0, 1)
        }
    };
    (0..8).map(|_| step(g)).collect()
}

/// Somebody whom nothing of theirs protects or changes, and who can take a blow.
pub(super) fn plain(one: &mut Person) {
    one.at = Where::Here;
    one.most_hit_points = 300;
    one.hit_points = 300;
    one.position = Position::Standing;
    one.own = Flags::NONE;
    one.under.clear();
    one.rides = None;
    one.follows = None;
}

/// More than two on each side, and both have as many around them as can be, or one more or less.
fn crowd(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    let (first, second) = (*g.pick(&[1, 4, 5, 6, 10, 11, 12]), g.int(4..=7));
    let like = setting.people[1].clone();
    setting.people.truncate(2);
    setting.things.retain(|thing| thing.by < 2);
    setting.people.resize(2 + first + second, like);
    for one in &mut setting.people {
        plain(one);
    }
    // Whoever has this avoids one blow in two.
    let avoids = &mut setting.people[1].own;
    avoids.affected = avoids.affected.with(AffectFlags::ILLUSION);
    let around = |whom: usize, from: usize, many: usize| {
        (0..many).map(move |who| Step::Begins(2 + from + who, whom))
    };
    let mut steps: Vec<Step> = around(0, 0, first)
        .chain(around(1, first, second))
        .collect();
    // Whoever fights somebody already can strike them, however many are in the way.
    if g.bool() {
        steps.push(Step::Begins(0, 1));
    }
    steps.extend([Step::Strikes(Blow::Plain, 0, 1); 3]);
    steps
}

/// A thief whose weapon is good, and snaps at the first blow.
fn snap(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    for one in &mut setting.people[..2] {
        plain(one);
    }
    let one = &mut setting.people[0];
    one.warrior = 1;
    one.thief = *g.pick(&[9, 20, 58]);
    one.hit_bonus = 40;
    let things = &mut setting.things;
    things.retain(|thing| (thing.by, thing.on) != (0, Slot::Wielded));
    let mut weapon = weapon(g, 0, Slot::Wielded, false);
    weapon.kind = ItemKind::Weapon;
    weapon.values[2] = 0;
    weapon.effects = vec![Effect {
        on: HIT_AND_DAMAGE,
        by: g.int(1..=4),
    }];
    things.push(weapon);
    vec![Step::Strikes(Blow::Backstab, 0, 1)]
}

/// The first of two spells in a weapon takes whoever is struck to another room, and the second one finds
/// them there. Two blows in ten let them out.
fn sends_away(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    for one in &mut setting.people[..2] {
        plain(one);
    }
    setting.flags = RoomFlags(0);
    // Players may do it to each other.
    setting.is_free_for_all = true;
    let one = &mut setting.people[0];
    one.hit_bonus = 40;
    one.damage_bonus = 0;
    setting.people[1].flight = Flight::Gets(Where::Near);
    let things = &mut setting.things;
    things.retain(|thing| (thing.by, thing.on) != (0, Slot::Wielded));
    let mut weapon = weapon(g, 0, Slot::Wielded, false);
    weapon.kind = ItemKind::Weapon;
    // The last kind of damage counts as bare hands, and those let nothing out.
    weapon.values = [0, 1, 4, g.int(0..13)];
    weapon.effects = [5, 32].map(|by| Effect { on: SPELL, by }).to_vec();
    things.push(weapon);
    vec![Step::Strikes(Blow::Plain, 0, 1); 8]
}

/// The second one has a thing that saves their life, and as many hit points as this says.
fn a_life_to_save(g: &mut Source, setting: &mut Setting) -> i32 {
    for one in &mut setting.people[..2] {
        plain(one);
    }
    setting.flags = RoomFlags(0);
    setting.sector = Sector::Inside;
    // Players may do it to each other, and nobody is too tired to do all of it.
    setting.is_free_for_all = true;
    setting.people[0].movement = 150;
    let hit_points = g.int(5..=60);
    let one = &mut setting.people[1];
    one.hit_points = hit_points;
    // Whoever is tired loses more.
    one.movement = 150;
    if let Some(played) = &mut one.played {
        played.is_god = false;
    }
    setting.things.retain(|thing| thing.by != 1);
    setting.things.push(Thing {
        by: 1,
        on: Slot::Body,
        kind: ItemKind::Armor,
        values: [0; 4],
        weight: 1,
        flags: ItemFlags(0),
        is_kept: false,
        falls: false,
        rent: 0,
        effects: vec![Effect {
            on: FLAGS,
            by: AffectFlags::LIFE_PROT.0.cast_signed(),
        }],
        comes_last: false,
    });
    hit_points
}

/// Somebody whose life can be saved is hurt by all that they have, or nearly.
fn last_point(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    let hit_points = a_life_to_save(g, setting);
    if g.bool() {
        in_another_body(g, setting);
        return vec![Step::Hurts(0, 1, hit_points, Means::Suffering)];
    }
    let points = hit_points + *g.pick(&[-2, -1, -1, -1, 0]);
    vec![Step::Hurts(0, 1, points, Means::Suffering)]
}

/// Somebody explodes in the middle of a fight, and it leaves them one hit point, none, or so few that they
/// die or just do not.
fn shards(g: &mut Source, setting: &mut Setting) -> Vec<Step> {
    let hit_points = a_life_to_save(g, setting);
    // Whoever is nearly dead does more harm, to themselves too.
    setting.people[1].most_hit_points = hit_points;
    if once(g, 4) {
        in_another_body(g, setting);
    }
    if !once(g, 4) {
        setting.things.retain(|thing| thing.by != 1);
    }
    let more = *g.weighted(&[(1, -1), (4, 0), (1, 5), (1, 10), (2, 11), (1, 30)]);
    let points = hit_points + more;
    vec![
        Step::Begins(1, 0),
        Step::Begins(0, 1),
        Step::Explodes(1, points),
    ]
}

/// The second one is a monster now, in whose body somebody is who comes from anywhere.
fn in_another_body(g: &mut Source, setting: &mut Setting) {
    let people = &mut setting.people;
    let own = people.len();
    let mut comes = people[1].clone();
    comes.most_hit_points = 300;
    comes.hit_points = 300;
    comes.played = Some(Played {
        is_god: false,
        ..played(g)
    });
    let body = &mut people[1];
    body.played = None;
    body.most_hit_points = body.hit_points;
    for other in people.iter_mut().filter(|other| other.rides == Some(1)) {
        (other.rides, other.position) = (None, Position::Standing);
    }
    people.push(comes);
    takes_shape(people, own, 1);
}

const KILLS: &str = "somebody dies";
const LIFTS: &str = "somebody lay there and gets up by their shield";
const TAKES_NOTHING: &str = "a shield finds less than nothing";
const SNAPS: &str = "a weapon snaps in a backstab";
const LAST_POINT: &str = "somebody whose life could be saved is left with one hit point";
const SAVED: &str = "the life of somebody in another shape is saved";
const AWAY: &str = "a spell finds somebody where the one before it has sent them";
const ARMED: &str = "a monster strikes who has just taken up a weapon";
const SHAPE: &str = "somebody strikes in another shape";
const STRUCK: &str = "somebody is struck in another shape";
const OWN_DEATH: &str = "somebody dies of their own shards";
const OWN_FALL: &str = "somebody lies there by their own shards, and fights nobody any more";
const OWN_LIFE: &str = "their life is saved from their own shards";

/// What comes of a blow and is not so in every other one: by a part of the game that it asks, or a text
/// that somebody reads.
const OUTCOMES: [(&str, Mark); 13] = [
    (KILLS, Mark::Part("death1")),
    ("a weapon breaks", Mark::Part("scrap")),
    ("a weapon lets a spell out", Mark::Part("spell")),
    ("somebody poisons", Mark::Part("poison")),
    ("somebody flees", Mark::Part("flee")),
    (
        "somebody leaves a leader who struck them",
        Mark::Part("unfollow"),
    ),
    ("their life is saved", Mark::Part("look")),
    ("somebody falls off", Mark::Text("loses control")),
    ("somebody dodges", Mark::Text("You dodge")),
    (
        "a shield is in the way",
        Mark::Text("blocked by your shield"),
    ),
    (
        "somebody hits an illusion",
        Mark::Text("lands on an illusion"),
    ),
    ("somebody is tired", Mark::Text("You're exhausted!")),
    ("somebody is desperate", Mark::Text("You fight HARDER!")),
];

pub(super) enum Mark {
    Part(&'static str),
    Text(&'static str),
}

impl Mark {
    pub(super) fn is_in(&self, events: &[Event]) -> bool {
        events.iter().any(|event| match (self, event) {
            (Mark::Part(name), Event::Part(part, _)) => part == name,
            (Mark::Text(text), Event::Told(_, _, read)) => read.contains(text),
            _ => false,
        })
    }
}

#[test]
fn a_whole_blow_is_as_in_the_server() {
    let mut outcomes = OUTCOMES.map(|(outcome, _)| outcome).to_vec();
    outcomes.extend([LIFTS, TAKES_NOTHING, SNAPS, LAST_POINT, ARMED]);
    outcomes.extend([SAVED, SHAPE, STRUCK, AWAY]);
    outcomes.extend([OWN_DEATH, OWN_FALL, OWN_LIFE]);
    let fights = |g: &mut Source| {
        let mut setting = setting(g);
        let steps = match g.int(0..33) {
            0..4 => duel(g, &mut setting),
            4 | 5 => crowd(g, &mut setting),
            6 => snap(g, &mut setting),
            7..12 => last_point(g, &mut setting),
            12..17 => shards(g, &mut setting),
            17 => sends_away(g, &mut setting),
            _ => {
                let mut steps = steps(g, &setting.people);
                somebody_has_a_shape(g, &mut setting, &mut steps);
                steps
            }
        };
        let choices: Vec<u32> = (0..80).map(|_| g.int(0..100_000)).collect();
        (setting, steps, choices)
    };
    let mut server = server();
    // Of all steps, those that are left out below.
    let (mut all, mut of_the_gone, mut of_the_fallen) = (0, 0, 0);
    reaches(&outcomes, 400, fights, |(setting, steps, choices)| {
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &choices);
        let mut gone = vec![false; setting.people.len()];
        let mut down: Vec<_> = setting.people.iter().map(|is| is.hit_points <= 0).collect();
        for step in steps {
            let (one, other) = match step {
                Step::Stops(who) | Step::Explodes(who, _) => (who, who),
                Step::Begins(one, other)
                | Step::Strikes(_, one, other)
                | Step::Hurts(one, other, ..)
                | Step::Shoots(one, other, ..) => (one, other),
                _ => unreachable!("only in a round"),
            };
            all += 1;
            // The driver knows nobody who has left.
            if gone[one] || gone[other] {
                of_the_gone += 1;
                continue;
            }
            // Whoever lies there gives no command, and has no turn in a round. The world lets them
            // begin no fight, which `fights::some_cannot_begin` shows.
            if matches!(step, Step::Strikes(..) | Step::Begins(..)) && down[one] {
                of_the_fallen += 1;
                continue;
            }
            let theirs = theirs(&mut server, step, |_| None);
            let ours = ours.does(step);
            let [by, to] = [one, other].map(|who| &setting.people[who]);
            let things = &setting.things;
            assert_eq!(ours, theirs, "{step:?}\nby {by:?}\nto {to:?}\n{things:?}");
            for (outcome, mark) in OUTCOMES {
                cover(mark.is_in(&ours.events), outcome);
            }
            // The room at each casting is observed on both sides. A wish to flee may leave them
            // where they are. Only a second spell that really finds them elsewhere counts.
            let mut rooms = ours.events.iter().filter_map(|event| match event {
                Event::Part(part, about) if part == "spell" && about[2] == other as i64 => {
                    Some(about[5])
                }
                _ => None,
            });
            if let Some(first) = rooms.next() {
                cover(rooms.any(|room| room != first), AWAY);
            }
            let is_saved = Mark::Part("look").is_in(&ours.events);
            cover(to.shape_of.is_some() && is_saved, SAVED);
            let then = ours.then;
            if matches!(step, Step::Explodes(..)) {
                cover(Mark::Part("death1").is_in(&ours.events), OWN_DEATH);
                cover(is_saved, OWN_LIFE);
                let falls = |is: &Body| is.hit_points == 0 && is.fights.is_none();
                cover(then.people[one].as_ref().is_some_and(falls), OWN_FALL);
            }
            gone = then.people.iter().map(Option::is_none).collect();
            let stunned = i64::from(Position::Stunned as i8);
            let lies = |is: &Option<Body>| is.as_ref().is_some_and(|is| is.position <= stunned);
            let still: Vec<_> = then.people.iter().map(lies).collect();
            cover(down[one] && !still[one] && !gone[one], LIFTS);
            if matches!(step, Step::Strikes(..)) {
                cover(by.shape_of.is_some(), SHAPE);
                cover(to.shape_of.is_some(), STRUCK);
            }
            let has_just = |thing: &Thing| {
                thing.by == one && thing.comes_last && thing.kind == ItemKind::Weapon
            };
            if matches!(step, Step::Strikes(..)) {
                cover(things.iter().any(has_just), ARMED);
            }
            if step == Step::Strikes(Blow::Backstab, one, other) {
                cover(Mark::Part("scrap").is_in(&ours.events), SNAPS);
            }
            if let Some(struck) = &then.people[other] {
                let is_saved = struck.affected[0] & AffectFlags::LIFE_PROT.0.cast_signed() != 0;
                cover(struck.hit_points == 1 && is_saved, LAST_POINT);
                let below = |has: i64, text| has < 0 && Mark::Text(text).is_in(&ours.events);
                let nothing = below(struck.mana, "energies are replenished")
                    || below(struck.movement, "movement is replenished");
                cover(nothing, TAKES_NOTHING);
            }
            down = still;
        }
    });
    println!("{all} steps, {of_the_gone} of the gone, {of_the_fallen} of the fallen");
    assert!(of_the_gone * 10 < all, "{of_the_gone} of {all}");
    assert!(of_the_fallen * 10 < all, "{of_the_fallen} of {all}");
    // A rider protected by sanctuary. DamageTrivia runs for the words and again for the
    // blow. A rider who fell the first time is on the ground the second time.
    for skill in [0, 100] {
        let mut people = vec![monster(); 3];
        let rider = &mut people[1];
        rider.rides = Some(2);
        rider.position = Position::Mounted;
        rider.played = Some(Played {
            is_god: false,
            flags: PlayerFlags(0),
            wimpy: 0,
            home: 0,
            learned: vec![(Skill::Ride, skill)],
        });
        rider.own.affected = AffectFlags::SANCTUARY;
        let setting = Setting {
            flags: RoomFlags(0),
            sector: Sector::Inside,
            exits: Vec::new(),
            lead_back: false,
            is_free_for_all: false,
            is_chaos_night: false,
            people,
            things: Vec::new(),
        };
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[0; 80]);
        let step = Step::Hurts(0, 1, 18, Means::Aura(Aura::Fire));
        let theirs = theirs(&mut server, step, |_| None);
        let ours = ours.does(step);
        assert_eq!(ours, theirs, "riding skill {skill}");
        let wear = ours
            .events
            .iter()
            .filter(|event| matches!(event, Event::Part(name, _) if name == "wear"));
        assert_eq!(wear.count(), 2);
        let hit = ours.then.people[1].as_ref().expect("they live");
        assert_eq!(hit.mount, (skill > 0).then_some(2));
        assert_eq!(hit.hit_points, 288);
    }
    // A stabbing weapon with no sides snaps on impact. Its penalty ends
    // before applying the backstab multiplier. The blow becomes +1, 0,
    // or -2. Only the first gets a chance to release the spell.
    for (level, casts) in [(9, true), (10, false), (20, false)] {
        let mut people = vec![monster(); 2];
        people[0].played = Some(Played {
            is_god: false,
            flags: PlayerFlags(0),
            wimpy: 0,
            home: 0,
            learned: Vec::new(),
        });
        people[0].warrior = 1;
        people[0].thief = level;
        people[0].damage_bonus = 2;
        people[1].position = Position::Sleeping;
        let weapon = Thing {
            by: 0,
            on: Slot::Wielded,
            kind: ItemKind::Weapon,
            values: [0, 1, 0, 5],
            weight: 1,
            flags: ItemFlags(0),
            is_kept: false,
            falls: false,
            rent: 0,
            effects: vec![
                Effect {
                    on: HIT_AND_DAMAGE,
                    by: -2,
                },
                Effect { on: SPELL, by: 5 },
            ],
            comes_last: false,
        };
        let setting = Setting {
            flags: RoomFlags(0),
            sector: Sector::Inside,
            exits: Vec::new(),
            lead_back: false,
            is_free_for_all: false,
            is_chaos_night: false,
            people,
            things: vec![weapon],
        };
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[0; 80]);
        let step = Step::Strikes(Blow::Backstab, 0, 1);
        let there = theirs(&mut server, step, |_| None);
        assert!(Mark::Part("scrap").is_in(&there.events));
        assert_eq!(Mark::Part("spell").is_in(&there.events), casts);
        assert_eq!(ours.does(step), there, "thief level {level}");
    }
    // Here a negative team counts too. The rule is about the field where they
    // capture the flag and about ordinary damage. A shot has its own rules.
    for (at, one, other, shot, hurts) in [
        (Where::Field, 1, 1, false, false),
        (Where::Field, -1, -1, false, false),
        (Where::Field, 1, 2, false, true),
        (Where::Field, 0, 0, false, true),
        (Where::Field, 1, 1, true, true),
        (Where::Here, 1, 1, false, true),
    ] {
        let setting = Setting {
            flags: RoomFlags::ARENA,
            sector: Sector::Inside,
            exits: Vec::new(),
            lead_back: false,
            is_free_for_all: false,
            is_chaos_night: false,
            people: vec![Person { at, ..monster() }; 2],
            things: Vec::new(),
        };
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[0; 80]);
        ours.team(&mut server, 0, one);
        ours.team(&mut server, 1, other);
        let step = if shot {
            Step::Shoots(0, 1, 12, Means::Strike(Strike::Impale))
        } else {
            Step::Hurts(0, 1, 12, Means::Strike(Strike::Hit))
        };
        let theirs = theirs(&mut server, step, |_| None);
        let ours = ours.does(step);
        assert_eq!(ours, theirs, "{at:?} {one} {other} shot {shot}");
        let victim = ours.then.people[1].as_ref().expect("they live");
        assert_eq!(victim.hit_points < 300, hurts);
    }
}

/// Whoever avoids a blow fights back, unless as many as can be fight the one who struck already. That is
/// rare in what is made by chance, so it is played here each time.
#[test]
fn whoever_avoids_a_blow_fights_back_if_there_is_room() {
    let mut server = server();
    for (around, fights_back) in [(10, true), (11, false), (0, true)] {
        let mut people = vec![monster(); 2 + around];
        people[0].played = Some(Played {
            is_god: false,
            flags: PlayerFlags(0),
            wimpy: 0,
            home: 0,
            learned: Vec::new(),
        });
        people[1].own.affected = AffectFlags::ILLUSION;
        // The monster begins with ACT_PATTACK, like kinds 140 and 5409.
        if around == 0 {
            people[1].flags = people[1].flags.with(MonsterFlags::PATTACK);
        }
        let setting = Setting {
            flags: RoomFlags(0),
            sector: Sector::Inside,
            exits: Vec::new(),
            lead_back: false,
            is_free_for_all: false,
            is_chaos_night: false,
            people,
            things: Vec::new(),
        };
        let mut ours = Ours::new(&setting);
        // The lowest of all draws: the blow lands on an illusion.
        ours.enter(&mut server, &[0; 80]);
        if around == 0 {
            // Through the first fight the monster counts as having begun it.
            // After both stop, the player who starts the next one does.
            for step in [
                Step::Begins(0, 1),
                Step::Begins(1, 0),
                Step::Stops(0),
                Step::Stops(1),
            ] {
                let other = theirs(&mut server, step, |_| None);
                let result = ours.does(step);
                assert_eq!(result, other, "{step:?}");
                let first = |who: usize| result.then.people[who].as_ref().unwrap().attacked_first;
                assert!(!first(0));
                assert_eq!(first(1), step != Step::Stops(1));
            }
        }
        let begin = (0..around).map(|who| Step::Begins(2 + who, 0));
        for step in [Step::Begins(0, 1)].into_iter().chain(begin) {
            let theirs = theirs(&mut server, step, |_| None);
            assert_eq!(ours.does(step), theirs, "{around} around them: {step:?}");
        }
        let step = Step::Strikes(Blow::Plain, 0, 1);
        let theirs = theirs(&mut server, step, |_| None);
        let ours = ours.does(step);
        assert_eq!(ours, theirs, "{around} around them");
        let text = "lands on an illusion";
        assert!(Mark::Text(text).is_in(&ours.events), "{:?}", ours.events);
        let struck = ours.then.people[1].as_ref().expect("they live");
        assert_eq!(struck.fights, fights_back.then_some(0));
        assert!(ours.then.people[0].as_ref().unwrap().attacked_first);
        assert!(!struck.attacked_first);
    }
}

/// The actual end of the wound. A god also reads the warning. A witness
/// sees a change in both cases.
pub(crate) fn palm_reader(lies: fn(i32) -> i64) {
    let mut server = server();
    for (god, fights_back) in [(false, false), (false, true), (true, false)] {
        let player = |is_god| Played {
            is_god,
            flags: PlayerFlags(0),
            wimpy: 0,
            home: 0,
            learned: Vec::new(),
        };
        let mut people = vec![monster(); 3];
        let (reader, victim) = (0, 1);
        people[victim].hit_points = 25;
        people[victim].most_hit_points = 25;
        people[victim].played = god.then(|| player(true));
        people[2].played = Some(player(false));
        let setting = Setting {
            flags: RoomFlags(0),
            sector: Sector::Inside,
            exits: Vec::new(),
            lead_back: false,
            is_free_for_all: false,
            is_chaos_night: false,
            people,
            things: Vec::new(),
        };
        let mut ours = Ours::new(&setting);
        ours.enter(&mut server, &[0; 80]);
        let back = fights_back.then_some(Step::Begins(victim, reader));
        for step in [Some(Step::Begins(reader, victim)), back]
            .into_iter()
            .flatten()
        {
            assert_eq!(ours.does(step), theirs(&mut server, step, |_| None));
        }
        let eye = Step::Eye(reader, victim);
        for (left, most) in [(15, 15), (5, 5), (-5, 1), (-15, 1)] {
            let came = ours.does(eye);
            assert_eq!(came, theirs(&mut server, eye, |_| None));
            assert!(Mark::Text("seems weaker!").is_in(&came.events));
            if !god && left < -10 {
                assert!(came.then.people[victim].is_none());
                assert_eq!(came.then.people[reader].as_ref().unwrap().fights, None);
                break;
            }
            let is = came.then.people[victim].as_ref().unwrap();
            let (limit, shown) = ours.hit_point_limits(victim);
            assert_eq!(shown, server.does("see").seen.body(victim).most_hit_points);
            if god {
                assert!(Mark::Text("hitpoints ebbing away").is_in(&came.events));
                assert_eq!((is.hit_points, limit), (25, 25));
                break;
            }
            assert_eq!((is.hit_points, limit), (i64::from(left), most));
            if !fights_back || left < 1 {
                assert_eq!(is.position, lies(left));
            }
            if left < 1 {
                assert_eq!(is.fights, None);
            }
        }
    }
}

/// Somebody who can do nothing special, and is healthy.
pub(super) fn monster() -> Person {
    Person {
        played: None,
        at: Where::Here,
        warrior: 20,
        thief: 0,
        others: Vec::new(),
        race: HUMAN,
        flags: MonsterFlags(0),
        hit_points: 300,
        most_hit_points: 300,
        mana: 100,
        movement: 150,
        position: Position::Standing,
        strength: Strength {
            points: 15,
            percent: 0,
        },
        dexterity: 15,
        armor: 0,
        hit_bonus: 0,
        damage_bonus: 0,
        dice: 1,
        sides: 1,
        bare_hands: None,
        own: Flags::NONE,
        under: Vec::new(),
        follows: None,
        bond: Bond::Follows,
        rides: None,
        flight: Flight::Stays,
        habits: Habits::default(),
        estate: Estate::default(),
        shape_of: None,
    }
}
