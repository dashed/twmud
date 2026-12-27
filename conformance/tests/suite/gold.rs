//! What becomes of gold, in the whole game.

use std::fs;

use conformance::compile::{Build, lines};
use conformance::effects::rust::somebody;
use conformance::places::{
    GROUP, Lowest, MONSTER, Ours, Refused, Seen, Server, Step, blank, definitions,
};
use conformance::save::Save;
use conformance::session::{Body, Game, hex, login};
use conformance::spock::{agrees, differs};
use conformance::world::NOW;
use ephyra::Source;
use game::class::{Class, Levels};
use game::world::code::ItemKind;
use game::world::live::money::{CannotHeap, CannotPay, Coins, MOST, Money, Outside, Purse};
use game::world::live::player::Player;
use game::world::live::{CharacterId, ItemId, Life, Place, Things, World};
use game::world::number::{ItemNumber, RoomNumber};
use rules::position::Position;

use crate::sweep::KNOWN_UNDEFINED;
use crate::{cover, places, reaches, spock_test};

/// Whoever is given gold has a program for it, and the server made a pile of coins for that. It ended
/// itself when there were none to make it of.
#[test]
fn a_gift_of_nothing_ends_no_server() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set zorbane trust 9");
    game.see("set mirabel gold 0");
    // What the player reads of it, and the god who stands beside them.
    let types = |game: &mut Game, line: &str| {
        game.send(player, line);
        let seen = game.see("pulse");
        [player, god].map(|client| seen.clients[&client].text())
    };
    // Monsters of the first city, as they are in the files.
    for (number, name) in [(3065, "beggar"), (3072, "guard"), (3061, "janitor")] {
        let line = hex(format!("load mob {number}").as_bytes());
        game.see(&format!("do zorbane {line}"));
        let [read, seen] = types(&mut game, &format!("give 0 coins {name}"));
        assert!(read.contains("Ok."), "{name}: {read:?}");
        assert!(!seen.contains("gives some gold"), "{name}: {seen:?}");
    }
    // One coin is a gift, and it goes to them.
    game.see("set mirabel gold 1");
    let [read, seen] = types(&mut game, "give 1 coins beggar");
    assert!(read.contains("Ok."), "{read:?}");
    assert!(seen.contains("gives some gold to"), "{seen:?}");
    let [read, _] = types(&mut game, "gold");
    assert!(read.contains("You carry 0 gold"), "{read:?}");
    game.end();
}

/// The bank refused what somebody could not carry, and then the game did too, for another reason. Whoever
/// repairs things asked "To who?" for a gift of coins to somebody else, and then they got it.
#[test]
fn whoever_is_refused_reads_it_once() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, one, other] = ["zorbane", "mirabel", "corvin"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 2638"));
        client
    });
    game.see("set zorbane trust 9");
    game.see("set mirabel gold 2000000");
    game.see("set mirabel bank 100");
    let read = game.types(one, "withdraw 100").text();
    assert!(read.contains("can not possibly carry any more"), "{read:?}");
    assert!(!read.contains("cannot do that here"), "{read:?}");

    // They repair things, as they are in the files.
    game.types(god, "load mob 3071");
    game.see("set corvin gold 0");
    let read = game.types(one, "give 5 coins corvin").text();
    assert!(
        read.contains("Ok.") && !read.contains("To who?"),
        "{read:?}"
    );
    let read = game.types(other, "gold").text();
    assert!(read.contains("You carry 5 gold"), "{read:?}");
    let read = game.types(one, "give").text();
    assert!(!read.contains("Give what?"), "{read:?}");
    game.end();
}

/// Whoever wanted to drop coins read that they cannot do that yet.
#[test]
fn coins_can_be_dropped() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [one, other] = ["mirabel", "corvin"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set mirabel gold 10");
    game.see("set corvin gold 0");
    for (line, answer, left) in [
        ("drop 4 coins", "OK.", 6),
        ("drop 7 coins", "You haven't got that many coins!", 6),
        ("drop 0 coins", "OK.", 6),
        ("drop -5 coins", "You do not have that item.", 6),
        ("drop 1 coin", "OK.", 5),
        ("drop 2 swords", "Sorry, you can't do that (yet)...", 5),
    ] {
        let read = game.types(one, line).text();
        assert!(read.contains(answer), "{line}: {read:?}");
        let read = game.types(one, "gold").text();
        assert!(read.contains(&format!("You carry {left} gold")), "{read:?}");
    }
    for (line, coins) in [("get coin", 1), ("get coins", 4)] {
        let read = game.types(other, line).text();
        assert!(
            read.contains(&format!("There was {coins} coins.")),
            "{read:?}"
        );
    }
    let read = game.types(other, "get coins").text();
    assert!(!read.contains("There was"), "{read:?}");
    let read = game.types(other, "gold").text();
    assert!(read.contains("You carry 5 gold"), "{read:?}");
    game.end();
}

/// So many coins an `int` of the C++ server can hold: `MOST_GOLD` in utils.h.
const FULL: i64 = i32::MAX as i64;

