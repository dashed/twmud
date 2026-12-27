//! Which procedure that is compiled in each kind of monster has, and what that gives to a new one:
//! `game::monsters::procedures`.

use std::collections::BTreeMap;

use conformance::compile::Build;
use conformance::inventory::list;
use conformance::world::{NOW, Seeded, beginners};
use game::monsters::procedures::{Compiled, of};
use game::world::live::World;
use game::world::making::saved_item;
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use server::specials::{self, Procedure};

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
    crate::telling::hero::the_tormentor();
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
        // Of all these, only some take commands so far.
        let takes = match name.as_deref() {
            Some("statteller") => Some(Procedure::PalmReader),
            Some("practicemaster") => Some(Procedure::PracticeMaster),
            Some("shopkeeper") => Some(Procedure::Keeper),
            Some("receptionist") => Some(Procedure::Receptionist),
            Some("astralpool" | "gateproc") => Some(Procedure::Gateway),
            Some("tormentor") => Some(Procedure::Tormentor),
            Some("blocker") => Some(Procedure::Blocker),
            Some("liquidproc" | "cocoonproc") => Some(Procedure::Still),
            Some("mobheroring") => Some(Procedure::Emperor),
            Some("dungeonmaster") => Some(Procedure::DungeonMaster),
            Some("lattimore") => Some(Procedure::Lattimore),
            Some("mayor") => Some(Procedure::Mayor),
            Some("avatarmallune") => Some(Procedure::Avatar),
            Some("repairguy") => Some(Procedure::Mender),
            Some(name) if name.ends_with("guildmasters") => Some(Procedure::GuildMaster),
            _ => None,
        };
        assert_eq!(specials::of_monster(&world, who), takes, "{kind}");
        assert_eq!(name, theirs.remove(&kind.0), "{kind}");
        have += u32::from(own.is_some());
        keep += u32::from(own == Some(Compiled::ShopKeeper));
    }
    assert_eq!(hidden, [MonsterNumber(17001)]);
    assert_eq!(theirs, BTreeMap::new());
    assert_eq!((have, keep), (1503, 65));
}

/// So has each room and each kind of item, and no other one has any. Whoever ports a procedure says here
/// which one of the Rust server it is.
#[test]
fn rooms_and_items_have_the_procedures_of_the_server() {
    use Procedure::*;
    const ALL: [(&str, Option<Procedure>); 21] = [
        // Rooms.
        ("Donation", Some(Chests)),
        ("Fountain", Some(Fountain)),
        ("bank", Some(Bank)),
        ("clan_altar", Some(Altar)),
        ("clan_donation_shop", Some(Copier)),
        ("clan_forger", Some(Forger)),
        ("clan_restring_shop", Some(Renamer)),
        ("dump", Some(Dump)),
        ("guild_bank", Some(GuildBank)),
        ("morgue_shops", Some(Morgue)),
        ("pawnshop", Some(Pawnshop)),
        ("pet_shops", Some(PetShop)),
        ("pray_for_items", Some(Prayers)),
        // This one stays out: see game/README.md.
        ("storeroom", None),
        // Items.
        ("astral_berry", Some(Berry)),
        ("board", Some(Board)),
        ("genie_lamp", Some(Lamp)),
        ("mirror", Some(Gateway)),
        ("obj_hero_ring", Some(HeroRing)),
        ("portal", Some(Gateway)),
        ("stones", Some(Gateway)),
    ];
    /// The highest number of a room or an item that the files have is far below.
    const LAST: i32 = 60_000;

    let theirs = |what: &str| -> BTreeMap<i32, Procedure> {
        let rows = list().into_iter().filter(|row| row.kind == what);
        let each = rows.flat_map(|row| {
            let own = ALL.iter().find(|(name, _)| *name == row.name);
            let (_, own) = own.unwrap_or_else(|| panic!("{} is not in the list here", row.name));
            let kinds: Vec<_> = kinds(row.place()).collect();
            kinds.into_iter().filter_map(|kind| Some((kind, (*own)?)))
        });
        each.collect()
    };
    let ours = |of: fn(i32) -> Option<Procedure>| -> BTreeMap<i32, Procedure> {
        (0..LAST)
            .filter_map(|kind| Some((kind, of(kind)?)))
            .collect()
    };
    let rooms = ours(|number| specials::of_room(RoomNumber(number.into())));
    assert_eq!(rooms, theirs("room special"));
    let items = ours(|number| {
        specials::of_item(&saved_item(ItemNumber(number), None, &mut Seeded::new(1)))
    });
    assert_eq!(items, theirs("object special"));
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
