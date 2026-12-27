//! What monsters do in their turn besides walking and blows, in `game::monsters::abilities` and in
//! the engine that many of the server's procedures share, through `drive/monsters.c`. What comes of a
//! spell or a skill is not what this is about: only which one a monster uses, on whom, and what it
//! pays.

use conformance::land::{Character, Land, Own, Thing};
use conformance::monsters::abilities::{ALL, Able, Happens, Weather};
use conformance::monsters::{self, Ours, Server, Turns};
use conformance::places::Place;
use conformance::spock::{agrees, differs};
use conformance::telling::Scene;
use ephyra::Source;
use game::monsters::abilities::{Abilities, stuns_by_level};
use game::skills::Skill;
use game::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags, RoomFlags};
use rules::position::Position;

use crate::feelings::program;
use crate::hunting::{monster, rooms};
use crate::shapes::takes_shape;
use crate::{cover, reaches, spock_test};

mod doing;

const SHIELD: usize = 11;
const WIELDED: usize = 16;
const FINGER: usize = 1;

/// `ITEM_WEAPON` and `ITEM_ARMOR`
const WEAPON: i64 = 5;
const ARMOR: i64 = 9;

fn numbers(sets: &[&[Skill]]) -> Vec<Vec<i64>> {
    let set = |set: &&[Skill]| set.iter().map(|what| what.number().into()).collect();
    sets.iter().map(set).collect()
}

#[test]
fn both_take_their_turns_as_the_model_does() {
    use conformance::compile::{Build, driver};
    let walks = spock_test("spec/delivery.spock")
        .driver("abilities-driver", env!("CARGO_BIN_EXE_abilities-driver"))
        .env("SPELLS", driver("spells", Build::Normal))
        .gives(&[agrees("delivery_both")]);
    assert_eq!(walks.count("--delivery"), 40);
    walks.assert_often("--delivery", 80, &["morning", "night"]);
    walks.assert_often("--delivery", 40, &["arrive"]);

    let walks = spock_test("spec/bounty.spock")
        .driver("abilities-driver", env!("CARGO_BIN_EXE_abilities-driver"))
        .env("SPELLS", driver("spells", Build::Normal))
        .gives(&[agrees("bounty_both")]);
    assert_eq!(walks.count("--bounty"), 60);
    walks.assert_often("--bounty", 20, &["charge_first", "charge_second", "pardon"]);
    walks.assert_often("--bounty", 70, &["change_here", "turn"]);

    let walks = spock_test("spec/wraith.spock")
        .driver("abilities-driver", env!("CARGO_BIN_EXE_abilities-driver"))
        .env("SPELLS", driver("spells", Build::Normal))
        .gives(&[agrees("one_ring_both")]);
    assert_eq!(walks.count("--wraith"), 60);
    walks.assert_often("--wraith", 20, &["misses", "takes", "destroys"]);
    walks.assert_often("--wraith", 70, &["asks", "warns", "strikes"]);

    spock_test("spec/abilities.spock")
        .driver("abilities-driver", env!("CARGO_BIN_EXE_abilities-driver"))
        .env("MONSTERS", program())
        .gives(&[
            agrees("abilities_cpp"),
            agrees("abilities_rust"),
            differs("abilities_pay_twice", "Monster::turn", &["mana"]),
        ]);
}

#[test]
fn a_monster_can_do_what_the_servers_lists_say() {
    let mut server = Server::new(program());
    for (n, (name, is)) in ALL.iter().enumerate() {
        let ours = [is.in_fight, is.in_peace].map(numbers);
        // What nothing judges leaves an empty set behind.
        let theirs = server.lists(n).map(|sets| {
            let sets = sets.into_iter().filter(|set| !set.is_empty());
            sets.collect::<Vec<_>>()
        });
        assert_eq!(ours, theirs, "{name}");
    }
}

/// A monster as its kind has it, and nothing else.
fn healthy(name: &str) -> Character {
    Character {
        hit_points: Some(1000),
        most_hit_points: 1000,
        vitals: None,
        ..monster(name, 0)
    }
}

/// Somebody has some turns, after whatever has happened to them and others: a monster, or a player in
/// the shape of one.
#[derive(Clone, Debug)]
struct Occasion {
    who: usize,
    scene: Scene,
    before: Vec<Before>,
    turns: Vec<Happens>,
    seed: u32,
}

