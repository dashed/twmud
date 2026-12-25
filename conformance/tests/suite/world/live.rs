//! What is in the game: who comes and goes, and what an old handle then finds.

use conformance::world::NOW;
use std::collections::BTreeMap;

use conformance::life::with_record;
use conformance::session::login;
use conformance::shapes::somebody_in;
use ephyra::Source;
use game::class::{Class, Levels};
use game::moment::Holds;
use game::random::Random;
use game::world::live::money::{Outside, Purse};
use game::world::live::player::Player;
use game::world::live::{
    Arena, CannotEnter, CannotFollow, CannotLeave, CannotMount, CannotPut, CannotRemove,
    CharacterId, Full, Id, Item, ItemId, Kind, Missing, NumberTaken, Place, Slot, Things, World,
};
use game::world::making;
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::template;

use super::{Lib, files};
use crate::{cover, reaches, spock_test};

/// Always the lowest number.
pub struct Lowest;

impl Random for Lowest {
    fn number(&mut self, from: i32, _: i32) -> i32 {
        from
    }

    fn dice(&mut self, count: i32, _: i32) -> i32 {
        count
    }

    fn number_range(&mut self, from: i32, _: i32) -> i32 {
        from
    }
}

pub const WOLF: MonsterNumber = MonsterNumber(3);
pub const GUARD: MonsterNumber = MonsterNumber(4);
pub const COIN: ItemNumber = ItemNumber(1);
pub const SWORD: ItemNumber = ItemNumber(5);

/// Two rooms, two kinds of monsters and two kinds of items.
pub fn lib() -> Lib {
    let monster = |number| {
        format!(
            "#{number}\nwolf~\na wolf~\nA wolf.\n~\nGrey.\n~\n0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
        )
    };
    let item = |number| {
        format!("#{number}\nsword~\na sword~\nA sword.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n")
    };
    let file = |name: &str, text: String| (name.to_owned(), text.into_bytes());
    Lib(vec![
        file(
            "tinyworld.zon",
            "#1\nTown~\n9 30 2\nM 0 3 2 1\nS\n$~\n".into(),
        ),
        file(
            "tinyworld.wld",
            "#1\nA~\n~\n0 0 0\nD0\n~\n~\n0 -1 2\nS\n#2\nB~\n~\n0 0 0\nS\n$~\n".into(),
        ),
        file("tinyworld.mob", format!("{}{}$~\n", monster(3), monster(4))),
        file("tinyworld.obj", format!("{}{}$~\n", item(1), item(5))),
        file("tinyworld.shp", "$~\n".into()),
        file("mobprogs/mobprog.ini", "3 none".into()),
        file("progs/mobprog.ini", "3 new\n".into()),
        file("progs/objprog.ini", String::new()),
        file("progs/roomprog.ini", String::new()),
        file("progs/zoneprog.ini", String::new()),
        file(
            "progs/mobprogs/new.prg",
            ">rand_prog(5) { Do(\"sit\"); }\n".into(),
        ),
    ])
}

pub fn world() -> World {
    let loaded = template::load(&files(&lib())).unwrap_or_else(|e| panic!("{e}"));
    World::new(loaded.definitions)
}

pub fn make(world: &World, number: ItemNumber) -> Item {
    making::exact_item(world.item_kinds().find(number).unwrap(), &mut Lowest)
}

/// It comes to lie in the first room.
pub fn add(world: &mut World, item: Item) -> ItemId {
    let floor = Place::Room(world.find_room(RoomNumber(1)).unwrap());
    world.add_item(item, floor).unwrap()
}

pub const WITH_ALL: Things = Things::Go;

pub fn fits(world: &World) {
    assert_eq!(world.check(), Vec::<String>::new());
}

