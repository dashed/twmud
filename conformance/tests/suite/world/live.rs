//! What is in the game: who comes and goes, and what an old handle then finds.

use std::collections::BTreeMap;

use ephyra::{Source, cover};
use game::random::Random;
use game::world::live::{
    Arena, CannotFollow, CannotMount, CannotPut, CannotRemove, CharacterId, Counting, Full, Gone,
    Id, Item, ItemId, Kind, Missing, NumberTaken, Place, Slot, World,
};
use game::world::making::{self, Varied};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use game::world::template;

use super::{Lib, files};
use crate::{reaches, spock_test};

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

pub fn fits(world: &World) {
    assert_eq!(world.check(), Vec::<String>::new());
}

/// The replacement gets the same number, the same kind and the same place, and no old handle finds
/// it: not that of a timer, a follower, a fight, a program, or of the worn sword.
#[test]
fn an_old_handle_does_not_find_the_replacement() {
    let mut world = world();
    let wolf = world.new_monster(WOLF, &mut Lowest).unwrap();
    let follower = world.new_monster(GUARD, &mut Lowest).unwrap();
    let sword = make(&world, SWORD);
    let sword = world.enter_item(sword, Counting::Changes);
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

    let (gone, _) = world.remove_character(wolf).unwrap();
    let lost = world.remove_item(sword, Counting::Changes).unwrap();
    assert_eq!((gone.kind(), lost.number()), (Kind::Monster(WOLF), SWORD));
    fits(&world);
    let second = world.new_monster(WOLF, &mut Lowest).unwrap();
    let another = world.enter_item(lost, Counting::Changes);
    assert_eq!(
        (second.place(), another.place()),
        (wolf.place(), sword.place())
    );

    // The spell ends, and hurts whom it was cast on.
    let before = world.character(second).unwrap().hit_points.now;
    if let Some(one) = world.character_mut(holders.timer) {
        one.hit_points.now -= 1;
    }
    assert_eq!(world.character(second).unwrap().hit_points.now, before);
    assert_eq!(world.character(holders.leader_of[&follower]), None);
    assert_eq!(world.character(holders.target), None);
    assert_eq!(world.item(holders.wielded), None);
    // Nobody follows, rides or carries who is gone, or is where they are.
    let town = world.find_room(RoomNumber(1)).unwrap();
    let (old, old_sword) = (holders.timer, holders.wielded);
    assert_eq!(world.enter(old, town), Err(Gone));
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
    assert_eq!(
        (world.place(another), world.people(town).next()),
        (None, None)
    );
    // Nor does an old handle take away the replacement.
    assert_eq!(world.remove_character(holders.timer), None);
    assert_eq!(world.remove_item(holders.wielded, Counting::Changes), None);
    assert!(world.character(second).is_some() && world.item(another).is_some());
    fits(&world);
}

/// An item of an old save, whose number no file has any more, is in the world with its number.
#[test]
fn a_number_that_names_nothing_is_kept() {
    let mut world = world();
    let mut legacy = Item::new(ItemNumber(4711));
    legacy.name = "relic".into();
    let id = world.enter_item(legacy.clone(), Counting::Stays);
    // It gets no kind, and nobody else's count.
    assert_eq!(world.item_count(ItemNumber(4711)), None);
    assert_eq!(world.newest_item(ItemNumber(4711)), Err(Missing::Unknown));
    assert_eq!(world.item_count(COIN).unwrap().all(), 0);
    fits(&world);
    assert_eq!(world.item(id).unwrap().number(), ItemNumber(4711));
    assert_eq!(world.remove_item(id, Counting::Stays), Some(legacy));
    fits(&world);
}

/// What is no kind, and what is one with nobody there now, are two answers.
#[test]
fn missing_and_unknown_are_two_things() {
    let mut world = world();
    let nobody = MonsterNumber(77);
    assert_eq!(
        world.new_monster(nobody, &mut Lowest),
        Err(Missing::Unknown)
    );
    assert_eq!(world.newest_monster(nobody), Err(Missing::Unknown));
    assert_eq!(world.newest_monster(WOLF), Err(Missing::NoneInGame));
    let wolf = world.new_monster(WOLF, &mut Lowest).unwrap();
    assert_eq!(world.newest_monster(WOLF), Ok(wolf));

    assert_eq!(world.newest_item(ItemNumber(77)), Err(Missing::Unknown));
    assert_eq!(world.newest_item(SWORD), Err(Missing::NoneInGame));
    let sword = make(&world, SWORD);
    let sword = world.enter_item(sword, Counting::Changes);
    assert_eq!(world.newest_item(SWORD), Ok(sword));
    fits(&world);
}