/// Whoever got more than that had a debt of as many.
#[test]
fn what_does_not_fit_is_no_debt() {
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    game.see("set zorbane trust 9");
    let step = |game: &mut Game, has: i64, who: u32, line: &str, answer: &str, then: [i64; 2]| {
        game.see(&format!("set mirabel gold {has}"));
        let read = game.types(who, line).text();
        assert!(read.contains(answer), "{line}: {read:?}");
        let read = game.types(player, "gold").text();
        let [hand, bank] = then;
        let gold = format!("You carry {hand} gold and have {bank} in the bank.");
        assert!(read.contains(&gold), "{line}: {read:?}");
    };
    let gift = |coins: i64| format!("give {coins} coins mirabel");
    let refused = "That person cant carry any more coins.";
    step(&mut game, 5, god, &gift(FULL), refused, [5, 0]);
    step(&mut game, 5, god, &gift(FULL - 4), refused, [5, 0]);
    step(&mut game, 5, god, &gift(FULL - 5), "Ok.", [FULL, 0]);

    step(
        &mut game,
        FULL,
        player,
        &format!("drop {FULL} coins"),
        "OK.",
        [0, 0],
    );
    let refused = "You can't possible carry any more coins!";
    step(&mut game, 1, player, "get coins", refused, [1, 0]);
    let all = format!("There was {FULL} coins.");
    step(&mut game, 0, player, "get coins", &all, [FULL, 0]);

    game.see("place mirabel 2638");
    step(&mut game, 5, player, "deposit 5", "Thank you.", [0, 5]);
    let refused = "Regulations only allow";
    step(
        &mut game,
        FULL,
        player,
        &format!("deposit {FULL}"),
        refused,
        [FULL, 5],
    );
    let reports = game.sanitizer_reports();
    let known = |report: &&String| !KNOWN_UNDEFINED.iter().any(|file| report.starts_with(file));
    let new: Vec<_> = reports.iter().filter(known).collect();
    assert!(new.is_empty(), "{new:?}");
    game.end();
}

/// The rent was asked of the sum of what they have in hand and in the bank, which had gone round its
/// end. So they were taken for poor, and lost all of it, with everything else that they had.
#[test]
fn nobody_is_too_rich_for_the_rent() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let player = game.make("mirabel");
    game.types(player, "1");
    game.see("place mirabel 2638");
    game.see("set mirabel gold 5");
    assert!(
        game.types(player, "deposit 5")
            .text()
            .contains("Thank you.")
    );
    game.see(&format!("set mirabel gold {FULL}"));
    let all = format!("You carry {FULL} gold and have 5 in the bank.");
    game.see("give mirabel 3013");
    let has = |game: &mut Game, line: &str| {
        let [gold, things] = ["gold", "inventory"].map(|line| game.types(player, line).text());
        let is_there = [gold.contains(&all), things.contains("biscuit")];
        assert_eq!(is_there, [true; 2], "{line}: {gold:?} {things:?}");
    };
    has(&mut game, "before");
    game.types(player, "quit");
    let back = game.types(player, "1").text();
    has(&mut game, &back);
    game.end();
}

/// A bend in a hallway, where nobody lives, and a room of an arena.
const HALLWAY: i64 = 1531;
const ARENA: i64 = 452;
/// Nobody but polymorph makes this kind of wolf.
const WOLF: u32 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Alone,
    /// Another player or lightning has killed them.
    Murdered,
    /// They are a wolf.
    InAShape,
    InTheArena,
}

/// What is left of whoever has died.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    /// In hand and in the bank.
    money: [i64; 2],
    /// The room in which the corpse lies, and the coins in it.
    corpse: Option<(i64, i64)>,
    /// Whether a demon has brought it there.
    is_brought: bool,
}

/// The gold of a player who dies goes to their bank up to level 125, and their corpse to room 3032 up to
/// level 90 or if somebody has murdered them. Without that room it goes to room 3001, and without that
/// to the void. The Rust server left all of it where they died. The C++ server had a debt in the bank
/// when the sum went round its end: what the bank has no room for lies in the corpse now.
#[test]
fn both_leave_the_same_of_the_dead() {
    use How::{Alone, InAShape, InTheArena, Murdered};
    let mut game = Game::start(Build::Normal);
    for (level, how, hand, bank, without) in [
        (20, Alone, 777, 5, 0),
        (90, Alone, 777, 5, 0),
        (91, Alone, 777, 5, 0),
        (91, Murdered, 777, 5, 0),
        (125, Alone, 777, 5, 0),
        (126, Alone, 777, 5, 0),
        (126, Murdered, 777, 5, 0),
        (20, InAShape, 777, 5, 0),
        (91, InAShape, 777, 5, 0),
        (20, InTheArena, 777, 5, 0),
        (20, Alone, FULL, 5, 0),
        (20, Alone, 5, FULL - 5, 0),
        (20, Alone, 7, FULL - 5, 0),
        (20, Alone, FULL, FULL, 0),
        (20, Alone, 0, FULL, 0),
        // The rooms are gone for good, so these come last.
        (20, Alone, 777, 5, 1),
        (91, Murdered, 777, 5, 1),
        (20, Alone, 777, 5, 2),
        (91, Alone, 777, 5, 2),
    ] {
        let case = format!("level {level}, {how:?}, {hand} and {bank} coins, {without} rooms gone");
        let ours = dies(level, how, [hand, bank], without);

        game.start_again(1);
        let died = if how == InTheArena { ARENA } else { HALLWAY };
        let [god, _] = ["zorbane", "mirabel"].map(|name| {
            let client = game.make(name);
            game.types(client, "1");
            game.see(&format!("place {name} {died}"));
            client
        });
        game.see("set zorbane trust 9");
        for room in &MORGUES[..without] {
            if game.ask(&format!("room {room}")) == ["1"] {
                game.see(&format!("raze {room}"));
            }
            assert_eq!(game.ask(&format!("room {room}")), ["0"]);
        }
        let murdered = i64::from(how == Murdered);
        for (what, value) in [
            ("level", level),
            ("gold", hand),
            ("bank", bank),
            ("murdered", murdered),
        ] {
            game.see(&format!("set mirabel {what} {value}"));
        }
        let mut body = "mirabel";
        if how == InAShape {
            body = "wolf";
            game.see(&format!("comes wolf {WOLF} {died}"));
            game.see("becomes mirabel wolf");
        }
        // Whoever stands there sees the demon come, and nothing else is there.
        let lies = ours.corpse.map_or(died, |(room, _)| room);
        game.see(&format!("place zorbane {lies}"));
        game.types(god, "purge");
        game.see(&format!("ends {body} die"));
        game.see("set zorbane gold 0");
        let read = game.types(god, "get coins corpse").text();
        let is_brought = read.contains("a demon arrives with the corpse of Mirabel");
        let is_there = !read.contains("You do not see or have the corpse");
        let has = game.types(god, "gold").text();
        let coins = has
            .split_once("You carry ")
            .map(|(_, rest)| rest.split_once(' '));
        let coins = coins.flatten().and_then(|(coins, _)| coins.parse().ok());
        if how == InTheArena {
            game.see("do mirabel 73617665");
        }
        let save = fs::read(game.lib().join("players.d/m/mirabel")).unwrap();
        let points = Save::decode(&save).expect("a whole save").points;
        let theirs = Left {
            money: [points.gold.into(), points.bank.into()],
            corpse: is_there.then(|| (lies, coins.unwrap())),
            is_brought,
        };
        assert_eq!(theirs, ours, "{case}: {read:?} {has:?}");
    }
    game.end();
}