/// The replacement gets the same number, the same kind and the same place, and no old handle finds
/// it: not that of a timer, a follower, a fight, a program, or of the worn sword.
#[test]
fn an_old_handle_does_not_find_the_replacement() {
    let mut world = world();
    let wolf = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    let follower = world.new_monster(GUARD, NOW, &mut Lowest).unwrap();
    let sword = make(&world, SWORD);
    let sword = add(&mut world, sword);
    // Who holds a handle: a spell that ends later, a follower, a program with a target, and what
    // the wolf wields.
    struct Holders {
        timer: CharacterId,
        leader_of: BTreeMap<CharacterId, CharacterId>,
        target: CharacterId,
        wielded: ItemId,
    }
    let holders = Holders {
        timer: wolf,
        leader_of: BTreeMap::from([(follower, wolf)]),
        target: wolf,
        wielded: sword,
    };

    let (gone, _) = world.extract_character(wolf, WITH_ALL).unwrap();
    let lost = world.remove_item(sword).unwrap();
    assert_eq!((gone.kind(), lost.number()), (Kind::Monster(WOLF), SWORD));
    fits(&world);
    let second = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    let another = add(&mut world, lost);
    // Later ones are above earlier ones, and nobody gets the handle of who is gone.
    assert!(second > follower && follower > wolf && another > sword);

    // The spell goes on, and takes mana from who cast it.
    // As text, all that somebody is can be compared.
    let all_of = |world: &World| format!("{:?}", world.character(second).unwrap());
    let before = all_of(&world);
    world.pay_mana(holders.timer, 1);
    assert_eq!(all_of(&world), before);
    assert!(world.character(holders.leader_of[&follower]).is_none());
    assert!(world.character(holders.target).is_none());
    assert_eq!(world.item(holders.wielded), None);
    assert!(!world.holds(holders.target) && !world.holds(holders.wielded));
    assert!(world.holds(second) && world.holds(another));
    // Nobody follows, rides or carries who is gone, or is where they are.
    let town = world.find_room(RoomNumber(1)).unwrap();
    let (old, old_sword) = (holders.timer, holders.wielded);
    assert_eq!(world.enter(old, town), Err(CannotEnter::Gone));
    for (one, other) in [(old, follower), (follower, old)] {
        assert_eq!(world.follow(one, other), Err(CannotFollow::Gone));
        assert_eq!(world.ride(one, other), Err(CannotMount::Gone));
    }
    for (item, place) in [
        (old_sword, Place::Room(town)),
        (another, Place::Carried(old)),
        (another, Place::Worn(old, Slot::Wielded)),
        (another, Place::Inside(old_sword)),
    ] {
        assert_eq!(world.put(item, place), Err(CannotPut::Gone));
    }
    assert_eq!(world.place(another), Some(Place::Room(town)));
    assert_eq!(world.people(town).next(), None);
    // Nor does anything new come to them, and what cannot come is not counted.
    let coin = make(&world, COIN);
    for place in [Place::Carried(old), Place::Inside(old_sword)] {
        let added = world.add_item(coin.clone(), place);
        assert_eq!(added, Err(CannotPut::Gone));
    }
    assert_eq!(world.newest_item(COIN), Err(Missing::NoneInGame));
    assert_eq!(world.item_count(COIN).unwrap().all(), 0);
    // Nor does an old handle take away the replacement.
    let gone = world.extract_character(holders.timer, WITH_ALL);
    assert_eq!(gone.err(), Some(CannotLeave::Gone));
    assert_eq!(world.remove_item(holders.wielded), None);
    assert!(world.character(second).is_some() && world.item(another).is_some());
    fits(&world);
}

/// Whoever goes leaves what they had where one says, or takes it out of the world. If it cannot go
/// there, nobody goes and nothing moves.
#[test]
fn what_somebody_had_goes_where_one_says() {
    let mut world = world();
    let [wolf, guard] =
        [WOLF, GUARD].map(|kind| world.new_monster(kind, NOW, &mut Lowest).unwrap());
    let town = Place::Room(world.find_room(RoomNumber(1)).unwrap());
    let mut comes = |number, place| {
        let item = make(&world, number);
        world.add_item(item, place).unwrap()
    };
    let bag = comes(COIN, Place::Carried(wolf));
    let inside = comes(COIN, Place::Inside(bag));
    let sword = comes(SWORD, Place::Worn(wolf, Slot::Wielded));
    let last = comes(COIN, Place::Carried(wolf));
    let old = comes(COIN, town);
    for (place, why) in [
        (Place::Carried(wolf), CannotPut::InItself),
        (Place::Inside(bag), CannotPut::InItself),
        (Place::Inside(inside), CannotPut::InItself),
        (Place::Inside(sword), CannotPut::InItself),
        // A slot has place for one, and nobody counts first how many they have.
        (Place::Worn(guard, Slot::Wielded), CannotPut::SlotTaken),
    ] {
        let gone = world.extract_character(wolf, Things::To(place));
        assert_eq!(gone.err(), Some(CannotLeave::Things(why)), "{place:?}");
        assert_eq!(world.belongings(wolf), [sword, last, bag]);
    }

    let _ = world.extract_character(wolf, Things::To(town)).unwrap();
    // One after the other, and each is on top then.
    let there: Vec<_> = world.items_in(town).collect();
    assert_eq!(there, [bag, last, sword, old]);
    assert_eq!(world.place(inside), Some(Place::Inside(bag)));
    fits(&world);

    // Out of the world: with what is in the bag, and none of it is counted any more.
    world.put(bag, Place::Carried(guard)).unwrap();
    let _ = world.extract_character(guard, Things::Go).unwrap();
    assert_eq!((world.item(bag), world.item(inside)), (None, None));
    assert_eq!(world.item_count(COIN).unwrap().all(), 2);
    fits(&world);
}

