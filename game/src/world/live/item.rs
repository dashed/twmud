//! Items in the game.

use super::super::code::{Coded, ItemKind, Liquid};
use super::super::flags::{ItemFlags, WearFlags};
use super::super::known::Known;
use super::super::number::{ItemNumber, MonsterNumber};
use super::super::template::{Effect, Extra, KindRef, MOST_EFFECTS};
use super::super::text::Text;
use super::kept::Rent;
use super::perishing::Hours;
use crate::find::is_named;
use std::ops::{Deref, DerefMut};

/// One item in the game. It has everything of its own: two of the same number may differ.
///
/// Its number is that of its kind. No file may have it: an old save has items that nobody
/// describes any more, and they keep their number.
///
/// Where it is is not here: that is between things, and the [`World`](super::World) has it once. It
/// reads and is written like its [`ItemTraits`], but for its [`hours`](Item::hours).
///
/// Whoever has an `Item`, and not only a look at one, has something that is not in the world. It is
/// [made](crate::world::making) of its kind or read from a save, or was
/// [taken out](super::World::remove_item), and comes in once:
///
/// ```compile_fail,E0382
/// use game::world::live::{Item, Place, World};
/// fn twice(world: &mut World, item: Item, place: Place) {
///     let _ = world.add_item(item, place);
///     let _ = world.add_item(item, place);
/// }
/// ```
///
/// Nobody can make a second one of what there is,
///
/// ```compile_fail,E0308
/// use game::world::live::{Item, ItemId, World};
/// fn another(world: &World, item: ItemId) -> Option<Item> {
///     world.item(item).map(|item| item.clone())
/// }
/// ```
///
/// nor one with the number of a kind and nothing else of it:
///
/// ```compile_fail,E0624
/// use game::world::live::Item;
/// use game::world::number::ItemNumber;
/// fn blank() -> Item {
///     Item::new(ItemNumber(3022))
/// }
/// ```
#[derive(Debug, PartialEq)]
pub struct Item {
    known: Known<KindRef<ItemNumber>, ItemTraits>,
    pub(super) hours: Hours,
}

/// All about an item that can change.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemTraits {
    pub name: Text,
    pub short_description: Text,
    /// Absent while the long description awaits its first line.
    pub description: Option<Text>,
    pub action_description: Text,
    pub kind: Coded<ItemKind>,
    pub flags: ItemFlags,
    pub wear: WearFlags,
    pub values: [i32; 4],
    pub weight: Weight,
    pub cost: i32,
    pub rent: Rent,
    pub level: i64,
    pub durability: i64,
    pub encumbrance: i64,
    pub effects: [Effect; MOST_EFFECTS],
    /// In the order of the server's list.
    pub extras: Vec<Extra>,
    /// Whose corpse it is, or a part of one that somebody can still tell. None for anything else.
    pub remains: Option<Remains>,
    /// Its owner has it marked as nothing for a robber, if it is not 0.
    pub no_loot: i32,
    /// Drawn for each: `tick`, below 200.
    pub beat: u8,
}

/// What an item weighs by itself. What is in a container for drinks counts, and is no part of what is written
/// down here: so nobody who fills, drinks or pours can forget it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// Whatever happens to it.
    Always(i32),
    /// Of a container for drinks, without what is in it. For most cups in the files this is less than
    /// nothing, as they hold more than they weigh.
    Empty(i64),
}

impl From<i32> for Weight {
    fn from(weight: i32) -> Weight {
        Weight::Always(weight)
    }
}

/// Whose a corpse is: `char_name`, `char_vnum` and `sample_level`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remains {
    /// The name of a player, or the words that meant a monster. Nobody can tell it of dust.
    pub name: Option<Text>,
    /// None for a player.
    pub kind: Option<MonsterNumber>,
    /// The highest that they had in any class.
    pub level: u8,
}

/// Whose corpse a thing is: `whose_corpse`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corpse<'a> {
    /// A thing that is only called so, as one from a file of the world.
    OfNobody,
    OfMonster(MonsterNumber),
    /// By their own name.
    OfPlayer(&'a Text),
}

impl Item {
    /// `VOBJ_SAMPLE` in structs.h, and `SAMPLE_CORPSE` for one that was taken from a corpse.
    pub(crate) const SAMPLE: ItemNumber = ItemNumber(544);
    pub(crate) const OF_A_CORPSE: i32 = 4;

    /// An item with nothing but a number: [`ItemNumber::NONE`] for one that is made in the game,
    /// and for one from a save the number there, whether any file has it or not.
    pub(in crate::world) fn new(number: ItemNumber) -> Item {
        Item::by(number, ItemTraits::default())
    }

    pub(in crate::world) fn by(number: impl Into<KindRef<ItemNumber>>, about: ItemTraits) -> Item {
        Item {
            known: Known::by(number.into(), about),
            hours: Hours::default(),
        }
    }

    /// Of which kind it is, for good.
    pub fn number(&self) -> ItemNumber {
        self.entry().number()
    }