/// How many there are of a kind, in the game and in saves, as a limit of a zone counts them.
#[test]
fn items_are_counted_as_they_come_and_go() {
    let mut world = world();
    let count = |world: &World, number| {
        let count = world.item_count(number).unwrap();
        (count.in_game, count.elsewhere, count.all())
    };
    let sword = make(&world, SWORD);
    let id = world.enter_item(sword, Counting::Changes);
    assert_eq!(count(&world, SWORD), (1, 0, 1));
    // Into a save it still counts, and out of it no second time.
    let sword = world.remove_item(id, Counting::Stays).unwrap();
    assert_eq!(count(&world, SWORD), (0, 1, 1));
    let id = world.enter_item(sword, Counting::Stays);
    assert_eq!(count(&world, SWORD), (1, 0, 1));
    world.remove_item(id, Counting::Changes).unwrap();
    assert_eq!(count(&world, SWORD), (0, 0, 0));
    // So does what is in a bag that goes into a save, or that is gone.
    for (counting, after) in [(Counting::Stays, (0, 2, 2)), (Counting::Changes, (0, 2, 2))] {
        let two = [(); 2].map(|()| make(&world, SWORD));
        let two = two.map(|sword| world.enter_item(sword, Counting::Changes));
        world.put(two[0], Place::Inside(two[1])).unwrap();
        world.remove_item(two[1], counting).unwrap();
        assert_eq!((count(&world, SWORD), world.item(two[0])), (after, None));
    }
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
    let wolf = world.new_monster(WOLF, &mut Lowest).unwrap();
    let sword = make(&world, SWORD);
    let sword = world.enter_item(sword, Counting::Changes);
    world.enter(wolf, id).unwrap();
    assert_eq!(world.remove_room(id), Err(CannotRemove::InUse));
    world.leave(wolf);
    world.put(sword, Place::Room(id)).unwrap();
    assert_eq!(world.remove_room(id), Err(CannotRemove::InUse));
    world.put(sword, Place::Carried(wolf)).unwrap();
    assert_eq!(world.remove_room(id).as_ref(), Ok(&room));
    assert_eq!(world.remove_room(id), Err(CannotRemove::Gone));
    assert_eq!(
        (world.find_room(RoomNumber(1)), world.room(id)),
        (None, None)
    );
    let new = world.enter_room(room).unwrap();
    assert_eq!(world.find_room(RoomNumber(1)), Some(new));
    assert_eq!((new.place(), world.room(id)), (id.place(), None));
    let numbers = world.rooms().map(|(_, room)| room.number().0);
    assert_eq!(numbers.collect::<Vec<_>>(), [1, 2]);
    fits(&world);
}

/// The arena against a plain list of all that ever came, with room for a few at a time and in all.
#[test]
fn an_arena_is_as_good_as_a_list_of_all_that_came() {
    #[derive(Clone, Copy, Debug)]
    enum Step {
        Insert,
        Remove(usize),
        Ask(usize),
    }
    let histories = |g: &mut Source| {
        let (most, in_all) = (g.int(0..5u32), g.int(0..40u64));
        let steps = (0..g.int(0..60)).map(|_| match g.int(0..5) {
            0 | 1 => Step::Insert,
            2 | 3 => Step::Remove(g.int(0..12)),
            _ => Step::Ask(g.int(0..12)),
        });
        let steps: Vec<Step> = steps.collect();
        (most, in_all, steps)
    };
    let outcomes = [
        "place taken again",
        "no place",
        "no number",
        "stale",
        "found",
    ];
    reaches(&outcomes, 2_000, histories, |(most, in_all, steps)| {
        let mut arena = Arena::limited(most, in_all);
        // Every handle, with whether its thing is there. The thing is its place in this list.
        let mut list: Vec<(Id<usize>, bool)> = Vec::new();
        // Counted from the newest.
        let pick = |list: &Vec<(Id<usize>, bool)>, back: usize| list.len().checked_sub(back + 1);
        for step in steps {
            let here = list.iter().filter(|(_, there)| *there).count();
            match step {
                Step::Insert => match arena.insert(list.len()) {
                    Ok(id) => {
                        assert!(here < most as usize && (list.len() as u64) < in_all);
                        cover(
                            list.iter().any(|(old, _)| old.place() == id.place()),
                            "place taken again",
                        );
                        list.push((id, true));
                    }
                    Err(Full(value)) => {
                        assert_eq!(value, list.len());
                        let no_place = here == most as usize;
                        assert!(no_place || list.len() as u64 == in_all);
                        cover(no_place, "no place");
                        cover(!no_place, "no number");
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
            arena.check().unwrap();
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
                let counting = if first {
                    Counting::Changes
                } else {
                    Counting::Stays
                };
                match what {
                    0 | 1 => {
                        let kind = if first { WOLF } else { GUARD };
                        characters.push(world.new_monster(kind, &mut Lowest).unwrap());
                    }
                    2 => {
                        let player = world.characters().next().map(|(_, one)| one.clone());
                        characters.extend(player.map(|player| world.enter_player(player)));
                    }
                    3 => {
                        let item = match back {
                            0..5 => make(&world, SWORD),
                            5..10 => make(&world, COIN),
                            _ => Item::new(ItemNumber(back as i32 * 100)),
                        };
                        items.push(world.enter_item(item, counting));
                    }
                    4 | 5 => {
                        let Some(at) = characters.len().checked_sub(back + 1) else {
                            continue;
                        };
                        let there = world.character(characters[at]).is_some();
                        assert_eq!(world.remove_character(characters[at]).is_some(), there);
                        cover(there, "monster gone");
                        cover(!there, "stale");
                    }
                    _ => {
                        let Some(at) = items.len().checked_sub(back + 1) else {
                            continue;
                        };
                        let there = world.item(items[at]).is_some();
                        assert_eq!(world.remove_item(items[at], counting).is_some(), there);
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
    let mut unfinished = 0;
    for kind in definitions.monsters.iter() {
        // One is never found, as the file is not in order.
        if definitions.monsters.find(kind.number).is_some() {
            let id = world.new_monster(kind.number, &mut Lowest).unwrap();
            assert_eq!(
                world.character(id).unwrap().kind(),
                Kind::Monster(kind.number)
            );
        }
    }
    for kind in definitions.items.iter() {
        let item = match making::varied_item(kind, &mut Lowest) {
            Varied::Finished(item) => item,
            Varied::WithProperty(item) => {
                unfinished += 1;
                item
            }
        };
        let id = world.enter_item(item, Counting::Changes);
        assert_eq!(world.item(id).unwrap().number(), kind.number);
    }
    assert_eq!(world.rooms().count(), 11_320);
    assert_eq!(world.characters().count(), 3_147);
    assert_eq!(world.items().count(), 2_965);
    let _ = unfinished;
    fits(&world);
}
