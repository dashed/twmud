//! Portals, a mirror, a pool of stones and the pools of the astral plane. Whoever looks into one of them sees
//! another room, and whoever enters it comes out there: `portal`, `mirror` and `stones` in spec_obj.c, and
//! `astral_pool` in spec_astral.c.

use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, first_that_counts};
use crate::find::{self, People, Wanted};
use crate::looking::{self, Eyes, look_from_afar};
use crate::movement::come_into;
use crate::random::Random;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, Item, Kind, RoomId, World};
use crate::world::number::{ItemNumber, MonsterNumber, RoomNumber};

pub mod gates;

const ENTER: CommandNumber = CommandNumber::of("enter");
const LOOK: CommandNumber = CommandNumber::of("look");
const EXAMINE: CommandNumber = CommandNumber::of("examine");

/// Something that leads to another room, and that somebody calls by its name.
#[derive(Clone, Copy)]
pub enum Gateway {
    /// It leads there, and everybody who comes out of it is seen.
    Thing(&'static Texts, RoomNumber),
    /// This monster is a pool, and leads to one of these rooms, each time to another one.
    Pool(CharacterId, usize),
}

/// What is read at one that is a thing.
pub struct Texts {
    /// How somebody has to call it.
    word: &'static [u8],
    name: &'static str,
    /// When a thing has a different name in the log than in the message to a visitor.
    in_log: Option<&'static str>,
    gazes: &'static str,
    /// To the others in the room.
    is_seen_to_gaze: &'static str,
    enters: &'static str,
    is_seen_to_enter: &'static str,
    /// To those in the other room.
    comes_out: Option<&'static str>,
}

const PORTAL: Texts = Texts {
    word: b"portal",
    name: "portal",
    in_log: None,
    gazes: "As you gaze into the portal, you become mesmerized by the swirling lights.\n\r",
    is_seen_to_gaze: "$n gazes into the swirling lights and color of the portal.",
    enters: "You step through the portal.\n\r",
    is_seen_to_enter: "$n steps into the portal.",
    comes_out: Some("$n appears from a cloud of swirling mist."),
};

const MIRROR: Texts = Texts {
    word: b"mirror",
    name: "mirror",
    in_log: None,
    gazes: "As you gaze into the mirror, you become mesmerized by the swirling lights.\n\r",
    is_seen_to_gaze: "$n gazes into the swirling lights and color of the mirror.",
    enters: "You step through the mirror.\n\r",
    is_seen_to_enter: "$n steps into the mirror.",
    comes_out: PORTAL.comes_out,
};

const STONES: Texts = Texts {
    word: b"pool",
    name: "stone pool",
    in_log: Some("stones"),
    gazes: "As you gaze into the pool, you become mesmerized by the swirling lights.\n\r",
    is_seen_to_gaze: "$n gazes into the swirling lights and colors of the stone pool.",
    enters: "You wade into the pool of stones.\n\r",
    is_seen_to_enter: "$n wades into the pool of stones.",
    comes_out: Some("$n wades his way out of the pool of stones."),
};

/// Of the pools, which nobody is seen to come out of. They have more names than this one.
const POOL: Texts = Texts {
    word: b"pool",
    name: "color pool",
    in_log: None,
    gazes: STONES.gazes,
    is_seen_to_gaze: "$n gazes into the swirling lights and color of the pool.",
    enters: "You slowly wade into the shimmering lights of the pool...\n\r\
             A floating sensation overcomes you as the lights grow intense all around....\n\r\
             The feeling fades as the lights dissipate and you arrive...\n\r\n\r",
    is_seen_to_enter: "$n slowly wades into the pool and is enveloped by the lights.",
    comes_out: None,
};

/// After what they read as they gaze into any of them.
const EMERGES: &str = "An image begins to emerge as you look more closely...\n\r\n\r";

/// Where the pools of the astral plane lead, from the first kind on: `pool_exits`.
const FIRST_POOL: i32 = 7600;
pub const EXITS: [[i64; 5]; 15] = [
    [21838, 21817, 21820, 21837, 21809], // Sauria
    [25079, 25078, 25094, 25033, 25049], // the Abyss
    [1562, 1568, 1570, 1575, 1561],      // the tower of sorcery
    [23140, 23135, 23136, 23130, 23126], // Cthulhu
    [13776, 13759, 13760, 13757, 13762], // Hades
    [539, 543, 573, 592, 536],           // Troy
    [2704, 2722, 2709, 2729, 2785],      // Tyrsis
    [4202, 4205, 4206, 4214, 4246],      // the Mongols
    [5129, 5127, 5121, 5122, 5100],      // the city of the drow
    [6615, 6610, 6607, 6603, 6604],      // Camelot
    [9201, 9216, 9215, 9231, 9254],      // the hill giants
    [10052, 10080, 10076, 10053, 10055], // the galaxy
    [16204, 16205, 16206, 16210, 16219], // the caves below
    [19201, 19204, 19220, 19221, 19214], // Mistamere
    [21039, 21020, 21021, 21028, 21038], // Orshingal
];

/// The kinds of things that lead somewhere.
const PORTALS: [ItemNumber; 2] = [ItemNumber(382), ItemNumber(383)];
const THE_MIRROR: ItemNumber = ItemNumber(30041);
const THE_STONES: ItemNumber = ItemNumber(30042);

impl Gateway {
    pub fn of_item(item: &Item) -> Option<Gateway> {
        match item.number() {
            number if PORTALS.contains(&number) => {
                Some(Gateway::Thing(&PORTAL, RoomNumber(item.values[2].into())))
            }
            THE_MIRROR => Some(Gateway::Thing(&MIRROR, RoomNumber(30036))),
            THE_STONES => Some(Gateway::Thing(&STONES, RoomNumber(30006))),
            _ => None,
        }
    }