#[derive(Clone, Copy, Debug)]
enum Before {
    Able(Happens),
    Other(monsters::Happens),
}

impl Before {
    fn happens(self, scene: &Scene, server: &mut Server, ours: &mut Ours) {
        match self {
            Before::Able(step) => {
                server.is_able(step);
                ours.is_able(step);
            }
            Before::Other(step) => {
                server.happens(scene, step);
                ours.happens(step);
            }
        }
    }
}

/// What else counts for whether something is of use, besides the shields.
const FLAGS: [(AffectFlags, f64); 8] = [
    (AffectFlags::INVISIBLE, 0.15),
    (AffectFlags::SANCTUARY, 0.2),
    (AffectFlags::FIRESHIELD, 0.2),
    (AffectFlags::SNEAK, 0.2),
    (AffectFlags::HIDE, 0.2),
    (AffectFlags::BERSERK, 0.1),
    (AffectFlags::PARALYSIS, 0.05),
    (AffectFlags::SILENCE, 0.03),
];

const SHIELDS: [MoreAffectFlags; 8] = [
    MoreAffectFlags::ELECSHIELD,
    MoreAffectFlags::COLDSHIELD,
    MoreAffectFlags::POISONSHIELD,
    MoreAffectFlags::ENERGYSHIELD,
    MoreAffectFlags::VAMPSHIELD,
    MoreAffectFlags::MANASHIELD,
    MoreAffectFlags::MOVESHIELD,
    MoreAffectFlags::ACIDSHIELD,
];

/// The spells of which it counts whether somebody is under them.
const SPELLS: [Skill; 17] = [
    Skill::Poison,
    Skill::Curse,
    Skill::Blindness,
    Skill::FaerieFire,
    Skill::Weakness,
    Skill::Invisibility,
    Skill::Sanctuary,
    Skill::FireShield,
    Skill::ElectricShield,
    Skill::ColdShield,
    Skill::PoisonShield,
    Skill::EnergyShield,
    Skill::VampireShield,
    Skill::ManaShield,
    Skill::MoveShield,
    Skill::AcidShield,
    Skill::SpellShield,
];

/// Each of the kinds of harm that something judges.
const KINDS: [Immunities; 11] = [
    Immunities::ACID,
    Immunities::COLD,
    Immunities::FIRE,
    Immunities::ELEC,
    Immunities::ENERGY,
    Immunities::BLUNT,
    Immunities::PIERCE,
    Immunities::POISON,
    Immunities::DRAIN,
    Immunities::SLEEP,
    Immunities::HOLD,
];

const HUMAN: i16 = 0;
const ELF: i16 = 1;
const UNDEAD: i16 = 25;

fn some_of<T: Copy>(g: &mut Source, all: &[T], share: f64) -> Vec<T> {
    let mut some = Vec::new();
    for one in all {
        if g.bool_with(share) {
            some.push(*one);
        }
    }
    some
}

/// How somebody is, whoever they are. Whom a monster fights is a little better or worse than it.
fn somebody(g: &mut Source, name: &str, level: i64) -> Character {
    let mut affected = AffectFlags(0);
    for (flag, share) in FLAGS {
        if g.bool_with(share) {
            affected = affected.with(flag);
        }
    }
    let share = *g.pick(&[0.0, 0.1, 0.5]);
    let shields = some_of(g, &SHIELDS, share);
    let more = shields.into_iter().fold(0, |all, one| all | one.0);
    let share = *g.pick(&[0.0, 0.1, 0.4]);
    let under = some_of(g, &SPELLS, share);
    Character {
        level,
        affected: affected.0.cast_signed(),
        more: more.cast_signed(),
        under: under.iter().map(|spell| spell.number() as i16).collect(),
        alignment: *g.pick(&[1000, 350, 349, 0, -1000]),
        position: *g.pick(&[8, 8, 8, 8, 8, 6, 5, 4]),
        race: *g.pick(&[HUMAN, HUMAN, ELF, UNDEAD]),
        ..healthy(name)
    }
}

fn some_player(g: &mut Source, name: &str, level: i64) -> Character {
    let mut one = somebody(g, name, level);
    one.body = 0;
    one.classes = 1 << g.int(0..=10) | i64::from(g.bool_with(0.5)) << g.int(0..=10);
    let mut own = Own {
        race: one.race,
        ..Own::default()
    };
    own.numbers.dexterity = g.int(3..=18);
    own.numbers.intelligence = g.int(3..=18);
    own.numbers.wisdom = g.int(3..=18);
    own.numbers.constitution = 10;
    one.own = Some(own);
    one
}

