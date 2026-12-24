//! Items in the game.

use super::super::code::{Coded, ItemKind};
use super::super::flags::{ItemFlags, WearFlags};
use super::super::number::ItemNumber;
use super::super::template::{Effect, Extra, MOST_EFFECTS};
use super::super::text::Text;

/// One item in the game. It has everything of its own: two of the same number may differ.
///
/// Where it is is not here: that is between things, and the [`World`](super::World) will have it
/// once.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub(in crate::world) number: ItemNumber,
    pub name: Text,
    pub short_description: Text,
    pub description: Text,
    pub action_description: Text,
    pub kind: Coded<ItemKind>,
    pub flags: ItemFlags,
    pub wear: WearFlags,
    pub values: [i32; 4],
    pub weight: i32,
    pub cost: i32,
    pub rent: i32,
    pub level: i64,
    pub durability: i64,
    pub encumbrance: i64,
    pub effects: [Effect; MOST_EFFECTS],
    /// In the order of the server's list.
    pub extras: Vec<Extra>,
    /// Drawn for each: `tick`, below 200.
    pub beat: u8,
}

impl Item {
    /// An item with nothing but a number: [`ItemNumber::NONE`] for one that is made in the game,
    /// and for one from a save the number there, whether any file has it or not.
    pub fn new(number: ItemNumber) -> Item {
        Item {
            number,
            name: Text::default(),
            short_description: Text::default(),
            description: Text::default(),
            action_description: Text::default(),
            kind: Coded::from_number(0),
            flags: ItemFlags::default(),
            wear: WearFlags::default(),
            values: [0; 4],
            weight: 0,
            cost: 0,
            rent: 0,
            level: 0,
            durability: 0,
            encumbrance: 0,
            effects: [Effect::default(); MOST_EFFECTS],
            extras: Vec::new(),
            beat: 0,
        }
    }

    /// The number of its kind, for good. No file may have it: an old save has items that nobody
    /// describes any more, and they keep their number.
    pub fn number(&self) -> ItemNumber {
        self.number
    }
}
