//! Which procedure that is compiled in each kind of monster has, and what that gives to a new one:
//! `game::monsters::procedures`.

use std::collections::BTreeMap;

use conformance::compile::Build;
use conformance::inventory::{Row, list};
use conformance::world::{NOW, Seeded, beginners};
use game::carrying::DONATIONS;
use game::drinking::FOUNTAINS;
use game::monsters::procedures::{Compiled, of};
use game::world::live::World;
use game::world::number::{MonsterNumber, RoomNumber};

use super::world::{copy_of_shipped, delete, load, run};

mod turns;

/// `3 7-9` are four kinds.
fn kinds(place: &str) -> impl Iterator<Item = i32> {
    let number = |text: &str| text.parse::<i32>().unwrap();
    place.split(' ').flat_map(move |some| {
        let (first, last) = some.split_once('-').unwrap_or((some, some));
        number(first)..=number(last)
    })
}

/// Each kind has the procedure that it has in the server, and no other kind has any. What the server has is
/// in `inventory.tsv`, and `inventory::the_list_is_what_the_server_has` compares that with it.
#[test]
fn each_kind_has_the_procedure_of_the_server() {
    let mut theirs: BTreeMap<i32, String> = BTreeMap::new();
    for row in list().iter().filter(|row| row.kind == "mob special") {
        let name = row.name.replace('_', "").to_lowercase();
        for kind in kinds(row.place()) {
            let other = theirs.insert(kind, name.clone());
            assert_eq!(other, None, "{kind}");
        }
    }
    let lib = copy_of_shipped();
    let shipped = load(&lib).definitions;
    delete(lib);
    let all: Vec<_> = shipped.monsters.iter().map(|kind| kind.number).collect();
    let mut world = World::new(shipped);
    let (mut have, mut keep) = (0, 0);
    let mut hidden = Vec::new();
    for kind in all {
        let Ok(who) = world.new_monster(kind, NOW, &mut Seeded::new(1)) else {
            // It stands in the wrong place of the file: neither server finds it by its number.
            hidden.push(kind);
            continue;
        };
        let own = of(&world, who);
        let name = own.map(|own| format!("{own:?}").to_lowercase());
        assert_eq!(name, theirs.remove(&kind.0), "{kind}");
        have += u32::from(own.is_some());
        keep += u32::from(own == Some(Compiled::ShopKeeper));
    }
    assert_eq!(hidden, [MonsterNumber(17001)]);
    assert_eq!(theirs, BTreeMap::new());
    assert_eq!((have, keep), (1503, 65));
}

/// So has each room with a fountain, and the one with the chests.
#[test]
fn fountains_and_chests_are_in_the_rooms_of_the_server() {
    let rooms = |name: &str| -> Vec<i64> {
        let rows = list();
        let of_it = |row: &&Row| row.kind == "room special" && row.name == name;
        let row = rows.iter().find(of_it).expect(name);
        kinds(row.place()).map(i64::from).collect()
    };
    let ours = |rooms: &[RoomNumber]| rooms.iter().map(|room| room.0).collect::<Vec<_>>();
    assert_eq!(ours(&FOUNTAINS), rooms("Fountain"));
    assert_eq!(ours(&[DONATIONS]), rooms("Donation"));
}

/// One of each kind of the shipped world: its classes and levels, mana and movement, what it knows, and
/// for a keeper the gold and the things of the shop. All of it takes the same random numbers.
#[test]
fn each_kind_begins_as_in_the_server() {
    const SEED: u64 = 20_261_225;
    let lib = copy_of_shipped();
    let args = ["begins".into(), SEED.to_string()];
    let ran = run(Build::Normal, &lib, &args, 100);
    let (_, said) = ran.out.split_once("begins\n").unwrap_or_default();
    let (said, _) = said.split_once("done\n").expect(&ran.log);
    let ours = beginners(load(&lib).definitions, SEED);
    delete(lib);
    assert_eq!(ours.len(), said.lines().count());
    // Only the words that one of them has and the other has not: a line may have hundreds.
    let without = |line: &str, other: &str| -> Vec<String> {
        let others: Vec<_> = other.split(' ').collect();
        let words = line.split(' ').filter(|word| !others.contains(word));
        words.map(Into::into).collect()
    };
    let differ: Vec<_> = (ours.iter().zip(said.lines()))
        .filter(|(ours, theirs)| ours != theirs)
        .map(|(ours, theirs)| {
            let kind = ours.split(' ').next();
            (kind, without(ours, theirs), without(theirs, ours))
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} differ: {:#?}",
        differ.len(),
        &differ[..differ.len().min(20)]
    );
    let can_nothing = ours.iter().filter(|one| one.contains(" knows drawn "));
    assert!(ours.len() - can_nothing.count() > 1000);
}