const MORGUES: [i64; 3] = [3032, 3001, 0];

/// A player of this level dies in Rust, where the first so many rooms for corpses are gone.
fn dies(level: i64, how: How, [hand, bank]: [i64; 2], without: usize) -> Left {
    let mut definitions = definitions().clone();
    let room = definitions.rooms[&RoomNumber(1)].clone();
    definitions.rooms.insert(RoomNumber(0), room.clone());
    definitions.rooms.insert(RoomNumber(HALLWAY), room);
    let mut world = World::new(definitions);
    for room in &MORGUES[..without] {
        let room = world.find_room(RoomNumber(*room)).unwrap();
        let _ = world.remove_room(room).unwrap();
    }
    let mut body = somebody(&mut world);
    let levels = Levels::one(Class::Warrior, level as u8);
    body.life = Life::new(9, Position::Standing.into(), 0, levels);
    body.money = Money::new(hand as i32, bank as i32);
    let who = world.enter_player(login("Somebody"), body, Player::default());
    let room = world.find_room(RoomNumber(HALLWAY)).unwrap();
    let _ = world.enter(who, room).unwrap();
    let mut dies = who;
    if how == How::InAShape {
        dies = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let _ = world.enter(dies, room).unwrap();
        let _ = world.take_shape(who, dies, NOW).unwrap();
    }
    let mut death = world.kill(dies).unwrap().unrewarded();
    if how == How::Murdered {
        death = death.for_the_morgue();
    }
    let gold = |money: Money| [money.in_hand(), money.in_bank()].map(i64::from);
    if how == How::InTheArena {
        world.revive(death);
        return Left {
            money: gold(world.money(who).unwrap()),
            corpse: None,
            is_brought: false,
        };
    }
    let buried = world.bury(death, blank(ItemNumber::NONE), &mut Lowest);
    let buried = buried.unwrap();
    let corpse = buried.corpse.unwrap();
    let mut inside = world.items_in(Place::Inside(corpse));
    let coins = inside.next().map(|pile| world.gold_in(Purse::Pile(pile)));
    let Some(Place::Room(lies)) = world.place(corpse) else {
        panic!("a corpse lies in a room");
    };
    assert!(buried.taken_to.is_none_or(|room| room == lies));
    let mut rooms = MORGUES.into_iter().chain([HALLWAY]);
    let number = rooms.find(|room| world.find_room(RoomNumber(*room)) == Some(lies));
    Left {
        money: gold(buried.money),
        corpse: number.map(|number| (number, coins.map_or(0, Option::unwrap))),
        is_brought: buried.taken_to.is_some(),
    }
}

/// Whoever is murdered comes to the morgue, whatever their level, and back to life while pkill is for
/// the arena. Neither goes for the death after that. If the disk refuses the save of the dead, they
/// stay in the game, and nothing but the death itself has taken that note away.
#[test]
fn a_murder_counts_for_one_death() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        client
    });
    game.see("set zorbane trust 9");
    for room in [HALLWAY, MORGUES[0]] {
        game.see(&format!("place zorbane {room}"));
        game.types(god, "purge");
    }
    // Whether she is still there, and where her corpse lies, which is gone then.
    let dies = |game: &mut Game, murdered: bool| {
        game.see(&format!("place mirabel {HALLWAY}"));
        game.see("set mirabel level 126");
        if murdered {
            game.see("set mirabel murdered 1");
        }
        let seen = game.see("ends mirabel die");
        let is_her = |body: &Body| body.name.eq_ignore_ascii_case("mirabel");
        let lives = seen.bodies.iter().any(is_her);
        let lies = [HALLWAY, MORGUES[0]].into_iter().find(|room| {
            game.see(&format!("place zorbane {room}"));
            let read = game.types(god, "look").text();
            game.types(god, "purge");
            // The demon that brings a corpse to the morgue names it as well.
            read.contains("The corpse of Mirabel is lying here.")
        });
        if !lives {
            game.types(player, "1");
        }
        (lives, lies)
    };
    assert_eq!(dies(&mut game, true), (false, Some(MORGUES[0])));
    assert_eq!(dies(&mut game, false), (false, Some(HALLWAY)));

    let in_the_way = game.lib().join("players.d/m/mirabel.tmp");
    fs::create_dir(&in_the_way).unwrap();
    assert_eq!(dies(&mut game, true), (true, Some(MORGUES[0])));
    fs::remove_dir(&in_the_way).unwrap();
    assert_eq!(dies(&mut game, false), (false, Some(HALLWAY)));

    game.types(god, "@set pkill 2");
    assert_eq!(dies(&mut game, true), (true, None));
    assert_eq!(dies(&mut game, false), (false, Some(HALLWAY)));
    game.end();
}