/// What somebody has on, which makes them quicker or cleverer, or protects them.
fn some_things(g: &mut Source, who: usize) -> Vec<Thing> {
    let mut things = Vec::new();
    let mut effects = Vec::new();
    for on in [2, 3, 4] {
        if g.bool_with(0.5) {
            effects.push((on, g.int(-8..=13)));
        }
    }
    if g.bool_with(0.5) {
        // Their armor, or their saving throws.
        effects.push((17, 10 * g.int(-20..=10)));
    }
    if g.bool_with(0.6) {
        effects.push((25, g.int(-25..=25)));
    }
    for on in [26, 27, 28] {
        let share = *g.pick(&[0.0, 0.0, 0.3]);
        let kinds = some_of(g, &KINDS, share);
        let kinds = kinds.into_iter().fold(0, |all, one| all | one.0);
        effects.push((on, kinds.into()));
    }
    for some in effects.chunks(5) {
        things.push(Thing {
            place: Place::Worn(who, FINGER + things.len()),
            effects: some.to_vec(),
            ..Thing::default()
        });
    }
    if g.bool_with(0.6) {
        things.push(Thing {
            place: Place::Worn(who, WIELDED),
            kind: WEAPON,
            values: [0, 1, 4, g.int(1..=11)],
            ..Thing::default()
        });
    }
    if g.bool_with(0.5) {
        things.push(Thing {
            place: Place::Worn(who, SHIELD),
            kind: ARMOR,
            ..Thing::default()
        });
    }
    things
}

fn some_room(g: &mut Source) -> Land {
    let mut land = rooms(1);
    for (flag, share) in [
        (RoomFlags::PEACEFUL, 0.08),
        (RoomFlags::NO_MAGIC, 0.08),
        (RoomFlags::SILENCE, 0.05),
        (RoomFlags::INDOORS, 0.3),
    ] {
        if g.bool_with(share) {
            land.rooms[0].flags |= flag.0;
        }
    }
    // Fields to mountains, a desert, and what is no wilderness.
    land.rooms[0].sector = *g.pick(&[2, 3, 4, 5, 10, 0, 1, 6]);
    land
}

fn some_monster(g: &mut Source, name: &str, level: i64) -> Character {
    let mut one = somebody(g, name, level);
    for way in [MonsterFlags::AGGRESSIVE, MonsterFlags::SENTINEL] {
        if g.bool_with(0.4) {
            one.body |= way.0.cast_signed();
        }
    }
    one
}

