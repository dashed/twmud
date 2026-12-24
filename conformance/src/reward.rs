//! Who gets experience for a kill, in the C++ server (`drive/combat.c`) and in the `World` of `game`.

use game::class::{Class, Levels};
use game::world::flags::{AffectFlags, MonsterFlags};
use game::world::live::{CharacterId, Charm, Item, World};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use rules::experience::Learned;

use crate::combat::number::{AFF_GROUP, TYPE_HIT};
use crate::combat::{Answer, Server};
use crate::life::{god, player};
use crate::places::{Lowest, set_flags};
use crate::shapes::somebody_in;
use crate::world::{NOW, small};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Player,
    /// A player in the shape of a monster.
    Shape,
    Monster,
}

impl Body {
    fn flags(self) -> MonsterFlags {
        match self {
            Body::Player => MonsterFlags::default(),
            Body::Shape => MonsterFlags::ISNPC.with(MonsterFlags::POLYSELF),
            Body::Monster => MonsterFlags::ISNPC,
        }
    }

    pub fn plays(self) -> bool {
        self != Body::Monster
    }
}

/// Somebody who may have a part in a kill. The first of all leads whoever follows.
#[derive(Clone, Copy, Debug)]
pub struct Member {
    /// A monster and a shape have one here, of a warrior.
    pub levels: Levels,
    pub body: Body,
    pub is_god: bool,
    pub is_grouped: bool,
    pub is_there: bool,
    pub follows: bool,
}

/// What a monster with one hit point would be worth here. No monster is worth less.
pub const LEAST_WORTH: i64 = 20;

/// Somebody whom one of them kills.
#[derive(Clone, Copy, Debug)]
pub struct Victim {
    pub body: Body,
    pub experience: i64,
}

/// A kill in the `World`.
pub struct Kill {
    /// The experience of each before it.
    pub before: Vec<i64>,
    /// Who has a part in it, in their order, and what they learn by it.
    pub parts: Vec<(usize, Option<Learned>)>,
}

/// One of them kills somebody.
pub fn kill_in_rust(people: &[Member], killer: usize, victim: Victim) -> Kill {
    let worth = victim.experience;
    // The more hit points, the more it is worth: `balance_exp`.
    let mut monsters = monster(1, MonsterFlags::default(), 1, 2 * (worth - LEAST_WORTH));
    for (who, one) in people.iter().enumerate() {
        let level = one.levels.learner().highest();
        monsters += &monster(2 + who, one.body.flags(), level, 1);
    }
    let mut world = World::new(small(&monsters));
    let rooms = [1, 2].map(|number| world.find_room(RoomNumber(number)).expect("a room"));
    let mut enter = |who: usize, one: &Member| {
        let id = match one.body {
            Body::Player if one.is_god => god(&mut world, 0, one.levels),
            Body::Player => player(&mut world, 0, one.levels),
            Body::Shape | Body::Monster => {
                let number = i32::try_from(2 + who).unwrap();
                let made = world.new_monster(MonsterNumber(number), NOW, &mut Lowest);
                let made = made.unwrap();
                if one.body == Body::Shape {
                    somebody_in(&mut world, made, one.levels);
                }
                made
            }
        };
        let _ = world.enter(id, rooms[usize::from(!one.is_there)]).unwrap();
        assert_eq!(world.character(id).unwrap().life().levels(), one.levels);
        id
    };
    let ids = people.iter().enumerate().map(|(who, one)| enter(who, one));
    let ids: Vec<CharacterId> = ids.collect();
    for (who, one) in people.iter().enumerate() {
        if who > 0 && one.follows {
            world.follow(ids[who], ids[0]).unwrap();
        }
    }
    for (who, one) in people.iter().enumerate() {
        if one.is_grouped {
            set_flags(&mut world, ids[who], AffectFlags::GROUP);
        }
    }
    let experience = |world: &World, who| world.character(who).unwrap().life().experience();
    let before = ids.iter().map(|who| experience(&world, *who)).collect();
    let victim = match victim.body {
        Body::Player => player(&mut world, worth, Levels::one(Class::Warrior, 1)),
        Body::Monster => world
            .new_monster(MonsterNumber(1), NOW, &mut Lowest)
            .unwrap(),
        Body::Shape => unreachable!("whoever dies in a shape is themselves again first"),
    };
    let room = rooms[usize::from(!people[killer].is_there)];
    let _ = world.enter(victim, room).unwrap();
    assert_eq!(experience(&world, victim), worth);
    let place = |who| {
        let place = ids.iter().position(|other| *other == who);
        place.expect("one of them")
    };
    let death = world.kill(victim).expect("it lived");
    let (death, rewards) = world.reward(death, ids[killer]);
    world.revive(death);
    let parts = rewards.into_iter().map(|reward| {
        let learned = reward.learned;
        let now = experience(&world, reward.who);
        assert!(learned.is_none_or(|learned| learned.experience == now));
        (place(reward.who), learned)
    });
    let parts = parts.collect();
    Kill { before, parts }
}

