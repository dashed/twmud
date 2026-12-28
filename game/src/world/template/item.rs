//! What the items of a kind have in common: `parse_object` in db.object.c.

use rules::effects::change::On;

use super::super::code::{Coded, ItemKind};
use super::super::flags::{ItemFlags, WearFlags};
use super::super::number::ItemNumber;
use super::super::text::Text;
use super::reader::{Findings, LINE, Reader};
use super::report::{LoadError, Oddity, Record, Reference, Target};
use super::table::{KindRef, Numbered, Table};
use super::{Extra, Files};

/// How many effects an item can have: `MAX_OBJ_AFFECT` in structs.h.
pub const MOST_EFFECTS: usize = 5;

/// What burns can be used as a light, also where the file or the save was written before there was a
/// flag for that.
pub(crate) fn with_the_place_of_a_light(
    wear: WearFlags,
    kind: Coded<ItemKind>,
    values: [i32; 4],
) -> WearFlags {
    match kind.known() == Some(ItemKind::Light) && values[2] != 0 {
        true => wear.with(WearFlags::WEAR_LIGHT),
        false => wear,
    }
}

/// A kind of item, as its file has it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemTemplate {
    pub number: ItemNumber,
    place: u16,
    /// The words that players can call it by.
    pub name: Text,
    /// The words by which the index knows this kind.
    pub index_name: Text,
    /// What it is called in a sentence.
    pub short_description: Text,
    /// The line that is seen in the room.
    pub description: Text,
    /// What is seen when it is used.
    pub action_description: Text,
    pub kind: Coded<ItemKind>,
    pub flags: ItemFlags,
    pub wear: WearFlags,
    /// What they mean depends on the kind.
    pub values: [i32; 4],
    pub weight: i32,
    pub cost: i32,
    pub rent: i32,
    pub level: i64,
    pub durability: i64,
    pub encumbrance: i64,
    /// Those that the file has, at most [`MOST_EFFECTS`].
    pub effects: Vec<Effect>,
    /// In the order of the file.
    pub extras: Vec<Extra>,
}

/// What an item does to who wears it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Effect {
    /// What it changes, by its [number](On::number). 0 is nothing.
    pub on: i16,
    /// By how much, or a set of flags, or a spell.
    pub by: i64,
}

impl Effect {
    pub const fn new(on: On, by: i64) -> Effect {
        let on = on.number() as i16;
        Effect { on, by }
    }

    pub const fn is_on(&self, what: On) -> bool {
        self.on == what.number() as i16
    }
}

impl ItemTemplate {
    /// As found in the index, including any entry hidden from a search by number.
    pub fn entry(&self) -> KindRef<ItemNumber> {
        KindRef::at(self.number, self.place)
    }
}

impl Numbered for ItemTemplate {
    type Number = ItemNumber;

    fn number(&self) -> ItemNumber {
        self.number
    }
}

pub(super) fn load<'a>(
    files: &'a Files,
    name: &str,
    findings: &mut Findings<'a>,
) -> Result<Table<ItemTemplate>, LoadError> {
    let mut file = Reader::open(files, name, findings)?;
    Table::load(
        &mut file,
        |number| (ItemNumber(number), Record::Item(ItemNumber(number))),
        item,
    )
}

fn item(
    file: &mut Reader,
    number: ItemNumber,
    place: u16,
    index: &[u8],
) -> Result<ItemTemplate, LoadError> {
    let (name, index_name) = file.names(index)?;
    let short_description = file.long_text()?;
    let description = file.long_text()?;
    let action_description = file.long_text()?;

    file.line("the kind of an item")?;
    let kind = Coded::<ItemKind>::from_number(file.number("the kind of an item")?);
    let flags = ItemFlags(file.bits("the flags of an item")?);
    let mut wear = WearFlags(file.number("where an item is worn")?);
    file.line("the values of an item")?;
    let mut values = [0; 4];
    for value in &mut values {
        *value = file.number("a value of an item")?;
    }
    // The server says so in its log and goes on without these flags.
    const RANGED: i32 = 12;
    let in_hand = WearFlags::WIELD.with(WearFlags::HOLD);
    if values[3] == RANGED && wear.has(in_hand) {
        file.note(Oddity::RangedInHand);
        wear = wear.without(in_hand);
    }
    wear = with_the_place_of_a_light(wear, kind, values);
    let key = ItemNumber(values[2]);
    if kind.known() == Some(ItemKind::Container) && key.0 >= 0 {
        file.want(Reference::ContainerKey, Target::Item(key));
    }
    file.line("the weight of an item")?;
    let weight = file.number("the weight")?;
    let cost = file.number("the cost")?;
    let rent = file.number("the rent")?;
    file.line("the level of an item")?;
    let level = file.number("the level")?;
    let durability = file.number("the durability")?;
    let encumbrance = file.number("the encumbrance")?;

    let mut effects = Vec::new();
    let mut extras = Vec::new();
    while let Some(line) = file.next_line(LINE) {
        match line[0] {
            b'#' | b'$' => break,
            b'E' => extras.push(Extra::read(file)?),
            b'A' => {
                file.line("an effect of an item")?;
                if effects.len() == MOST_EFFECTS {
                    file.note(Oddity::EffectLeftOut);
                    continue;
                }
                effects.push(Effect {
                    on: file.number("what an effect changes")?,
                    by: file.bits("by how much an effect changes it")? as i64,
                });
            }
            _ => file.skipped(line),
        }
    }
    Ok(ItemTemplate {
        number,
        place,
        name,
        index_name,
        short_description,
        description,
        action_description,
        kind,
        flags,
        wear,
        values,
        weight,
        cost,
        rent,
        level,
        durability,
        encumbrance,
        effects,
        extras,
    })
}