/// The throw is good enough for every roll. A bag worn where a thief may not
/// take it stays there, with no report that it changed hands.
fn a_thief_and_a_bag() {
    use crate::spells::{change, in_a_field, rig, somebody};
    use conformance::spells::{At, Event, PlayerFile, Thing};
    use game::skills::Skill;
    use game::world::flags::{AffectFlags, ItemFlags, MonsterFlags, RoomFlags};
    use game::world::live::Slot;

    let mut thief = somebody();
    thief.is_also(Class::Thief, 90);
    thief.abilities = [18; 5];
    thief.knows.push((Skill::Steal, 100));
    let mut other = somebody();
    other.is_also(Class::Warrior, 5);
    let mut place = in_a_field(vec![thief, other, somebody()]);
    place.flags = RoomFlags::ARENA;
    place
        .things
        .push(Thing::new(At::Worn(1, Slot::Body), ItemNumber(3032)));
    let line = "steal bag person1";
    let mut server = rig();
    let (theirs, _) = place.server_reads(&mut server, line, 1);
    let reads = |word: &str| {
        theirs
            .events
            .iter()
            .any(|e| matches!(e, Event::Reads { who: 0, text } if text.contains(word)))
    };
    assert!(reads("You can't steal an item from there!"));
    assert!(!reads("Got it!"));
    assert!(
        !theirs
            .events
            .iter()
            .any(|e| matches!(e, Event::Saved { .. })
                || matches!(e, Event::Logged(text) if text.contains("PLAYER STEAL")))
    );
    assert!(place.ours_reads(line, 1) == theirs, "a thief and a bag");
    // A wrist yields. Record the transfer, and save the thief before the other player.
    place.things[0].at = At::Worn(1, Slot::RightWrist);
    let mut named = place.clone();
    named.people[0].file = Some(PlayerFile {
        name: "testann",
        full: false,
    });
    named.people[1].file = Some(PlayerFile {
        name: "testbob",
        full: false,
    });
    let transfer = "steal bag testbob";
    let (taken, _) = named.server_reads(&mut server, transfer, 1);
    assert!(
        named.ours_reads(transfer, 1) == taken,
        "a bag changes hands"
    );
    assert_eq!(taken.things[0].at, [-1, 0]);
    assert!(
        taken
            .events
            .iter()
            .any(|e| matches!(e, Event::Logged(text) if text.starts_with("PLAYER STEAL: ")))
    );
    let saves = taken.events.iter().filter_map(|e| match e {
        Event::Saved { who } => Some(*who),
        _ => None,
    });
    assert!(saves.eq([0, 1]), "recipient saves first");
    // If the thief cannot save, the other player's file keeps the bag.
    named.people[0].file.as_mut().unwrap().full = true;
    let (failed, _) = named.server_reads(&mut server, transfer, 1);
    assert!(
        named.ours_reads(transfer, 1) == failed,
        "first save refused"
    );
    assert_eq!(failed.things[0].at, [-1, 0]);
    let saves = failed.events.iter().filter_map(|e| match e {
        Event::Saved { who } => Some(*who),
        _ => None,
    });
    assert!(saves.eq([0]), "only the recipient tried to save");
    // A player thirty levels ahead always notices. Only the thief gets the mark.
    let mut caught = place.clone();
    caught.people[1].is_also(Class::Warrior, 120);
    let (seen, _) = caught.server_reads(&mut server, line, 1);
    assert!(
        caught.ours_reads(line, 1) == seen,
        "a player catches the thief"
    );
    assert_eq!(seen.people[0].waits, 24);
    assert_eq!(seen.things[0].at, [Slot::RightWrist.number() as i64, 1]);
    let marks = seen.players.iter().filter_map(|row| row.last().copied());
    assert!(marks.eq([1, 0, 0]));
    // A monster has no save. The story with the gifts checks the actual files.
    place.people[1].gold = 2_000_000_000;
    place.people[1] = place.people[1].clone().into_monster();
    place.people[1].is_away = true;
    let compare = |server: &mut _, scene: &conformance::spells::Scene, line: &str, seed| {
        let (theirs, _) = scene.server_reads(server, line, seed);
        assert!(
            scene.ours_reads(line, seed) == theirs,
            "{line}, case {seed}"
        );
        theirs
    };
    for (n, slot) in Slot::ALL.into_iter().enumerate() {
        place.things[0].at = At::Worn(1, slot);
        compare(&mut server, &place, line, n as u64);
    }
    place.things[0].at = At::Carried(1);
    place.things.push(place.things[0].clone());
    let taken = compare(&mut server, &place, "steal 2.bag from person1", 20);
    assert_eq!(taken.things[0].at, [-1, 0]);
    assert_eq!(taken.things[1].at, [-1, 1]);
    place.things[1].flags = ItemFlags::NODROP;
    compare(&mut server, &place, line, 21);
    for seed in 1..=12 {
        let got = compare(&mut server, &place, "steal gold person1", seed);
        let coins = got.people[0].gold;
        assert!(coins > 0 && coins <= 1_000_000_000 && coins % 20_000_000 == 0);
        assert_eq!(coins + got.people[1].gold, 2_000_000_000);
    }
    place.people[0].gold = MOST - 1;
    let got = compare(&mut server, &place, "steal coins person1", 22);
    assert_eq!(got.people[0].gold, i64::from(MOST));
    place.people[0].knows.clear();
    place.people[0].is_god = true;
    compare(&mut server, &place, line, 23);
    place.people[0].is_god = false;
    // The full skill counts for waking somebody. Even a roll of one is enough here.
    place.people[0].knows.push((Skill::Steal, 1));
    place.people[0].abilities[3] = 1;
    place.people[1].position = Position::Sleeping;
    place.people[1].under = vec![(Skill::Sleep, 5, change(0, 0, AffectFlags::SLEEP.0))];
    for flag in [AffectFlags::default(), AffectFlags::SENSE_LIFE] {
        place.people[1].affected = flag;
        let got = compare(&mut server, &place, "steal coins person1", 24);
        assert_eq!(got.people[1].position, Position::Sitting as i64);
        assert_eq!(
            got.people[1].effects.is_empty(),
            flag == AffectFlags::SENSE_LIFE
        );
        assert!(got.events.iter().any(|e| matches!(
            e,
            Event::Struck {
                by: 1,
                who: 0,
                with: -1
            }
        )));
    }
    place.people[1].nature = MonsterFlags::NICE_THIEF;
    compare(&mut server, &place, "steal 2.bag person1", 25);
    place.flags = RoomFlags::NOSTEAL;
    let refused = compare(&mut server, &place, line, 26);
    assert_eq!(refused.drawn, 0);
}