/// The server's answer to the same kill, when they have so much experience before it.
pub fn kill_in_cpp(
    server: &mut Server,
    people: &[Member],
    before: &[i64],
    killer: usize,
    victim: Victim,
) -> Answer {
    let room = |one: &Member| u8::from(!one.is_there);
    for request in ["new", "room 0 0", "room 0 0"] {
        server.set(request);
    }
    for (who, one) in people.iter().enumerate() {
        server.set(format_args!("character {}", room(one)));
        for (class, level) in one.levels.0.into_iter().enumerate() {
            server.set(format_args!("be {who} level_{class} {level}"));
        }
        server.set(format_args!("be {who} experience {}", before[who]));
        server.set(format_args!("be {who} trust {}", u8::from(one.is_god)));
        server.set(format_args!("be {who} body {}", one.body.flags().0));
        if who > 0 && one.follows {
            server.set(format_args!("follow {who} 0"));
        }
    }
    // Whoever begins to follow leaves the group that they were in.
    for (who, one) in people.iter().enumerate() {
        let flags = if one.is_grouped { AFF_GROUP } else { 0 };
        server.set(format_args!("be {who} affected {flags}"));
    }
    let dead = people.len();
    server.set(format_args!("character {}", room(&people[killer])));
    server.set(format_args!(
        "be {dead} level_{} 1",
        Class::Warrior as usize
    ));
    server.set(format_args!("be {dead} body {}", victim.body.flags().0));
    server.set(format_args!("be {dead} experience {}", victim.experience));
    server.set(format_args!("be {dead} hit 1"));
    server.set(format_args!("choices{}", " 0".repeat(200)));
    server.does(format_args!("damage {killer} {dead} 100 {TYPE_HIT}"))
}

/// Cat, Ben, Ann, a pet that obeys Ben, and whom they kill.
pub const HANDED_OVER: usize = 5;
const CAT: usize = 0;
const BEN: usize = 1;
const ANN: usize = 2;
const PET: usize = 3;
const PREY: usize = 4;

/// Ben leads a group with Ann and the pet. Then Ben follows Cat, who takes Ben in. Who has a part in
/// what one of them kills after it.
pub fn handed_over_in_rust(killer: usize) -> Vec<usize> {
    let kinds = (1..=2).map(|number| monster(number, MonsterFlags::default(), 1, 1));
    let mut world = World::new(small(&kinds.collect::<String>()));
    let room = world.find_room(RoomNumber(1)).expect("a room");
    let people: [CharacterId; HANDED_OVER] = std::array::from_fn(|who| match who {
        CAT | BEN | ANN => player(&mut world, 0, Levels::one(Class::Warrior, 10)),
        _ => {
            let made = world.new_monster(MonsterNumber(1), NOW, &mut Lowest);
            made.unwrap()
        }
    });
    for who in people {
        let _ = world.enter(who, room).unwrap();
    }
    world.follow(people[ANN], people[BEN]).unwrap();
    let charm = Charm::ForGood;
    world.charm(people[PET], people[BEN], charm).unwrap();
    for who in [BEN, ANN, PET] {
        world.take_in(people[BEN], people[who]).unwrap();
    }
    world.follow(people[BEN], people[CAT]).unwrap();
    for who in [CAT, BEN] {
        world.take_in(people[CAT], people[who]).unwrap();
    }
    let death = world.kill(people[PREY]).expect("it lived");
    let (death, rewards) = world.reward(death, people[killer]);
    world.revive(death);
    let place = |who| people.iter().position(|other| *other == who).unwrap();
    rewards.iter().map(|reward| place(reward.who)).collect()
}

/// The same in the server.
pub fn handed_over_in_cpp(server: &mut Server, killer: usize) -> Vec<usize> {
    for request in ["new", "room 0 0"] {
        server.set(request);
    }
    for who in 0..HANDED_OVER {
        server.set("character 0");
        server.set(format_args!(
            "be {who} level_{} 10",
            Class::Warrior as usize
        ));
        if who >= PET {
            server.set(format_args!("be {who} body {}", MonsterFlags::ISNPC.0));
        }
    }
    server.set(format_args!("be {PREY} hit 1"));
    server.set(format_args!("follow {ANN} {BEN}"));
    server.set(format_args!("follow {PET} {BEN}"));
    for who in [BEN, ANN] {
        server.set(format_args!("be {who} affected {AFF_GROUP}"));
    }
    let pet = AffectFlags::CHARM.with(AffectFlags::GROUP);
    server.set(format_args!("be {PET} affected {}", pet.0));
    server.set(format_args!("follow {BEN} {CAT}"));
    for who in [CAT, BEN] {
        server.set(format_args!("be {who} affected {AFF_GROUP}"));
    }
    server.set(format_args!("choices{}", " 0".repeat(200)));
    let killed = server.does(format_args!("damage {killer} {PREY} 100 {TYPE_HIT}"));
    let parts = killed.parts("experience").into_iter();
    parts
        .map(|part| usize::try_from(part[0]).unwrap())
        .collect()
}

/// A kind of monster, as its file has it. The letter N is for those with a number of hit points.
fn monster(number: usize, flags: MonsterFlags, level: u8, hit_points: i64) -> String {
    let flags = flags.0;
    format!(
        "#{number}\nbody~\na body~\nA body.\n~\n~\n{flags} 0 0 N\n{level} 20 10 {hit_points} 1d2+0\n\
         10 50\n8 8 0\n"
    )
}

/// Somebody who plays gains so much and loses it again, and another one like them dies: what they
/// learn, and what is left after the loss and after the death.
pub fn life_in_rust(levels: Levels, before: i64, by: i32) -> (Learned, i64, i64) {
    let mut world = World::new(small(&monster(1, MonsterFlags::default(), 1, 1)));
    let one = player(&mut world, before, levels);
    let learned = world.learn(one, by).expect("they play");
    world.forget(one, by);
    let left = world.character(one).unwrap().life().experience();
    let other = player(&mut world, before, levels);
    let death = world.kill(other).expect("they lived").unrewarded();
    let buried = world.bury(death, Item::new(ItemNumber::NONE), &mut Lowest);
    let dead = buried.expect("they were there").character;
    (learned, left, dead.life().experience())
}