/// Whoever fights is in a room, and so is their corpse. In no room are only those who have not come
/// into one yet, and those whom [`World::leave`] took out of theirs. They leave no corpse, and what
/// they had is not left without a place.
#[test]
fn whoever_dies_in_no_room_leaves_no_corpse() {
    let mut world = world();
    let town = world.find_room(RoomNumber(1)).unwrap();
    for (enters, leaves) in [(false, false), (true, true), (true, false)] {
        let wolf = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
        let bag = add(&mut world, Item::new(ItemNumber::NONE));
        let sword = make(&world, SWORD);
        world.put(bag, Place::Carried(wolf)).unwrap();
        let sword = world.add_item(sword, Place::Inside(bag));
        let sword = sword.unwrap();
        if enters {
            let _ = world.enter(wolf, town).unwrap();
        }
        if leaves {
            world.leave(wolf);
        }
        let found = Purse::Outside(Outside::New);
        world.pay(found, Purse::Hand(wolf), 7).unwrap();
        let gold = world.money(wolf).unwrap();
        let death = world.kill(wolf).expect("they live");
        // Nobody else takes them away in the meantime, nor what they have.
        let gone = world.extract_character(wolf, Things::To(Place::Room(town)));
        assert_eq!(gone.err(), Some(CannotLeave::Dead));
        assert_eq!(world.belongings(wolf), [bag]);

        let corpse = Item::new(ItemNumber::NONE);
        let buried = world.bury(death.unrewarded(), corpse, &mut Lowest).unwrap();
        assert!(world.character(wolf).is_none());
        if enters && !leaves {
            let corpse = buried.corpse.expect("a corpse in the room");
            assert_eq!(world.place(corpse), Some(Place::Room(town)));
            assert_eq!(world.place(bag), Some(Place::Inside(corpse)));
            assert_eq!(world.place(sword), Some(Place::Inside(bag)));
            let inside = world.items_in(Place::Inside(corpse));
            let piles = inside.filter_map(|item| world.gold_in(Purse::Pile(item)));
            assert_eq!(piles.collect::<Vec<_>>(), [i64::from(gold.in_hand())]);
            assert_eq!(buried.money.in_hand(), 0);
        } else {
            assert_eq!((buried.corpse, buried.money), (None, gold));
            assert_eq!((world.item(bag), world.item(sword)), (None, None));
            assert_eq!(world.item_count(SWORD).unwrap().all(), 0);
        }
        fits(&world);
    }
}

/// A program for the death of a monster can take it out of the game before anybody buries it, with all
/// that it has, and then there is no corpse. A player does not get away from a death like this, and
/// whoever is in a shape neither.
#[test]
fn only_a_monster_vanishes_while_it_dies() {
    let mut loaded = template::load(&files(&lib())).unwrap();
    for zone in &mut loaded.definitions.zones {
        // It does not sleep, so that a player can be there.
        zone.can_swap = false;
    }
    let mut world = World::new(loaded.definitions);
    let town = world.find_room(RoomNumber(1)).unwrap();
    let levels = Levels::one(Class::Warrior, 30);
    let wolf = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    let shape = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    let _ = somebody_in(&mut world, shape, levels);
    let player = with_record(&mut world, WOLF, 0, levels, Player::default());
    for body in [wolf, shape, player] {
        let _ = world.enter(body, town).unwrap();
        let bag = add(&mut world, Item::new(ItemNumber::NONE));
        world.put(bag, Place::Carried(body)).unwrap();
        let death = world.kill(body).expect("they live").unrewarded();
        let vanished = world.vanish(&death, Things::Go).err();
        assert_eq!(vanished, (body != wolf).then_some(CannotLeave::Dead));
        assert_eq!(world.character(body).is_none(), body == wolf);

        let again = world.vanish(&death, Things::Go).err();
        assert_eq!(again == Some(CannotLeave::Gone), body == wolf);
        let corpse = Item::new(ItemNumber::NONE);
        let buried = world.bury(death, corpse, &mut Lowest);
        assert_eq!(buried.is_none(), body == wolf);
        assert_eq!(world.item(bag).is_none(), body == wolf);
        fits(&world);
    }
}