/// A thief takes 1 to 50 percent, and one among the monsters 1 to 10. That many times the coins had no
/// room in the number.
#[test]
fn a_thief_gets_a_part_of_any_purse() {
    a_thief_and_a_bag();
    const RICH: i64 = 2_000_000_000;
    /// What one coin in a hundred is of it.
    const PART: i64 = RICH / 100;
    /// A pilferer.
    const THIEF: i64 = 9500;
    /// The Immortal Room, where no monster comes by itself.
    const ROOM: i64 = 373;
    let mut game = Game::start(Build::Sanitize);
    game.start_again(1);
    let [god, player] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} {ROOM}"));
        client
    });
    game.see("set zorbane trust 9");
    // Nobody steals from another player below level 5.
    game.see("set zorbane level 126");
    game.types(god, "purge");
    let mut parts = [Vec::new(), Vec::new()];
    let has = |game: &mut Game| {
        let read = game.types(player, "gold").text();
        let has = read.split_once("You carry ");
        let (_, has) = has.unwrap_or_else(|| panic!("{read:?}"));
        has.split(' ').next().unwrap().parse::<i64>().unwrap()
    };
    let mut steals = |game: &mut Game, which: usize| {
        let lost = RICH - has(game);
        if lost != 0 {
            assert_eq!(lost % PART, 0, "{lost}");
            parts[which].push(lost / PART);
            game.see(&format!("set mirabel gold {RICH}"));
        }
        parts[which].len()
    };
    game.see(&format!("set mirabel gold {RICH}"));
    for _ in 0..12 {
        game.see("set zorbane gold 0");
        game.types(god, "restore zorbane");
        let read = game.types(god, "steal coins mirabel").text();
        assert!(read.contains("Bingo! You got "), "{read:?}");
        steals(&mut game, 0);
    }
    game.see(&format!("place zorbane {}", MORGUES[0]));
    let mut turns = 0;
    while steals(&mut game, 1) < 6 {
        turns += 1;
        assert!(turns < 400, "nobody steals");
        // Each has one turn. With gold of their own they have no room for the part.
        game.see(&format!("comes thief {THIEF} {ROOM}"));
        game.types(god, "@set gold thief 0");
        game.see("run 30");
        game.see("ends thief extract");
    }
    let [by_hand, by_monster] = parts;
    assert_eq!(by_hand.len(), 12);
    assert!(
        by_hand.iter().all(|part| (1..=50).contains(part)),
        "{by_hand:?}"
    );
    assert!(by_hand.iter().any(|part| *part > 2), "{by_hand:?}");
    assert!(
        by_monster.iter().all(|part| (1..=10).contains(part)),
        "{by_monster:?}"
    );
    assert!(by_monster.iter().any(|part| *part > 1), "{by_monster:?}");
    let mut reports = game.sanitizer_reports();
    reports.retain(|report| !KNOWN_UNDEFINED.iter().any(|file| report.starts_with(file)));
    assert_eq!(reports, Vec::<String>::new());
    game.end();
}

/// Of ten coins among three, one was gone. Whoever could not carry any more was named to all who came
/// after them, in the place of what these got. And without a number, what was in the memory was split.
#[test]
fn what_does_not_divide_stays_with_whoever_splits() {
    const MEMBERS: [&str; 3] = ["mirabel", "corvin", "tamsin"];
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let clients = MEMBERS.map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        game.see(&format!("place {name} 373"));
        client
    });
    for follower in &clients[1..] {
        game.types(*follower, "follow mirabel");
    }
    for name in ["mirabel", "corvin", "tamsin"] {
        game.types(clients[0], &format!("group {name}"));
    }
    // What each has, then what is typed, and then what each reads and has.
    let mut splits = |line: &str, before: [i64; 3]| {
        for (name, gold) in MEMBERS.iter().zip(before) {
            game.see(&format!("set {name} gold {gold}"));
        }
        game.send(clients[0], line);
        let seen = game.see("pulse");
        let read = clients.map(|client| seen.clients[&client].text());
        let after = clients.map(|client| {
            let text = game.types(client, "gold").text();
            let (_, gold) = text.split_once("You carry ").expect("what they carry");
            gold.split(' ').next().unwrap().parse::<i64>().unwrap()
        });
        assert_eq!(
            after.iter().sum::<i64>(),
            before.iter().sum::<i64>(),
            "{line}"
        );
        (read, after)
    };

    let (read, after) = splits("split 10", [10, 0, 0]);
    assert_eq!(after, [4, 3, 3]);
    assert!(read[0].contains("You split 10 coins."), "{read:?}");
    for text in &read[1..] {
        assert!(
            text.contains("Mirabel splits 10 coins.\n\rYou receive 3 of them."),
            "{read:?}"
        );
    }

    // Tamsin came last into the group, and is asked first.
    let (read, after) = splits("split 10", [10, 0, 2_000_000]);
    assert_eq!(after, [7, 3, 2_000_000]);
    assert!(
        read[0].contains("Tamsin can not possibly carry any more coins!"),
        "{read:?}"
    );
    assert!(read[1].contains("You receive 3 of them."), "{read:?}");
    assert!(
        read[2].contains("You can not possibly carry any more coins!"),
        "{read:?}"
    );

    for line in ["split", "split all", "split -5", "split 11"] {
        let (read, after) = splits(line, [10, 0, 0]);
        assert_eq!(after, [10, 0, 0], "{line}");
        assert!(
            read[0].contains("You can't split more than you have !"),
            "{line}: {read:?}"
        );
    }
    game.end();
}

/// Spock has two of a group give, bank, drop, take and split their gold in the C++ server and in
/// Rust, and compares every purse with the model after each step.
#[test]
fn both_do_what_the_spec_says() {
    spock_test("spec/purses.spock")
        .driver("gold-driver", env!("CARGO_BIN_EXE_gold-driver"))
        .env("PLACES", places::program())
        .gives(&[
            agrees("gold_cpp"),
            agrees("gold_rust"),
            differs("gold_loses_the_rest", "Game::split", &["gold.has"]),
        ]);
}

