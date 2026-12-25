//! What becomes of gold, in the whole game.

use std::fs;
use std::path::Path;

use conformance::compile::Build;
use conformance::effects::rust::somebody;
use conformance::places::{Lowest, MONSTER, definitions};
use conformance::repo;
use conformance::save::Save;
use conformance::session::{Game, hex, login};
use conformance::world::NOW;
use ephyra::Source;
use game::class::{Class, Levels};
use game::world::live::money::{CannotHeap, CannotPay, Coins, MOST, Money, Outside, Purse};
use game::world::live::player::Player;
use game::world::live::{CharacterId, Item, ItemId, Life, Place, Things, World};
use game::world::making;
use game::world::number::{ItemNumber, RoomNumber};
use rules::position::Position;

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
/// to the void. The Rust server left all of it where they died.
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
    let buried = world.bury(death, Item::new(ItemNumber::NONE), &mut Lowest);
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
    let driver = concat!("gold-driver=", env!("CARGO_BIN_EXE_gold-driver"));
    let results = spock_test("spec/purses.spock", |spock| {
        spock
            .args(["--entry-bin", driver])
            .env("PLACES", places::program());
    });
    let expected = [
        ("gold_cpp", "ok"),
        ("gold_rust", "ok"),
        ("gold_loses_the_rest", "diverges"),
    ];
    let expected = expected.map(|(name, result)| (name.to_owned(), result.to_owned()));
    assert_eq!(results, expected);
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

    // A player comes out of a save with theirs, and with a pile of coins, and goes back with both.
    let body = body.with(Money::new(5, 9));
    let player = world.enter_player(login("Somebody"), body, Player::default());
    let mut pile = making::coins(Coins::new(3).unwrap(), &mut Lowest);
    pile.values[0] = 3;
    let pile = world.add_item(pile, Place::Carried(player)).unwrap();
    assert_eq!(outside(&world), [-14, 0, -3]);
    assert_eq!(world.item(pile).unwrap().values[0], 0);
    assert_eq!(world.item_as_saved(pile).unwrap().values[0], 3);
    // Whoever takes a pile out of the world has its coins, and they are in the world no more.
    let mut taken = world.clone();
    assert_eq!(taken.remove_item(pile).unwrap().values[0], 3);
    assert_eq!(outside(&taken), [-14, 0, 0]);
    let all = Things::Go;
    let (_, left) = world.extract_character(player, all).unwrap();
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
                match self.world.split(who, &others, asked.coins) {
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

/// Every line in `game/src` that can make gold, or destroy it, and why it may. It names the world
/// outside as the one who pays or is paid, or it says what somebody brings into the game. A new one
/// is written down here by hand, and somebody has to look at it: nothing else keeps it from making
/// gold. See A5 in ASSURANCE.md.
const MAKES_GOLD: [(&str, &str, &str); 10] = [
    (
        "player/enter.rs",
        "let mut money = Money::new(c.points.gold, c.points.bank);",
        "a player has what is in their save",
    ),
    (
        "player/enter.rs",
        "if is_god && money != Money::new(GOLD_OF_A_GOD, 0) {",
        "only compares: whether a god is told that it changes",
    ),
    (
        "player/enter.rs",
        "money = Money::new(GOLD_OF_A_GOD, 0);",
        "a god has the same at each login, as in LoadChar",
    ),
    (
        "world/live/mod.rs",
        "Ok(self.enter_character(who, newcomer, Outside::New))",
        "a new monster brings its gold",
    ),
    (
        "world/live/mod.rs",
        "self.enter_character(who, newcomer, Outside::Save)",
        "a player comes with that of their save",
    ),
    (
        "world/live/mod.rs",
        "Kind::Player => Outside::Save,",
        "a player who leaves has it in their save again",
    ),
    (
        "world/live/mod.rs",
        "Outside::New",
        "what a monster still has when it ends is gone",
    ),
    (
        "world/live/mod.rs",
        "self.heaps(id, coins, Outside::Item);",
        "a pile comes into the world as an item, from a file or a save",
    ),
    (
        "world/live/mod.rs",
        "if let Some(coins) = self.melts(id, Outside::Item) {",
        "a pile that ends takes its coins with it, into a save too",
    ),
    (
        "world/making.rs",
        "money: Money::new(gold, 0),",
        "a new monster has what its record says, more or less",
    ),
];

/// Whoever gives the reason another name (`Outside as`) or none (`Outside::*`) is found as well.
fn makes_gold(line: &str) -> bool {
    let line = line.trim_start();
    let is_said = [
        "Outside::",
        "Outside as ",
        "Outside(",
        "Money::new(",
        "Money as ",
    ];
    !line.starts_with("//") && is_said.iter().any(|word| line.contains(word))
}

fn rust_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let files = fs::read_dir(dir).unwrap().map(|file| file.unwrap().path());
    let inside = |path: std::path::PathBuf| match path.is_dir() {
        true => rust_files(&path),
        false => vec![path],
    };
    files.flat_map(inside).collect()
}

#[test]
fn whoever_makes_gold_is_on_the_list() {
    let src = repo().join("game/src");
    let mut found = Vec::new();
    for path in rust_files(&src) {
        let name = path.strip_prefix(&src).unwrap().to_str().unwrap();
        // The one way that all of them take.
        if name == "world/live/money.rs" {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let lines = text.lines().filter(|line| makes_gold(line));
        found.extend(lines.map(|line| (name.to_owned(), line.trim().to_owned())));
    }
    let mut known: Vec<_> = MAKES_GOLD
        .map(|(file, line, _)| (file.to_owned(), line.to_owned()))
        .into();
    found.sort();
    known.sort();
    assert_eq!(found, known, "MAKES_GOLD says who makes gold, and why");
}