/// Whoever had to do with it is named, a god who was in it is back, and what it had can stay.
#[test]
fn a_monster_that_vanishes_lets_go_of_everybody() {
    let mut world = world();
    let town = world.find_room(RoomNumber(1)).unwrap();
    let kinds = [WOLF, GUARD, GUARD, GUARD];
    let people = kinds.map(|kind| world.new_monster(kind, NOW, &mut Lowest).unwrap());
    let [wolf, follower, rider, attacker] = people;
    for one in people {
        let _ = world.enter(one, town).unwrap();
    }
    world.follow(follower, wolf).unwrap();
    world.ride(rider, wolf).unwrap();
    world.start_fight(attacker, wolf).unwrap();
    let bag = add(&mut world, Item::new(ItemNumber::NONE));
    world.put(bag, Place::Carried(wolf)).unwrap();
    let mut god = Player::default();
    god.rank.trust = 1;
    let god = with_record(&mut world, WOLF, 0, Levels::one(Class::Warrior, 30), god);
    world.borrow(god, wolf).unwrap();

    let death = world.kill(wolf).expect("it lives").unrewarded();
    assert_eq!(world.who_is(wolf), god);
    let floor = Place::Room(town);
    let (_, left) = world.vanish(&death, Things::To(floor)).unwrap();
    assert_eq!(left.followers, [follower]);
    assert_eq!(left.rider, Some(rider));
    assert_eq!(left.attackers.who(), [attacker]);
    assert_eq!(world.body_of(god), god);
    assert!(world.character(god).is_some());
    assert_eq!(world.place(bag), Some(floor));
    fits(&world);
}

/// An item of an old save, whose number no file has any more, is in the world with its number.
#[test]
fn a_number_that_names_nothing_is_kept() {
    let mut world = world();
    let mut legacy = Item::new(ItemNumber(4711));
    legacy.name = "relic".into();
    let id = add(&mut world, legacy.clone());
    // It gets no kind, and nobody else's count.
    assert_eq!(world.item_count(ItemNumber(4711)), None);
    assert_eq!(world.newest_item(ItemNumber(4711)), Err(Missing::Unknown));
    assert_eq!(world.item_count(COIN).unwrap().all(), 0);
    fits(&world);
    assert_eq!(world.item(id).unwrap().number(), ItemNumber(4711));
    assert_eq!(world.remove_item(id), Some(legacy));
    fits(&world);
}

/// What is no kind, and what is one with nobody there now, are two answers.
#[test]
fn missing_and_unknown_are_two_things() {
    let mut world = world();
    let nobody = MonsterNumber(77);
    assert_eq!(
        world.new_monster(nobody, NOW, &mut Lowest),
        Err(Missing::Unknown)
    );
    assert_eq!(world.newest_monster(nobody), Err(Missing::Unknown));
    assert_eq!(world.newest_monster(WOLF), Err(Missing::NoneInGame));
    let wolf = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    assert_eq!(world.newest_monster(WOLF), Ok(wolf));

    assert_eq!(world.newest_item(ItemNumber(77)), Err(Missing::Unknown));
    assert_eq!(world.newest_item(SWORD), Err(Missing::NoneInGame));
    let sword = make(&world, SWORD);
    let sword = add(&mut world, sword);
    assert_eq!(world.newest_item(SWORD), Ok(sword));
    fits(&world);
}