/// The world outside keeps for what reason gold came and went.
#[test]
fn gold_comes_and_goes_for_a_reason() {
    let mut world = World::new(definitions().clone());
    let outside = |world: &World| {
        let all = [Outside::Save, Outside::New, Outside::Item].map(Purse::Outside);
        all.map(|purse| world.gold_in(purse).unwrap())
    };
    // A monster comes with new gold, and is taken away with it.
    let monster = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    world
        .pay(Purse::Outside(Outside::New), Purse::Hand(monster), 7)
        .unwrap();
    let new = world.money(monster).unwrap().in_hand();
    assert_eq!(outside(&world), [0, -i64::from(new), 0]);
    let all = Things::Go;
    let (body, _) = world.extract_character(monster, all).unwrap();
    assert_eq!(outside(&world), [0; 3]);

    // A player comes out of a save with theirs, and with a pile of coins, and goes back with both. An
    // item that is not in the world has its coins with it, as in a save.
    let body = body.with(Money::new(5, 9));
    let player = world.enter_player(login("Somebody"), body, Player::default());
    let mut pile = blank(ItemNumber::NONE);
    pile.kind = ItemKind::Money.into();
    pile.values[0] = 3;
    let pile = world.add_item(pile, Place::Carried(player)).unwrap();
    assert_eq!(outside(&world), [-14, 0, -3]);
    assert_eq!(world.item(pile).unwrap().values[0], 0);
    assert_eq!(world.values_as_saved(pile).unwrap()[0], 3);
    // Whoever takes a pile out of the world has its coins, and they are in the world no more.
    let taken = world.remove_item(pile).unwrap();
    assert_eq!(taken.values[0], 3);
    assert_eq!(outside(&world), [-14, 0, 0]);
    world.add_item(taken, Place::Carried(player)).unwrap();
    assert_eq!(outside(&world), [-14, 0, -3]);
    let all = Things::Go;
    let (_, left) = world.extract_unsaved(player, all).unwrap();
    assert_eq!(left.money, Money::new(5, 9));
    assert_eq!(outside(&world), [0; 3]);
}

/// Whoever takes the shape of a monster has in hand what they had, and nothing of what it had. What
/// is in the bank stays with their own body, and a save has both, whichever body is asked for.
#[test]
fn gold_in_hand_goes_along_into_a_shape() {
    let mut world = World::new(definitions().clone());
    let new = Purse::Outside(Outside::New);
    let [body, shape] = [(); 2].map(|()| world.new_monster(MONSTER, NOW, &mut Lowest).unwrap());
    let (body, _) = world.extract_character(body, Things::Go).unwrap();
    let body = body.with(Money::new(5, 9));
    let own = world.enter_player(login("Somebody"), body, Player::default());
    world.pay(new, Purse::Hand(shape), 7).unwrap();

    let _ = world.take_shape(own, shape, NOW).unwrap();
    assert_eq!(world.money(shape), Some(Money::new(5, 0)));
    assert_eq!(world.money(own), Some(Money::new(0, 9)));
    for body in [own, shape] {
        let save = world.to_save(body, NOW).unwrap();
        assert_eq!(save.money, Money::new(5, 9));
    }
    // What the monster had is gone for good.
    assert_eq!(world.gold_in(new), Some(0));

    world.pay(Purse::Hand(shape), new, 2).unwrap();
    let _ = world.come_back(shape, NOW).unwrap();
    assert_eq!(world.money(own), Some(Money::new(3, 9)));
    assert_eq!(world.money(shape), None);
    assert_eq!(world.check(), Vec::<String>::new());
}

/// Something is asked of a world. Each number stands for one of those who are, or were, there.
#[derive(Clone, Debug)]
struct Asked {
    what: What,
    who: usize,
    coins: u32,
}

#[derive(Clone, Debug)]
enum What {
    /// From one purse to another.
    Pays(usize, usize),
    Splits(Vec<usize>),
    /// From a purse, into another pile or into the hands of `who`.
    Heaps(usize, Option<usize>),
    Gathers(usize),
}

fn asked(g: &mut Source) -> Asked {
    let coins = match g.int(0u8..=5) {
        0 => g.int(0u32..=2),
        1 => MOST - g.int(0u32..=2),
        2 => MOST + g.int(1u32..=2),
        3 => g.int(0u32..=u32::MAX),
        _ => g.int(0u32..=100),
    };
    let any = |g: &mut Source| g.int(0usize..=99);
    let what = match g.int(0u8..=6) {
        0..=2 => What::Pays(any(g), any(g)),
        3 => What::Splits((0..g.int(0u8..=4)).map(|_| any(g)).collect()),
        4 | 5 => What::Heaps(any(g), g.bool().then(|| any(g))),
        _ => What::Gathers(any(g)),
    };
    let who = any(g);
    Asked { what, who, coins }
}

struct Purses {
    world: World,
    /// The last one is gone.
    people: Vec<CharacterId>,
    /// All that ever were there.
    piles: Vec<ItemId>,
}

impl Purses {
    fn new() -> Purses {
        let mut world = World::new(definitions().clone());
        let mut comes = || world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let people = vec![comes(), comes(), comes()];
        let all = Things::Go;
        let _ = world.extract_character(people[2], all).unwrap();
        Purses {
            world,
            people,
            piles: Vec::new(),
        }
    }

    fn purses(&self) -> Vec<Purse> {
        let hands = self.people.iter().map(|who| Purse::Hand(*who));
        let banks = self.people.iter().map(|who| Purse::Bank(*who));
        let outside = [Outside::Save, Outside::New, Outside::Item].map(Purse::Outside);
        let piles = self.piles.iter().map(|pile| Purse::Pile(*pile));
        hands.chain(banks).chain(outside).chain(piles).collect()
    }