fn some_occasion(g: &mut Source) -> Occasion {
    let with = g.int(0..=ALL.len() - 1);
    let mut land = some_room(g);
    let level = g.int(1..=60);
    land.characters.push(some_monster(g, "a wolf", level));
    let others = g.int(1..=5);
    for name in ["Ann", "Ben", "Cid", "a rat", "a cat"].iter().take(others) {
        let level = (level + g.int(-25..=25)).clamp(1, 60);
        let is_player = !name.starts_with('a');
        let mut one = match is_player {
            true => some_player(g, name, level),
            false => somebody(g, name, level),
        };
        if !is_player && g.bool_with(0.3) {
            one.body |= MonsterFlags::HUGE.0.cast_signed();
        }
        land.characters.push(one);
    }
    for who in 0..=others {
        land.items.extend(some_things(g, who));
    }
    let is_shape = g.bool_with(0.2);
    // With something that pierces, for whoever comes along.
    let lies_in_wait = !is_shape && g.bool_with(0.15);
    if lies_in_wait {
        let monster = &mut land.characters[0];
        monster.position = Position::Standing as i64;
        monster.body |= MonsterFlags::AGGRESSIVE.0.cast_signed();
        let place = Place::Worn(0, WIELDED);
        land.items.retain(|thing| thing.place != place);
        land.items.push(Thing {
            place,
            kind: WEAPON,
            values: [0, 1, 4, g.int(5..=9)],
            ..Thing::default()
        });
    }
    if is_shape {
        let own = land.characters.len();
        land.characters.push(some_player(g, "Dan", level));
        land.characters.push(some_monster(g, "a bear", level));
        takes_shape(&mut land.characters, own, own + 1, None);
        land.items.extend(some_things(g, own + 1));
    }
    let who = if is_shape { others + 2 } else { 0 };
    let mut before = Vec::new();
    if g.bool_with(0.1) {
        // In the room with the number 500 nobody has more than ten followers.
        land.rooms_before = 499;
        for _ in 0..g.int(9..=10) {
            let pup = land.characters.len();
            before.push(Before::Other(monsters::Happens::Follows(pup, who)));
            land.characters.push(healthy("a pup"));
        }
    }
    if g.bool_with(0.15) {
        let horse = land.characters.len();
        land.characters.push(healthy("a horse"));
        land.characters[1].mount = Some(horse);
        land.characters[1].position = Position::Standing as i64;
    }
    // Some skills need room: at most so many fight whoever it attacks.
    if !lies_in_wait && g.bool_with(0.15) {
        for _ in 0..g.int(3..=6) {
            let dog = land.characters.len();
            before.push(Before::Other(monsters::Happens::Fights(dog, Some(1))));
            land.characters.push(healthy("a dog"));
        }
    }
    before.push(Before::Able(Happens::Weather(Weather {
        sky: g.int(0..=3),
        sun: g.int(0..=3),
    })));
    if is_shape {
        // They do what a monster of this kind does, but only if they have learned it.
        for what in named_by(ALL[with].1) {
            let known = *g.pick(&[0, 1, 50, 95]);
            before.push(Before::Able(Happens::Learns { who, what, known }));
        }
    } else {
        before.push(Before::Able(Happens::Begins { who, with }));
        // All that is judged comes up as often as when there were eight procedures.
        for what in some_of(g, &judged(), 0.3) {
            let known = *g.pick(&[1, 95, 95]);
            before.push(Before::Able(Happens::Learns { who, what, known }));
        }
    }
    let energy = |g: &mut Source| *g.pick(&[2_000, 200, 45, 29, 17, 16, 5, 0]);
    before.push(Before::Able(Happens::Left {
        who,
        lost: *g.pick(&[0, 12, 13, 26, 51, 101, 500]),
        mana: energy(g),
        movement: energy(g),
    }));
    before.push(Before::Able(Happens::Left {
        who: 1,
        lost: 0,
        mana: 0,
        movement: *g.pick(&[0, 30, 100, 2_000]),
    }));
    if !is_shape && others > 1 && g.bool_with(0.2) {
        before.push(Before::Other(monsters::Happens::Charms(0, 2)));
    }
    for one in (1..=others).chain([who]) {
        if !lies_in_wait && g.bool_with(0.6) {
            let is_at_ann = one == who || one != 1 && g.bool_with(0.5);
            let whom = if is_at_ann { 1 } else { who };
            before.push(Before::Other(monsters::Happens::Fights(one, Some(whom))));
        }
    }
    if !is_shape && g.bool_with(0.1) {
        before.push(Before::Other(monsters::Happens::Hunts(0, others)));
    }
    let turn = Happens::Acts {
        who,
        with,
        in_a_round: g.bool_with(0.5),
    };
    land.ask_monsters();
    let players = (1..=others.min(3)).chain(is_shape.then_some(who));
    Occasion {
        who,
        scene: Scene {
            connections: players.map(Some).collect(),
            land,
            ..Scene::default()
        },
        before,
        turns: vec![turn; 3],
        seed: g.int(0..=u32::MAX),
    }
}