/// How many there are of a kind, as a limit of a zone counts them. Those in saves are in
/// `suite/players.rs`.
#[test]
fn items_are_counted_as_they_come_and_go() {
    let mut world = world();
    let count = |world: &World, number| {
        let count = world.item_count(number).unwrap();
        (count.in_game, count.in_saves, count.all())
    };
    let sword = make(&world, SWORD);
    let id = add(&mut world, sword);
    assert_eq!(count(&world, SWORD), (1, 0, 1));
    world.remove_item(id).unwrap();
    assert_eq!(count(&world, SWORD), (0, 0, 0));
    // What is in a bag is gone with it.
    let two = [(); 2].map(|()| make(&world, SWORD));
    let two = two.map(|sword| add(&mut world, sword));
    world.put(two[0], Place::Inside(two[1])).unwrap();
    assert_eq!(count(&world, SWORD), (2, 0, 2));
    world.remove_item(two[1]).unwrap();
    assert_eq!(
        (count(&world, SWORD), world.item(two[0])),
        ((0, 0, 0), None)
    );
    fits(&world);
    // The limit is that of the command in the zone.
    assert_eq!(world.monster_count(WOLF).unwrap().limit, 2);
    assert_eq!(world.monster_count(GUARD).unwrap().limit, -1);
}

/// A room is found by its number until it goes, and two never have the same one.
#[test]
fn a_number_has_one_room() {
    let mut world = world();
    let id = world.find_room(RoomNumber(1)).unwrap();
    let room = world.room(id).unwrap().clone();
    assert_eq!(world.enter_room(room.clone()), Err(NumberTaken(id)));
    // Not while somebody or something is there.
    let wolf = world.new_monster(WOLF, NOW, &mut Lowest).unwrap();
    let sword = make(&world, SWORD);
    let sword = add(&mut world, sword);
    let _ = world.enter(wolf, id).unwrap();
    assert_eq!(world.remove_room(id), Err(CannotRemove::InUse));
    world.leave(wolf);
    world.put(sword, Place::Room(id)).unwrap();
    assert_eq!(world.remove_room(id), Err(CannotRemove::InUse));
    world.put(sword, Place::Carried(wolf)).unwrap();
    assert_eq!(world.remove_room(id).as_ref(), Ok(&room));
    assert_eq!(world.remove_room(id), Err(CannotRemove::Gone));
    assert_eq!(world.enter(wolf, id), Err(CannotEnter::Gone));
    assert_eq!(world.put(sword, Place::Room(id)), Err(CannotPut::Gone));
    assert_eq!(
        (world.find_room(RoomNumber(1)), world.room(id)),
        (None, None)
    );
    let new = world.enter_room(room).unwrap();
    assert_eq!(world.find_room(RoomNumber(1)), Some(new));
    assert!(new != id && world.room(id).is_none());
    let numbers = world.rooms().map(|(_, room)| room.number().0);
    assert_eq!(numbers.collect::<Vec<_>>(), [1, 2]);
    fits(&world);
}

/// The arena against a plain list of all that ever came, with room for a few in all.
#[test]
fn an_arena_is_as_good_as_a_list_of_all_that_came() {
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Insert,
        Remove(usize),
        Ask(usize),
    }
    let histories = |g: &mut Source| {
        let in_all = g.int(0..40u64);
        let steps = (0..g.int(0..60)).map(|_| match g.int(0..5) {
            0 | 1 => Step::Insert,
            2 | 3 => Step::Remove(g.int(0..12)),
            _ => Step::Ask(g.int(0..12)),
        });
        let steps: Vec<Step> = steps.collect();
        (in_all, steps)
    };
    let outcomes = ["no number", "stale", "found"];
    reaches(&outcomes, 2_000, histories, |(in_all, steps)| {
        let mut arena = Arena::limited(in_all);
        // Every handle, with whether its thing is there. The thing is its place in this list.
        let mut list: Vec<(Id<usize>, bool)> = Vec::new();
        // Counted from the newest.
        let pick = |list: &Vec<(Id<usize>, bool)>, back: usize| list.len().checked_sub(back + 1);
        for step in steps {
            match step {
                Step::Insert => match arena.insert(list.len()) {
                    Ok(id) => list.push((id, true)),
                    Err(Full(value)) => {
                        assert_eq!((value, list.len() as u64), (list.len(), in_all));
                        cover(true, "no number");
                    }
                },
                Step::Remove(back) | Step::Ask(back) => {
                    let Some(which) = pick(&list, back) else {
                        continue;
                    };
                    let (id, there) = list[which];
                    let expected = there.then_some(which);
                    cover(there, "found");
                    cover(!there, "stale");
                    assert_eq!(arena.get(id).copied(), expected);
                    assert_eq!(arena.get_mut(id).copied(), expected);
                    if matches!(step, Step::Remove(_)) {
                        assert_eq!(arena.remove(id), expected);
                        list[which].1 = false;
                    }
                }
            }
            assert_eq!(arena.left(), in_all - list.len() as u64);
            let left: Vec<usize> = (0..list.len()).filter(|which| list[*which].1).collect();
            let walk: Vec<usize> = arena.iter().map(|(_, value)| *value).collect();
            assert_eq!(walk, left);
            assert_eq!(
                (arena.len(), arena.is_empty()),
                (left.len(), left.is_empty())
            );
            // On from any handle, also from one whose thing is gone.
            for (which, (id, _)) in list.iter().enumerate() {
                let before = left.iter().rev().find(|other| **other < which);
                assert_eq!(arena.before(*id), before.map(|other| list[*other].0));
            }
        }
    });
}