    /// How it ended.
    fn does(&mut self, asked: &Asked) -> &'static str {
        let somebody = |n: usize| self.people[n % self.people.len()];
        let purses = self.purses();
        let purse = |n: usize| purses[n % purses.len()];
        let who = somebody(asked.who);
        match &asked.what {
            What::Pays(from, to) => match self.world.pay(purse(*from), purse(*to), asked.coins) {
                Ok(()) => "paid",
                Err(CannotPay::NoPurse) => "nobody pays, or gets it",
                Err(CannotPay::TooLittle) => "they have less",
                Err(CannotPay::TooMuch) => "they have no room for it",
            },
            What::Splits(others) => {
                let others: Vec<_> = others.iter().map(|other| somebody(*other)).collect();
                let has = |world: &World| {
                    let hands = self.people.iter().map(|one| Purse::Hand(*one));
                    hands.map(|hand| world.gold_in(hand)).collect::<Vec<_>>()
                };
                let had = has(&self.world);
                match self.world.split(who, &others, &[], asked.coins) {
                    Ok(split) => {
                        assert_eq!(split.share, asked.coins / (others.len() as u32 + 1));
                        // Whoever got nothing is named.
                        let times = |all: &[CharacterId], one| {
                            all.iter().filter(|other| **other == one).count() as i64
                        };
                        let has = has(&self.world);
                        for (one, (had, has)) in self.people.iter().zip(had.iter().zip(has)) {
                            let shares = times(&others, *one) - times(&split.without, *one);
                            let fits = match had {
                                None => shares == 0,
                                Some(had) => has == Some(had + shares * i64::from(split.share)),
                            };
                            assert!(*one == who || fits, "{split:?}");
                        }
                        match split.without.is_empty() {
                            true => "split",
                            false => "split, and not everybody gets some",
                        }
                    }
                    Err(CannotPay::TooLittle) => "they have less to split",
                    Err(_) => "nobody splits",
                }
            }
            What::Heaps(from, inside) => {
                let Some(coins) = Coins::new(asked.coins) else {
                    assert!(asked.coins == 0 || asked.coins > MOST);
                    return "no such pile";
                };
                let place = match inside {
                    Some(n) if !self.piles.is_empty() => {
                        Place::Inside(self.piles[n % self.piles.len()])
                    }
                    _ => Place::Carried(who),
                };
                match (self.world).new_pile(purse(*from), coins, place, &mut Lowest) {
                    Ok(pile) => {
                        assert_eq!(self.world.place(pile), Some(place));
                        let there = self.world.gold_in(Purse::Pile(pile));
                        assert_eq!(there, Some(coins.get().into()));
                        self.piles.push(pile);
                        "a new pile"
                    }
                    Err(CannotHeap::Pay(CannotPay::TooLittle)) => "they have less for a pile",
                    Err(CannotHeap::Pay(_)) => "nobody makes a pile",
                    Err(CannotHeap::Put(_)) => "no place for a pile",
                }
            }
            What::Gathers(_) if self.piles.is_empty() => "nothing to gather",
            What::Gathers(pile) => {
                let pile = self.piles[pile % self.piles.len()];
                let had = self.world.gold_in(Purse::Hand(who));
                match self.world.gather(pile, who) {
                    Ok(coins) => {
                        let has = self.world.gold_in(Purse::Hand(who));
                        assert_eq!(has, had.map(|had| had + i64::from(coins)));
                        assert!(self.world.item(pile).is_none());
                        "gathered"
                    }
                    Err(CannotPay::TooMuch) => "they have no room for a pile",
                    Err(_) => "no pile, or nobody",
                }
            }
        }
    }
}

/// Whatever is asked of a world: all the gold in it came from outside, and what is refused changes
/// nothing at all.
#[test]
fn a_refusal_changes_nothing() {
    const REFUSED: [&str; 12] = [
        "nobody pays, or gets it",
        "they have less",
        "they have no room for it",
        "they have less to split",
        "nobody splits",
        "no such pile",
        "they have less for a pile",
        "nobody makes a pile",
        "no place for a pile",
        "nothing to gather",
        "they have no room for a pile",
        "no pile, or nobody",
    ];
    const DONE: [&str; 5] = [
        "paid",
        "split",
        "split, and not everybody gets some",
        "a new pile",
        "gathered",
    ];
    let outcomes = [&REFUSED[..], &DONE[..]].concat();
    let steps = |g: &mut Source| (0..g.int(5u8..=40)).map(|_| asked(g)).collect::<Vec<_>>();
    reaches(&outcomes, 400, steps, |steps| {
        let mut purses = Purses::new();
        for asked in steps {
            let before = format!("{:?}", purses.world);
            let outcome = purses.does(&asked);
            cover(true, outcome);
            if REFUSED.contains(&outcome) {
                assert_eq!(format!("{:?}", purses.world), before, "{asked:?}");
            }
            let all = purses.purses().into_iter();
            let all = all.filter_map(|purse| purses.world.gold_in(purse));
            assert_eq!(all.sum::<i64>(), 0, "{asked:?}");
            assert_eq!(purses.world.check(), Vec::<String>::new());
        }
    });
}

/// Two gods and a mortal who leads them, near the end of what a purse holds. Only what a mortal has
/// from a program is above the 2,000,000 that they may take.
#[derive(Clone, Debug)]
struct Rich {
    has: [i32; 3],
    /// What happens, to whom, with whom, and how much above or below what just fits.
    steps: Vec<(u8, usize, usize, i64)>,
}

fn rich(g: &mut Source) -> Rich {
    let has = |g: &mut Source| {
        let some = g.int(0..=5);
        *g.pick(&[i32::MAX - some, i32::MAX / 2 + some, some])
    };
    let mut has = [has(g), has(g), has(g)];
    let step = |g: &mut Source| {
        let (just, less) = (g.int(-2..=2), g.int(-i64::from(i32::MAX)..=0));
        let near = *g.weighted(&[(4, just), (1, less)]);
        (g.int(0u8..=5), g.int(0..=2), g.int(1..=2), near)
    };
    let mut steps: Vec<_> = (0..8).map(|_| step(g)).collect();
    if *g.pick(&[true, false, false, false]) {
        // A god brings the bank all that it takes, gets as much as fits, and wants something back. By
        // chance that came once in 500 cases.
        let god = g.int(1..=2);
        (has[0], has[god]) = (i32::MAX, i32::MAX / 2);
        let (gift, back) = (g.int(-2..=0), g.int(-1..=2));
        steps.splice(..0, [(4, 0, god, 0), (0, 0, god, gift), (5, 0, god, back)]);
    }
    Rich { has, steps }
}

