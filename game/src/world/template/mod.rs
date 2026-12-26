//! What the files say about the world: its rooms, its zones, and the kinds of monsters and items.
//! Nothing here is in the game yet, and nothing here changes while it runs.
//!
//! [`load`] reads it all, or gives an error that says where: there is never half a world. What it
//! can read and is odd is in the [`Note`]s.
//!
//! What is read of the things that people do has files of its own: [`Deeds`]. So have the news, the
//! help and the like: [`Writings`]. `jan.wld`, which the server never opens, is not read here.

use std::collections::BTreeMap;

use super::number::{RoomNumber, ZoneNumber};
use super::text::Text;

mod deed;
mod item;
mod monster;
mod program;
mod reader;
mod report;
mod room;
mod shop;
mod table;
mod writing;
mod zone;

pub use deed::{Blow, Deed, Deeds, Pose, Posed, Shown, Social, Towards, WithCodes};
pub(crate) use item::with_the_place_of_a_light;
pub use item::{Effect, ItemTemplate, MOST_EFFECTS};
pub use monster::{Dice, HitPoints, Immunity, MonsterTemplate, Sounds};
pub use program::{Constant, Function, OldProgram, Programs, Script, Trigger, parameters};
pub use report::{LoadError, Note, Oddity, Place, Problem, Record, Reference, Target};
pub(super) use room::empty;
pub use room::{Exit, LAST_ROOM, River, Room, RoomTraits, Teleport};
pub use shop::{Hours, Message, Messages, Shop};
pub(crate) use table::index_name;
pub use table::{Numbered, Table};
pub use writing::{Guide, Notice, Topic, Writings};
pub use zone::{Action, Command, Zone};

pub(crate) use reader::{is_space, number, without_space};

use reader::{Findings, Reader};

/// The files of a world, by their name below its directory, with a `/` between the parts.
#[derive(Clone, Debug, Default)]
pub struct Files(BTreeMap<String, Vec<u8>>);

const ROOMS: &str = "tinyworld.wld";
const ZONES: &str = "tinyworld.zon";
const MONSTERS: &str = "tinyworld.mob";
const ITEMS: &str = "tinyworld.obj";
const SHOPS: &str = "tinyworld.shp";

/// Below the folder of the world, only these and what is in them have files that are wanted.
const FOLDERS: [&str; 3] = ["mobprogs", "progs", "greeting"];

impl Files {
    pub fn insert(&mut self, name: impl Into<String>, bytes: Vec<u8>) {
        self.0.insert(name.into(), bytes);
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.0.get(name).map(Vec::as_slice)
    }

    fn entry(&self, name: &str) -> Option<(&str, &[u8])> {
        let (name, bytes) = self.0.get_key_value(name)?;
        Some((name, bytes))
    }

    /// Whether a file in this folder may be wanted, or in one below it. Whoever looks for files has
    /// to go through all of these, and need not open another one.
    pub fn may_hold(folder: &str) -> bool {
        let top = folder.split('/').next();
        FOLDERS.map(Some).contains(&top)
    }

    /// Whether [`load`], [`Deeds::load`] or [`Writings::load`] may want to read a file with this
    /// name. Players' files are none of them.
    pub fn is_wanted(name: &str) -> bool {
        let folder = name.rsplit_once('/').map(|(folder, _)| folder);
        if !folder.is_none_or(Files::may_hold) {
            return false;
        }
        let is_program = name.ends_with(".prg") || name.ends_with(".ini");
        let of_programs = name.starts_with("mobprogs/") || name.starts_with("progs/");
        let of_the_world = [ROOMS, ZONES, MONSTERS, ITEMS, SHOPS].contains(&name);
        let of_texts = deed::FILES.contains(&name) || writing::is_wanted(name);
        of_the_world || of_texts || is_program && of_programs
    }
}

/// Everything that the files say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Definitions {
    /// See [`Definitions::zone`].
    pub zones: Vec<Zone>,
    pub rooms: BTreeMap<RoomNumber, Room>,
    pub monsters: Table<MonsterTemplate>,
    pub items: Table<ItemTemplate>,
    pub shops: Vec<Shop>,
    pub programs: Programs,
}

/// What can be looked at in a room or at an item, by a word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extra {
    pub keywords: Text,
    pub description: Text,
}

impl Extra {
    fn read(file: &mut Reader) -> Result<Extra, LoadError> {
        Ok(Extra {
            keywords: file.text()?,
            description: file.text()?,
        })
    }
}

impl Definitions {
    pub fn zone(&self, zone: ZoneNumber) -> Option<&Zone> {
        self.zones.get(usize::from(zone.0))
    }

    /// Who keeps a shop, if anybody does.
    pub fn keeper(&self, shop: &Shop) -> Option<&MonsterTemplate> {
        self.monsters.find(shop.keeper)
    }

    /// Whether what a number names is there.
    pub fn has(&self, target: Target) -> bool {
        match target {
            Target::Room(number) => self.rooms.contains_key(&number),
            Target::Monster(number) => self.monsters.find(number).is_some(),
            Target::Item(number) => self.items.find(number).is_some(),
            Target::ZoneOf(room) => self.zones.iter().any(|zone| zone.last_room > room),
        }
    }

    /// How many of a kind the commands of the zones allow at most, or -1: what the server puts
    /// into its tables when it starts (`renum_zone_table` in db.world.c). It is that of the entry that
    /// is found by this number. Any other with the same number is nowhere in the game.
    pub fn limit(&self, kind: Target) -> i32 {
        let commands = self.zones.iter().flat_map(|zone| &zone.commands);
        let limits = commands.filter_map(|command| command.action.limits());
        limits
            .filter(|(limited, _)| *limited == kind)
            .map(|(_, limit)| limit)
            .fold(-1, i32::max)
    }
}

/// A world, and what is odd about its files, in the order in which they are read.
#[derive(Clone, Debug, PartialEq)]
pub struct Loaded {
    pub definitions: Definitions,
    pub notes: Vec<Note>,
}

/// Reads the files of a world.
pub fn load(files: &Files) -> Result<Loaded, LoadError> {
    let mut findings = Findings::default();
    let zones = zone::load(files, ZONES, &mut findings)?;
    let mut definitions = Definitions {
        rooms: room::load(files, ROOMS, &zones, &mut findings)?,
        zones,
        monsters: monster::load(files, MONSTERS, &mut findings)?,
        items: item::load(files, ITEMS, &mut findings)?,
        shops: shop::load(files, SHOPS, &mut findings)?,
        programs: Programs::default(),
    };
    definitions.programs = program::load(files, &definitions, &mut findings)?;

    let Findings { mut notes, wanted } = findings;
    for wanted in wanted {
        if !definitions.has(wanted.target) {
            notes.push(Note {
                place: wanted.place(),
                oddity: Oddity::Dangling(wanted.reference, wanted.target),
            });
        }
    }
    Ok(Loaded { definitions, notes })
}
