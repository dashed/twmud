//! Mana and movement: what is paid, drained and comes back is the same as after the server's own
//! functions (`drive/effects.c`).

use conformance::compile::{self, Build};
use conformance::effects::Server;
use conformance::effects::rust::{somebody, world};
use conformance::session::login;
use game::world::live::player::Player;
use game::world::live::{CharacterId, Energy, Newcomer, World};

use super::steps::program;

/// Whom a player may strike.
const MONSTER: &str = "monster 0 0 0 0 0";

/// The numbers after a request, about somebody new whom luck neither helps nor hinders.
fn numbers(server: &mut Server, who: &str, request: &str) -> Vec<Vec<i32>> {
    for request in [who, "set learned 90", "set luck 40"] {
        server.ask(request);
    }
    let numbers = |line: &String| line.split(' ').map(|n| n.parse().unwrap()).collect();
    server.lines(request).iter().map(numbers).collect()
}

/// What `change` leaves to somebody who has so much mana and so much movement.
fn after(left: [i16; 2], change: impl FnOnce(&mut World, CharacterId)) -> [i32; 2] {
    let mut world = world();
    let one = Newcomer {
        energy: Energy::new(left[0], left[1]),
        ..somebody(&mut world)
    };
    let who = world.enter_player(login("Zorbane"), one, Player::default());
    change(&mut world, who);
    let energy = world.character(who).unwrap().energy();
    [energy.mana(), energy.movement()].map(i32::from)
}

/// Each skill takes its mana, also from somebody who has less, or nearly as little as there can be.
#[test]
fn a_skill_costs_its_mana() {
    let mut server = Server::new(program());
    let mut below = 0;
    for skill in 1..490 {
        for had in [20, i16::MIN + 9] {
            let line = numbers(&mut server, MONSTER, &format!("charge {skill} {had}"));
            let [left, cost] = line[0][..] else { panic!() };
            assert!(left <= had.into(), "{skill} gives mana: {had}, then {left}");
            let ours = after([had, 7], |world, who| world.pay_mana(who, cost));
            assert_eq!(ours, [left, 7]);
            below += usize::from(had > 0 && left < 0);
        }
    }
    assert!(below > 0, "nobody pays more than they have");
}

/// A gouge does not look whether somebody can still move, and nobody can move better for it.
#[test]
fn a_gouge_costs_its_movement() {
    let mut server = Server::new(program());
    for had in (-5..=15).chain(i16::MIN..=i16::MIN + 15) {
        let left = numbers(&mut server, MONSTER, &format!("gouge {had}"))[0][0];
        assert!(left < had.into() || had == i16::MIN, "{had}, then {left}");
        let ours = after([7, had], |world, who| world.pay_movement(who, 10));
        assert_eq!(ours, [7, left], "{had}");
    }
}

/// In the whole server, mana and movement are taken by `pay_mana` and `pay_move` alone, which stop
/// at the least that there is.
#[test]
fn everything_is_paid_in_one_place() {
    let (mut found, mut calls) = (Vec::new(), 0);
    for (file, line) in compile::lines(Build::Normal) {
        let points = ["GET_MANA", "GET_MOVE", "points.mana", "points.move"];
        let taken = line.split(';').any(|part| {
            let into = part.split_once("-=").map(|(into, _)| into);
            into.is_some_and(|into| points.iter().any(|name| into.contains(name)))
        });
        if taken {
            found.push(format!("{file}: {line}"));
        }
        calls += usize::from(line.contains("pay_mana(") || line.contains("pay_move("));
    }
    assert!(found.is_empty(), "{found:#?}");
    assert!(calls > 60, "only {calls} places take something");
}

/// In the whole server, nothing gives mana or movement to somebody who is in the game but `mana_back` and
/// `move_back`, which take nothing, and the hours.
#[test]
fn everything_comes_back_in_one_place() {
    let (mut found, mut hours, mut calls) = (Vec::new(), 0, 0);
    for (file, line) in compile::lines(Build::Normal) {
        for part in line.split(';') {
            let written = ["GET_MANA(", "GET_MOVE("].iter().find_map(|name| {
                let (_, behind) = part.trim_start().split_once(name)?;
                behind.split_once(" = ").or(behind.split_once("+="))
            });
            let up_to = ["GET_MAX_MANA", "GET_MAX_MOVE", "mana_limit", "move_limit"];
            let gives =
                written.is_some_and(|(_, value)| up_to.iter().any(|most| value.contains(most)));
            let is_an_hour = part.contains("come_back(");
            // A program sets them, also to less.
            if (gives || part.contains("+=") && written.is_some())
                && !is_an_hour
                && !part.contains("with_more(")
                && !part.contains("GiveNumber(")
            {
                found.push(format!("{file}: {line}"));
            }
            hours += usize::from(is_an_hour && written.is_some());
        }
        calls += usize::from(line.contains("mana_back(") || line.contains("move_back("));
    }
    assert!(found.is_empty(), "{found:#?}");
    // Each pulse of an hour, and all those that somebody was away.
    assert_eq!(hours, 4);
    assert!(calls > 10, "only {calls} places give something back");
}