/// Everything that is in one of these sets.
fn named_by(with: &Abilities) -> Vec<Skill> {
    let sets = with.in_fight.iter().chain(with.in_peace);
    let mut all: Vec<_> = sets.copied().flatten().copied().collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Everything that some monster uses. The server also knows when twelve others are of use, such as
/// `blur` and `turn`, and no monster has them.
fn judged() -> Vec<Skill> {
    let mut all: Vec<_> = ALL.iter().flat_map(|(_, is)| named_by(is)).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// One turn in both servers, after all that. What was done and read in it, and how able they are then.
fn one_turn(scene: &Scene, before: &[Before], turn: Happens) -> (Vec<String>, Able) {
    let Happens::Acts { who, .. } = turn else {
        unreachable!("only that is a turn");
    };
    let turns = Turns {
        procedures: vec![None; scene.land.characters.len()],
        seed: 1,
        ..Turns::default()
    };
    let mut server = Server::new(program());
    server.lay_out(scene);
    server.prepare(scene, &turns);
    let mut ours = Ours::new(scene);
    ours.prepare(&turns);
    for step in before {
        step.happens(scene, &mut server, &mut ours);
    }
    assert_eq!(ours.hunters(), server.hunters(), "before its turn");
    server.is_able(turn);
    ours.is_able(turn);
    let (lines, able) = (ours.hunters(), ours.able(who));
    assert_eq!((&server.hunters(), &server.able(who)), (&lines, &able));
    (lines, able)
}

fn place_of(name: &str) -> usize {
    let place = ALL.iter().position(|(is, _)| is == name);
    place.expect("there is one")
}

/// Everybody in a room without magic read "The magic fades away." once for each spell that a monster
/// there only thought of.
#[test]
fn nobody_hears_what_a_monster_thinks() {
    let mut land = rooms(1);
    land.rooms[0].flags = RoomFlags::NO_MAGIC.0;
    let ann = Character {
        body: 0,
        classes: 2,
        level: 20,
        own: Some(Own::default()),
        ..healthy("Ann")
    };
    let mage = Character {
        level: 20,
        ..healthy("a mage")
    };
    land.characters = vec![ann, mage];
    land.ask_monsters();
    let scene = Scene {
        land,
        connections: vec![Some(0)],
        ..Scene::default()
    };
    let with = place_of("generic_mage");
    let before = [
        Before::Able(Happens::Begins { who: 1, with }),
        Before::Other(monsters::Happens::Fights(1, Some(0))),
    ];
    let turn = Happens::Acts {
        who: 1,
        with,
        in_a_round: true,
    };
    let (lines, _) = one_turn(&scene, &before, turn);
    let is_read = |line: &&String| line.starts_with("read");
    assert_eq!(lines.iter().find(is_read), None);
}

/// Dan in the shape of a monster that can do these things, who has learned them no better than this.
/// They fight Ann, who has a weapon, and have ten followers in a room where nobody may have more. None
/// of the shapes that players can take today has such a procedure: this is for one that is added.
fn in_such_a_shape(name: &str, learned: &[(Skill, u8)]) -> (Vec<String>, Able) {
    let (ann, dan, bear) = (0, 1, 2);
    let mut land = rooms(1);
    land.rooms_before = 499;
    let player = |name| Character {
        body: 0,
        classes: 2,
        level: 20,
        own: Some(Own::default()),
        ..healthy(name)
    };
    land.characters = vec![player("Ann"), player("Dan"), healthy("a bear")];
    takes_shape(&mut land.characters, dan, bear, None);
    land.items.push(Thing {
        place: Place::Worn(ann, WIELDED),
        kind: WEAPON,
        ..Thing::default()
    });
    let with = place_of(name);
    let mut before = Vec::new();
    for (what, known) in learned {
        before.push(Before::Able(Happens::Learns {
            who: bear,
            what: *what,
            known: *known,
        }));
    }
    for _ in 0..10 {
        let pup = land.characters.len();
        before.push(Before::Other(monsters::Happens::Follows(pup, bear)));
        land.characters.push(healthy("a pup"));
    }
    before.push(Before::Able(Happens::Left {
        who: bear,
        lost: 0,
        mana: 100,
        movement: 100,
    }));
    before.push(Before::Other(monsters::Happens::Fights(bear, Some(ann))));
    land.ask_monsters();
    let scene = Scene {
        land,
        connections: vec![Some(ann), Some(bear)],
        ..Scene::default()
    };
    let turn = Happens::Acts {
        who: bear,
        with,
        in_a_round: true,
    };
    one_turn(&scene, &before, turn)
}

/// They would read "You can not possibly have any more followers than you do now!" in each round of a
/// fight, though they had called nobody.
#[test]
fn a_player_reads_nothing_of_what_their_shape_thinks() {
    let (lines, _) = in_such_a_shape("generic_psi", &[(Skill::PhantasmalKiller, 95)]);
    let is_read = |line: &&String| line.starts_with("read");
    assert_eq!(lines.iter().find(is_read), None);
}

/// They would know this to 90 percent as soon as the enemy of their shape held a weapon.
#[test]
fn a_shape_teaches_no_player_to_disarm() {
    let (_, able) = in_such_a_shape("generic_warrior", &[(Skill::Disarm, 30)]);
    assert_eq!(able.knows, [(Skill::Disarm.number().into(), 30)]);
}

/// Only `logic_new_skill_saves` uses the exponential function. Compare the actual
/// judges of both stuns for every possible difference between two levels.
fn stuns_at_every_level(server: &mut Server) {
    let moves = [Skill::Stun, Skill::Pinch].map(|what| i64::from(what.number()));
    let mut seen = [false; 4];
    for difference in -255_i64..=255 {
        let mut land = rooms(1);
        for level in [255 + difference.min(0), 255 - difference.max(0)] {
            land.characters.push(Character {
                level,
                ..healthy("a fighter")
            });
        }
        land.ask_monsters();
        let scene = Scene {
            land,
            ..Scene::default()
        };
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let ready = Before::Able(Happens::Left {
            who: 0,
            lost: 0,
            mana: 100,
            movement: 30,
        });
        let fight = Before::Other(monsters::Happens::Fights(0, Some(1)));
        ready.happens(&scene, server, &mut ours);
        fight.happens(&scene, server, &mut ours);
        let theirs = server.worth(0);
        let expected = i64::from(stuns_by_level(difference as i32));
        for (number, worth) in ours.worth(0, &moves) {
            assert!(
                theirs.contains(&(number, expected)),
                "{difference}: {number}"
            );
            assert_eq!(worth, expected, "{difference}: {number}");
            seen[usize::try_from(worth).unwrap()] = true;
        }
    }
    assert_eq!(seen, [true; 4]);
}

/// How much something is worth for whatever numbers is proved, in `conformance/equal/src/ability.rs`. This
/// shows that the right numbers are looked up, and what no proof says: what is done then, what it costs, what
/// is read of it and which random numbers are drawn.
#[test]
fn a_monster_does_what_it_does_in_the_server() {
    let mut server = Server::new(program());
    stuns_at_every_level(&mut server);
    let judged = judged();
    let of_use = |what: Skill| format!("{} is of use", what.terms().name);
    let mut outcomes: Vec<_> = judged.iter().map(|what| of_use(*what)).collect();
    outcomes.extend(
        [
            "something is done",
            "nothing is done",
            "a spell fails",
            "it stands up",
            "a player in this shape does something",
            "it leads as many as it can",
        ]
        .map(Into::into),
    );
    let outcomes: Vec<&str> = outcomes.iter().map(String::as_str).collect();
    reaches(&outcomes, 400, some_occasion, |case| {
        let turns = Turns {
            procedures: vec![None; case.scene.land.characters.len()],
            seed: case.seed,
            ..Turns::default()
        };
        server.lay_out(&case.scene);
        server.prepare(&case.scene, &turns);
        let mut ours = Ours::new(&case.scene);
        ours.prepare(&turns);
        for step in &case.before {
            step.happens(&case.scene, &mut server, &mut ours);
        }
        assert_eq!(ours.hunters(), server.hunters(), "before its turn");
        let characters = &case.scene.land.characters;
        let who = case.who;
        let is_shape = characters[who].shape_of.is_some();
        let follows =
            |step: &&Before| matches!(step, Before::Other(monsters::Happens::Follows(..)));
        let leads = case.before.iter().filter(follows).count() == 10;
        for turn in &case.turns {
            // Also compare what no current procedure tries. Only what one uses has
            // to be of use at least once.
            let theirs = server.worth(who);
            let all: Vec<_> = theirs.iter().map(|(what, _)| *what).collect();
            assert_eq!(ours.worth(who, &all), theirs, "how much each is worth");
            for (what, worth) in &theirs {
                let what = Skill::from_number(*what as i32).unwrap();
                if judged.contains(&what) {
                    cover(*worth > 0, of_use(what));
                }
            }
            // Those who read of it only because the server has thought about it.
            assert_eq!(ours.hunters(), server.hunters(), "as it thinks");
            let mana = ours.able(who).mana[0];
            server.is_able(*turn);
            ours.is_able(*turn);
            let lines = ours.hunters();
            assert_eq!(lines, server.hunters(), "its turn");
            assert_eq!(ours.able(who), server.able(who), "what is left");
            let has = |what: &str| lines.iter().any(|line| line.starts_with(what));
            let does = has("sets-off");
            cover(does, "something is done");
            cover(does && is_shape, "a player in this shape does something");
            cover(leads, "it leads as many as it can");
            cover(!has("acted"), "nothing is done");
            cover(!does && ours.able(who).mana[0] < mana, "a spell fails");
            cover(
                !does && has("acted") && ours.able(who).mana[0] == mana,
                "it stands up",
            );
        }
        assert_eq!(server.draw(), ours.draw(), "they draw other random numbers");
    });
}