    /// The entry that supplied this item, or its number alone for an old save.
    pub fn entry(&self) -> KindRef<ItemNumber> {
        self.known.number()
    }

    /// All that anybody may change.
    pub(super) fn about_mut(&mut self) -> &mut ItemTraits {
        self.known.about_mut()
    }

    /// Whether somebody of this alignment can wear it. It zaps everybody else but gods.
    pub fn suits(&self, alignment: i32) -> bool {
        let hates = match alignment {
            ..=-350 => ItemFlags::ANTI_EVIL,
            350.. => ItemFlags::ANTI_GOOD,
            _ => ItemFlags::ANTI_NEUTRAL,
        };
        !self.flags.has(hates)
    }

    /// The kind of monster that this is a sample of, as shifters take one from a corpse: `is_sample`. It is 0
    /// for a sample of a player, or of a corpse that was nobody's. None if this is no sample.
    pub fn sample(&self) -> Option<MonsterNumber> {
        let is_sample = self.number() == Self::SAMPLE && self.values[3] == Self::OF_A_CORPSE;
        is_sample.then_some(MonsterNumber(self.values[2]))
    }
}

impl ItemTraits {
    /// The words on the floor, empty too when the field is unwritten.
    pub fn description(&self) -> &[u8] {
        self.description
            .as_ref()
            .map(Text::as_bytes)
            .unwrap_or_default()
    }

    /// What it weighs by itself, with what somebody can drink of it: `weigh_drinkcon` in act.obj2.c.
    pub fn weight(&self) -> i32 {
        match self.weight {
            Weight::Always(weight) => weight,
            Weight::Empty(weight) => {
                let weight = weight + i64::from(self.values[1]);
                weight.clamp(1, i32::MAX.into()) as i32
            }
        }
    }

    /// What a drink container has in it: water, if its file has a number that is on no list.
    pub fn liquid(&self) -> Liquid {
        self.known_liquid().unwrap_or(Liquid::Water)
    }

    pub fn known_liquid(&self) -> Option<Liquid> {
        let number = i8::try_from(self.values[2]).ok();
        number.and_then(|number| Coded::from_number(number).known())
    }

    /// None if it is no corpse. Nobody but this decides that: `IS_CORPSE` asks for a container that is called
    /// so, and for a value that is the number of its key in any other container. So what is left of a golem is
    /// none, nor a pile of dust.
    pub fn corpse(&self) -> Option<Corpse<'_>> {
        let remains = self.remains.as_ref();
        self.is_left_of_somebody(b"corpse")
            .then_some(match remains.map(|of| (of.kind, &of.name)) {
                Some((Some(kind), _)) => Corpse::OfMonster(kind),
                Some((None, Some(name))) => Corpse::OfPlayer(name),
                _ => Corpse::OfNobody,
            })
    }

    /// What a sherrinpip leaves: `IS_CARCASS`.
    pub fn is_carcass(&self) -> bool {
        self.is_left_of_somebody(b"carcass")
    }

    fn is_left_of_somebody(&self, called: &[u8]) -> bool {
        self.kind == ItemKind::Container.into()
            && self.values[2] != 0
            && is_named(called, self.name.as_bytes())
    }

    /// How a weapon hurts. Everything has a number for it, whether it is one or not.
    pub fn edge(&self) -> Edge {
        match self.values[3] {
            12 => Edge::Ranged,
            10.. => Edge::Slash,
            5.. => Edge::Pierce,
            _ => Edge::Blunt,
        }
    }
}

/// `GET_WPN_DMG_TYPE`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Blunt,
    Pierce,
    Slash,
    Ranged,
}

impl Edge {
    pub fn name(self) -> &'static str {
        match self {
            Edge::Blunt => "BLUNT",
            Edge::Pierce => "PIERCE",
            Edge::Slash => "SLASH",
            Edge::Ranged => "RANGED",
        }
    }
}

impl Deref for Item {
    type Target = ItemTraits;

    fn deref(&self) -> &ItemTraits {
        &self.known
    }
}

/// For whoever has it, and has not given it to the world.
impl DerefMut for Item {
    fn deref_mut(&mut self) -> &mut ItemTraits {
        &mut self.known
    }
}

/// Nothing at all.
impl Default for ItemTraits {
    fn default() -> ItemTraits {
        ItemTraits {
            name: Text::default(),
            short_description: Text::default(),
            description: Some(Text::default()),
            action_description: Text::default(),
            kind: Coded::from_number(0),
            flags: ItemFlags::default(),
            wear: WearFlags::default(),
            values: [0; 4],
            weight: Weight::Always(0),
            cost: 0,
            rent: Rent::default(),
            level: 0,
            durability: 0,
            encumbrance: 0,
            effects: [Effect::default(); MOST_EFFECTS],
            extras: Vec::new(),
            remains: None,
            no_loot: 0,
            beat: 0,
        }
    }
}