/// Monsters and items come and go in any order, and all counts stay right.
#[test]
fn the_world_fits_together_whatever_comes_and_goes() {
    let histories = |g: &mut Source| {
        let steps = 0..g.int(0..80);
        steps
            .map(|_| (g.int(0..7u8), g.int(0..12usize), g.bool()))
            .collect::<Vec<_>>()
    };
    reaches(
        &["monster gone", "item gone", "stale"],
        500,
        histories,
        |steps| {
            let mut world = world();
            let (mut characters, mut items) = (Vec::new(), Vec::new());
            for (what, back, first) in steps {
                match what {
                    0 | 1 => {
                        let kind = if first { WOLF } else { GUARD };
                        characters.push(world.new_monster(kind, NOW, &mut Lowest).unwrap());
                    }
                    2 => {
                        let newest = world.characters().next().map(|(id, one)| (id, one.clone()));
                        characters.extend(newest.map(|(id, body)| {
                            let player = body.with(world.money(id).unwrap());
                            world.enter_player(login("Zorbane"), player, Player::default())
                        }));
                    }
                    3 => {
                        let item = match back {
                            0..5 => make(&world, SWORD),
                            5..10 => make(&world, COIN),
                            _ => Item::new(ItemNumber(back as i32 * 100)),
                        };
                        items.push(add(&mut world, item));
                    }
                    4 | 5 => {
                        let Some(at) = characters.len().checked_sub(back + 1) else {
                            continue;
                        };
                        let there = world.character(characters[at]).is_some();
                        let gone = world.extract_character(characters[at], WITH_ALL);
                        assert_eq!(gone.is_ok(), there);
                        cover(there, "monster gone");
                        cover(!there, "stale");
                    }
                    _ => {
                        let Some(at) = items.len().checked_sub(back + 1) else {
                            continue;
                        };
                        let there = world.item(items[at]).is_some();
                        assert_eq!(world.remove_item(items[at]).is_some(), there);
                        cover(there, "item gone");
                    }
                }
                fits(&world);
            }
        },
    );
}

/// `spock test` makes up histories from spec/handles.spock, with steps that must be refused, and
/// compares what the arena then has.
#[test]
fn the_arena_does_what_the_spec_says() {
    let driver = concat!("handles-driver=", env!("CARGO_BIN_EXE_handles-driver"));
    let results = spock_test("spec/handles.spock", |spock| {
        spock.args(["--entry-bin", driver]);
    });
    let expected = [("arena", "ok"), ("arena_without_numbers", "diverges")];
    assert_eq!(
        results,
        expected.map(|(name, result)| (name.into(), result.into()))
    );
}

/// Every kind of the shipped world can be made, and what is made is of its kind.
#[test]
fn everything_of_the_shipped_world_can_be_made() {
    let definitions = super::load(&super::shipped()).definitions;
    let mut world = World::new(definitions.clone());
    for kind in definitions.monsters.iter() {
        // One is never found, as the file is not in order.
        if definitions.monsters.find(kind.number).is_some() {
            let id = world.new_monster(kind.number, NOW, &mut Lowest).unwrap();
            assert_eq!(
                world.character(id).unwrap().kind(),
                Kind::Monster(kind.number)
            );
        }
    }
    for kind in definitions.items.iter() {
        let item = making::varied_item(kind, &mut Lowest);
        let id = add(&mut world, item);
        assert_eq!(world.item(id).unwrap().number(), kind.number);
    }
    assert_eq!(world.rooms().count(), 11_320);
    assert_eq!(world.characters().count(), 3_147);
    assert_eq!(world.items().count(), 2_965);
    fits(&world);
}