    pub fn of_monster(world: &World, who: CharacterId) -> Option<Gateway> {
        let Kind::Monster(MonsterNumber(kind)) = world.character(who)?.kind() else {
            return None;
        };
        let place = usize::try_from(kind.checked_sub(FIRST_POOL)?).ok()?;
        (place < EXITS.len()).then_some(Gateway::Pool(who, place))
    }

    /// Where it leads now, if that is what somebody calls it. A pool draws that.
    fn leads(
        self,
        scene: &mut impl Eyes,
        who: CharacterId,
        name: &[u8],
    ) -> Option<(&'static Texts, RoomNumber)> {
        match self {
            Gateway::Thing(texts, to) => (name == texts.word).then_some((texts, to)),
            Gateway::Pool(pool, place) => {
                let exits = EXITS.get(place)?;
                let is_meant = !name.is_empty()
                    && find::person(scene, who, Wanted::read(name), People::Here) == Some(pool);
                if !is_meant {
                    return None;
                }
                let one = usize::try_from(scene.random().number(0, 4)).ok()?;
                Some((&POOL, RoomNumber(*exits.get(one)?)))
            }
        }
    }
}

/// Somebody has typed a command where this is, and this behind it. Whether it takes that.
pub fn hears(
    scene: &mut (impl Stage + Eyes),
    gateway: Gateway,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let enters = match command {
        ENTER => true,
        LOOK | EXAMINE => false,
        _ => return false,
    };
    let (name, _) = first_that_counts(argument);
    let Some((texts, to)) = gateway.leads(scene, who, &name) else {
        return false;
    };
    let Some(room) = scene.world().find_room(to) else {
        let note = match gateway {
            Gateway::Pool(_, place) => {
                format!(
                    "illegal room in color pools at index {place}, room {}.",
                    to.0
                )
            }
            Gateway::Thing(..) => {
                let name = texts.in_log.unwrap_or(texts.name);
                format!("illegal room {} for {name} target.", to.0)
            }
        };
        all_gods_read(scene, &note);
        let text = format!(
            "This {} is experiencing technical difficulties.\n\r",
            texts.name
        );
        scene.tell(who, &text);
        return true;
    };
    match enters {
        true => goes(scene, texts, who, room),
        false => gazes(scene, gateway, texts, who, room),
    }
    true
}

fn gazes(
    scene: &mut (impl Stage + Eyes),
    gateway: Gateway,
    texts: &Texts,
    who: CharacterId,
    into: RoomId,
) {
    scene.tell(who, texts.gazes);
    scene.tell(who, EMERGES);
    scene.act(&Act::new(texts.is_seen_to_gaze, who), To::Room);
    match gateway {
        Gateway::Thing(..) => look_from_afar(scene, who, into),
        // Nothing but the place is seen in a pool, and nobody there.
        Gateway::Pool(..) => {
            let room = scene.world().room(into);
            let text = room.map(|room| room.description.as_bytes().to_vec());
            scene.tell(who, &text.unwrap_or_default());
        }
    }
}

fn goes(scene: &mut (impl Stage + Eyes), texts: &Texts, who: CharacterId, to: RoomId) {
    scene.act(&Act::new(texts.is_seen_to_enter, who), To::Room);
    scene.tell(who, texts.enters);
    // The log says why somebody stays where they are.
    if come_into(scene, who, to).is_err() {
        return;
    }
    looking::look(scene, who, b"");
    if let Some(text) = texts.comes_out {
        scene.act(&Act::new(text, who).hidden(), To::Room);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::world::making;

    /// All four values vary independently. Only the two portals read a destination from the item.
    fn destinations(read: impl FnOnce(&mut Item) -> Option<Gateway>) {
        let kind: i32 = kani::any();
        let values: [i32; 4] = kani::any();
        kani::cover!(
            kind == 382 && values[2] < 0,
            "a portal to a negative number"
        );
        kani::cover!(
            kind == 383 && values[2] != values[3],
            "a distinct fourth value"
        );
        kani::cover!(kind == 30041, "a mirror");
        kani::cover!(kind == 30042, "a stone pool");
        kani::cover!(kind == -1, "an item of no kind");

        let mut item = making::of_no_kind(ItemNumber(kind));
        item.values = values;
        let found = match read(&mut item) {
            Some(Gateway::Thing(texts, to)) => Some((texts.word, to.0)),
            Some(Gateway::Pool(..)) => panic!("a thing became a monster"),
            None => None,
        };
        let expected: Option<(&[u8], i64)> = match kind {
            382 | 383 => Some((b"portal", i64::from(values[2]))),
            30041 => Some((b"mirror", 30036)),
            30042 => Some((b"pool", 30006)),
            _ => None,
        };
        assert!(found == expected);
    }

    #[kani::proof]
    #[kani::unwind(8)]
    fn only_a_portal_takes_its_destination_from_the_item() {
        destinations(|item| Gateway::of_item(item));
    }

    #[kani::proof]
    #[kani::unwind(8)]
    #[kani::should_panic]
    fn a_portal_that_uses_the_fourth_value_is_noticed() {
        destinations(|item| {
            item.values.swap(2, 3);
            Gateway::of_item(item)
        });
    }
}