/// Nobody loses more than they have, and nobody gets or loses anything by draining somebody who has
/// less than nothing. Otherwise half of it goes to the other one.
#[test]
fn a_drain_takes_what_is_there() {
    let mut server = Server::new(program());
    let mut drain = |left: i16, had: i16| {
        let line = numbers(&mut server, MONSTER, &format!("drain {left} {had}"));
        <[i32; 3]>::try_from(line[0].as_slice()).unwrap()
    };
    let [left, _, most] = drain(1000, 0);
    let strength = 1000 - left;
    let most = i16::try_from(most).unwrap();
    assert!(strength > 5, "{strength}");
    let below = [i16::MIN, -20_000, -100, -2, -1];
    for left in below.into_iter().chain(0..=2 * strength as i16) {
        // Whoever has less than nothing cannot use the skill.
        for had in [0, 40, most - 3, most, most + 1, most + 500] {
            let [left_after, has, _] = drain(left, had);
            assert!(has >= had.into(), "{had}, then {has}, by draining {left}");
            let mut world = world();
            let mut come = |mana, movement| {
                let one = Newcomer {
                    energy: Energy::new(mana, movement),
                    ..somebody(&mut world)
                };
                world.enter_player(login("one"), one, Player::default())
            };
            let (from, to) = (come(left, left), come(had, had));
            let taken = world.drain_mana(to, from, strength, most);
            assert_eq!(i32::from(taken), i32::from(left) - left_after);
            assert_eq!(world.drain_movement(to, from, strength, most), taken);
            let after = [from, to].map(|who| world.character(who).unwrap().energy());
            let expected = [left_after, has].map(|n| i16::try_from(n).unwrap());
            assert_eq!(after.map(|is| is.mana()), expected, "{left}, {had}");
            assert_eq!(after.map(|is| is.movement()), expected, "{left}, {had}");
        }
    }
}

/// What comes back with the hours stops at the most, and who has more is cut down to it.
#[test]
fn a_rest_stops_at_the_most() {
    let mut server = Server::new(program());
    let (mut whole, mut stopped, mut cut) = (0, 0, 0);
    for left in (-30..=400).step_by(3).map(|left: i16| [left, 370 - left]) {
        let lines = numbers(
            &mut server,
            "player 0",
            &format!("rest {} {}", left[0], left[1]),
        );
        let ours = after(left, |world, who| {
            let [mana, movement] = [0, 1].map(|of| lines[of][1] as u32);
            let most = [0, 1].map(|of| lines[of][2] as i16);
            world.recover_energy(who, mana, movement, Energy::new(most[0], most[1]));
        });
        assert_eq!(ours, [lines[0][0], lines[1][0]], "{left:?}");
        for (line, left) in lines.iter().zip(left.map(i32::from)) {
            whole += usize::from(line[0] == left + line[1]);
            stopped += usize::from(left <= line[2] && left + line[1] > line[2]);
            cut += usize::from(left > line[2]);
        }
    }
    assert!(
        whole > 0 && stopped > 0 && cut > 0,
        "{whole} {stopped} {cut}"
    );
}

/// What comes back in another way stops at the most as well. It takes nothing from whoever has more, and
/// neither does somebody who gives back all.
#[test]
fn nobody_loses_what_they_have_by_getting_more() {
    let mut server = Server::new(program());
    let (mut whole, mut stopped, mut kept) = (0, 0, 0);
    for points in [1, 50, 600] {
        for left in (-30..=700).step_by(7).map(|left: i16| [left, 670 - left]) {
            let request = format!("back {} {} {points}", left[0], left[1]);
            let lines = numbers(&mut server, "player 0", &request);
            let [most, fully] = [[lines[0][1], lines[1][1]], [lines[2][0], lines[2][1]]];
            let [mana, movement] = most.map(|most| i16::try_from(most).unwrap());
            let ours = after(left, |world, who| {
                world.mana_comes_back(who, points, mana);
                world.movement_comes_back(who, points, movement);
            });
            assert_eq!(ours, [lines[0][0], lines[1][0]], "{left:?}");
            for (of, had) in left.map(i32::from).into_iter().enumerate() {
                assert_eq!(fully[of], had.max(most[of]), "{left:?}");
                whole += usize::from(ours[of] == had + points as i32);
                stopped += usize::from(had < most[of] && ours[of] == most[of]);
                kept += usize::from(had > most[of]);
            }
        }
    }
    assert!(
        whole > 0 && stopped > 0 && kept > 0,
        "{whole} {stopped} {kept}"
    );
}