/// The step, if the C++ server has no other reason to refuse it.
fn at_the_edge(now: &Seen, (kind, who, god, near): (u8, usize, usize, i64)) -> Option<Step> {
    /// 1,800,000 for each level of a god in `drive/places.c`.
    const BANK: i64 = 360_000_000;
    let [has, room] = [who, god].map(|who| now.characters[&who].in_hand);
    let room = FULL - room;
    let coins = |most: i64, near: i64| (1..=most).contains(&near).then_some(near);
    let pile = now.items.keys().next_back().copied();
    let bank = now.characters[&god].in_bank;
    let to_god = |by: i64| i32::try_from(by).unwrap();
    Some(match kind {
        // A god who gives has not less.
        0 => Step::Gives(
            0,
            god,
            coins(now.characters[&0].in_hand, room + near)? as u32,
        ),
        1 => Step::Splits(who, coins(has, room.saturating_mul(3) + near)? as u32),
        2 => Step::Splits(who, coins(has, has + near.min(0))? as u32),
        3 => Step::Drops(who, coins(has, room + near)? as u32),
        4 if near < 0 && pile.is_some() => Step::Gets(god, pile?),
        4 => Step::Banks(
            god,
            to_god(coins((FULL - room).min(BANK - bank), BANK - bank)?),
        ),
        _ => Step::Banks(god, -to_god(coins(bank, room + near)?)),
    })
}

/// What does not fit stays where it was, in both servers: a gift, a pile, what is in the bank, and
/// the share of whoever has no room for it.
#[test]
fn both_refuse_what_does_not_fit() {
    let outcomes = [
        "a gift does not fit",
        "a share does not fit",
        "a pile does not fit",
        "what is in the bank does not fit",
        "somebody has as much as can be",
    ];
    let mut server = Server::new(places::program());
    reaches(&outcomes, 1_000, rich, |case| {
        let rooms = [(false, false)];
        server.begin(&rooms);
        let mut ours = Ours::begin(&rooms);
        let mut both = |step: &Step| {
            let done = ours.step(step);
            let (theirs, ours) = (server.step(step), ours.seen());
            let theirs = places::without_what_is_given(theirs);
            assert_eq!(ours, theirs, "{step:?} {done:?}");
            (done, ours)
        };
        for _ in case.has {
            let (monster, room) = (false, Some(0));
            both(&Step::Character { monster, room }).0.unwrap();
        }
        for god in [1, 2] {
            both(&Step::God(god)).0.unwrap();
            both(&Step::Follow(god, 0)).0.unwrap();
        }
        let mut now = both(&Step::Flags(0, GROUP)).1;
        for (who, has) in case.has.into_iter().enumerate() {
            both(&Step::Flags(who, GROUP)).0.unwrap();
            now = both(&Step::Gold(who, has)).1;
        }
        for step in case.steps {
            let Some(step) = at_the_edge(&now, step) else {
                continue;
            };
            let before = now;
            let done;
            (done, now) = both(&step);
            let is_full = Err(Refused::Pay(CannotPay::TooMuch));
            if done.is_err() {
                assert_eq!((done, &now), (is_full, &before), "{step:?}");
            }
            let gold = |seen: &Seen, who: usize| seen.characters[&who].in_hand;
            match step {
                Step::Gives(..) => cover(done.is_err(), outcomes[0]),
                Step::Splits(one, coins) => {
                    let mut others = (0..3).filter(|other| *other != one);
                    let got_none = |other| gold(&now, other) == gold(&before, other);
                    cover(coins >= 3 && others.any(got_none), outcomes[1]);
                }
                Step::Gets(..) => cover(done.is_err(), outcomes[2]),
                Step::Banks(..) => cover(done.is_err(), outcomes[3]),
                _ => {}
            }
            cover((0..3).any(|who| gold(&now, who) == FULL), outcomes[4]);
        }
    });
}

/// What adds to somebody's gold in the C++ server asks first whether it fits: `add_gold` in
/// utility.c. In the bank there is a limit for each level, and `bank` in spec_rooms.c has asked.
#[test]
fn nobody_adds_gold_without_a_question() {
    let adds = |line: &str| {
        let line: String = line.split_whitespace().collect();
        let gold = ["GET_GOLD(", "GET_BANK(", "points.gold", "points.bankgold"];
        let end = |purse: &str| Some(line.find(purse)? + purse.len());
        gold.into_iter().filter_map(end).any(|at| {
            let (purse, rest) = (&line[..at], &line[at..]);
            let rest = match purse.ends_with('(') {
                true => rest.split_once(')').map_or("", |(_, rest)| rest),
                false => rest,
            };
            let rest = rest.trim_start_matches(')');
            let set = rest.strip_prefix('=').filter(|rest| !rest.starts_with('='));
            rest.starts_with("+=") || set.is_some_and(|value| value.contains('+'))
        })
    };
    assert!(adds("(GET_BANK(ch))+=(GET_GOLD(ch));"));
    assert!(adds("  GET_GOLD(ch) += 5;") && adds("mob->points.gold = GET_GOLD(ch) + 5;"));
    assert!(!adds("if (GET_GOLD(ch) == a + b)") && !adds("GET_GOLD(ch) -= 5;"));
    let lines = lines(Build::Normal).into_iter();
    let mut found: Vec<_> = lines
        .filter(|(_, line)| adds(line))
        .map(|(file, line)| (file, line.trim().to_owned()))
        .collect();
    found.sort();
    let known = [
        ("utility.c", "GET_BANK(ch) += fits;"),
        ("utility.c", "GET_GOLD(ch) += fits;"),
    ];
    assert_eq!(
        found,
        known.map(|(file, line)| (file.to_owned(), line.to_owned()))
    );
}
