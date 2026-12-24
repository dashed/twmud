//! What goes along when somebody changes their body, and comes back with them, is the same as with the
//! server's own functions (`drive/effects.c`): how much of their life is left, their strength, whether
//! they are good, their gold, and whom they fight.

use conformance::effects::Server;
use conformance::effects::rust::{somebody, world};
use conformance::places::MONSTER;
use conformance::session::login;
use conformance::world::NOW;
use ephyra::Source;
use game::calendar::SECONDS_IN_A_YEAR;
use game::class::Levels;
use game::effects::Effects;
use game::effects::numbers::Numbers;
use game::random::Random;
use game::world::live::player::Player;
use game::world::live::{
    Causes, CharacterId, Condition, Conditions, Energy, Life, Money, Newcomer, OwnFlags, World,
};
use game::world::number::RoomNumber;
use rules::position::Position;

use super::steps::program;
use crate::{cover, reaches};

/// All dice together show this.
struct Shows(i32);

impl Random for Shows {
    fn number(&mut self, from: i32, _: i32) -> i32 {
        from
    }

    fn dice(&mut self, _: i32, _: i32) -> i32 {
        self.0
    }

    fn number_range(&mut self, from: i32, _: i32) -> i32 {
        from
    }
}

#[derive(Clone, Debug)]
struct Case {
    hit_points: i32,
    most: i32,
    /// For the dice of the other body.
    shows: i32,
    years: i64,
    mana: i16,
    movement: i16,
    alignment: i32,
    conditions: [i8; 3],
    gold: i32,
    /// How much of its life the other body loses, in percent.
    loses: i32,
    fights: bool,
    is_fought: bool,
}

fn case(g: &mut Source) -> Case {
    let most = g.int(1..2_000);
    let most = *g.weighted(&[(6, most), (1, 1), (1, 32_000)]);
    let left = g.int(1..=most);
    let shows = g.int(1..2_000);
    let loses = g.int(0..100);
    Case {
        // An item can give more than the most, for a while.
        hit_points: *g.weighted(&[(6, left), (2, most), (1, most + 40)]),
        most,
        shows: *g.weighted(&[(6, shows), (1, 1)]),
        years: g.int(0..120),
        mana: g.int(-30..2_000),
        movement: g.int(-30..500),
        alignment: g.int(-1_000..=1_000),
        conditions: [g.int(-1..=24), g.int(-1..=24), g.int(-1..=24)],
        gold: g.int(0..100_000),
        loses: *g.weighted(&[(3, loses), (1, 0), (1, 99)]),
        fights: g.bool(),
        is_fought: g.bool(),
    }
}

/// What the server says of a body, and whether it and the other one fight each other.
fn seen(world: &World, who: CharacterId, other: CharacterId) -> [i32; 10] {
    let is = world.character(who).unwrap();
    let conditions = is.conditions();
    [
        is.life().hit_points(),
        is.energy().mana().into(),
        is.energy().movement().into(),
        is.traits().alignment,
        conditions.of(Condition::Drunk).into(),
        conditions.of(Condition::Full).into(),
        conditions.of(Condition::Quenched).into(),
        world.money(who).unwrap().in_hand().cast_signed(),
        (world.opponent(who) == Some(other)).into(),
        (world.opponent(other) == Some(who)).into(),
    ]
}

#[test]
fn a_body_has_what_the_other_one_had() {
    let mut server = Server::new(program());
    let outcomes = [
        "less than a hit point is one",
        "more than the most",
        "wounded there",
        "a fight goes along",
    ];
    reaches(&outcomes, 4_000, case, |case| {
        let mut world = world();
        let room = world.find_room(RoomNumber(1)).unwrap();
        let [drunk, full, quenched] = case.conditions;
        let new = somebody(&mut world);
        let own = Newcomer {
            causes: Causes::new(
                Numbers {
                    most_hit_points: case.most,
                    born: NOW.0 - case.years * SECONDS_IN_A_YEAR,
                    ..Numbers::default()
                },
                OwnFlags::OfRace,
                Effects::default(),
            ),
            life: Life::new(
                case.hit_points,
                Position::Standing.into(),
                0,
                Levels::default(),
            ),
            energy: Energy::new(case.mana, case.movement),
            conditions: Conditions::new(drunk, full, quenched),
            money: Money::new(case.gold, 0),
            ..new.clone()
        };
        let mut own = own;
        own.traits.alignment = case.alignment;
        let who = world.enter_player(login("Zorbane"), own, Player::default());
        let other = world.enter_player(login("Melkorin"), new, Player::default());
        let mut dice = Shows(case.shows);
        let shape = world.new_monster(MONSTER, NOW, &mut dice).unwrap();
        for one in [who, other, shape] {
            let _ = world.enter(one, room).unwrap();
        }
        let there = world.numbers_of(shape).unwrap().most_hit_points;

        let _ = world.take_shape(who, shape, NOW).unwrap();
        let first = seen(&world, shape, other);
        let lost = first[0] * case.loses / 100;
        assert!(world.hurt(shape, lost).is_none());
        if case.fights {
            world.start_fight(shape, other).unwrap();
        }
        if case.is_fought {
            world.start_fight(other, shape).unwrap();
        }
        let _ = world.come_back(shape, NOW).unwrap();
        let ours = [first, seen(&world, who, other)];

        server.ask("player 0");
        let numbers: Vec<i64> = [
            case.hit_points.into(),
            case.most.into(),
            there.into(),
            case.years,
            case.mana.into(),
            case.movement.into(),
            case.alignment.into(),
            drunk.into(),
            full.into(),
            quenched.into(),
            case.gold.into(),
            case.loses.into(),
            case.fights.into(),
            case.is_fought.into(),
        ]
        .into();
        let numbers: Vec<String> = numbers.iter().map(i64::to_string).collect();
        let lines = server.lines(&format!("another {}", numbers.join(" ")));
        let theirs: Vec<Vec<i32>> = (lines.iter())
            .map(|line| line.split(' ').map(|n| n.parse().unwrap()).collect())
            .collect();
        assert_eq!(ours.map(Vec::from).to_vec(), theirs);

        cover(first[0] == 1 && case.hit_points > 1, outcomes[0]);
        cover(case.hit_points > case.most + 20, outcomes[1]);
        cover(lost > 0, outcomes[2]);
        cover(case.fights || case.is_fought, outcomes[3]);
    });
}
