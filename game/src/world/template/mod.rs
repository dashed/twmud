//! What the files say about the world: its rooms, its zones, and the kinds of monsters and items.
//! Startup and later reads use the same file formats.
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
mod reload;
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
pub(crate) use program::Owners;
pub use program::{
    Constant, Function, MOST_WORDS, OldProgram, ProgramFile, Programs, Script, Trigger, parameters,
};
pub use reload::{Reloaded, TextFile};
pub use report::{LoadError, Note, Oddity, Place, Problem, Record, Reference, Target};
pub(super) use room::empty;
pub use room::{Exit, ExitText, LAST_ROOM, River, Room, RoomDescription, RoomTraits, Teleport};
pub(crate) use room::{ReadRoom, read_rooms};
pub use shop::{Hours, Message, Messages, Shop};
pub use table::{KindRef, Numbered, Table};
pub use writing::{Greetings, Guide, Notice, Page, Topic, Writings};
pub use zone::{Action, Command, Zone};

/// The size of one line of numbers, including its terminating zero.
pub(crate) const RECORD_SIZE: usize = reader::LINE;

/// Text followed by its tilde and newline, with room for a carriage return and a zero.
pub(crate) const ROOM_TEXT: usize = reader::TEXT - 4;

pub(crate) use reader::{is_space, number, without_space};

use reader::{Findings, Reader};

/// Only the normal startup assigns compiled procedures. Both kinds of startup
/// load the programs written for rooms, zones, items and monsters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Specials {
    #[default]
    Assigned,
    Suppressed,
}

impl Specials {
    /// Shops are read as part of assigning the keepers.
    pub fn reads(self, name: &str) -> bool {
        self == Self::Assigned || name != SHOPS
    }
}

/// The files of a world, by their name below its directory, with a `/` between the parts.
#[derive(Clone, Debug, Default)]
pub struct Files {
    by_name: BTreeMap<String, Vec<u8>>,
    specials: Specials,
}

const ROOMS: &str = "tinyworld.wld";
const ZONES: &str = "tinyworld.zon";
const MONSTERS: &str = "tinyworld.mob";
const ITEMS: &str = "tinyworld.obj";
const SHOPS: &str = "tinyworld.shp";

/// Below the folder of the world, only these and what is in them have files that are wanted.
const FOLDERS: [&str; 2] = ["mobprogs", "progs"];

impl Files {
    pub fn for_game(specials: Specials) -> Self {
        Self {
            specials,
            ..Self::default()
        }
    }

    pub fn insert(&mut self, name: impl Into<String>, bytes: Vec<u8>) {
        self.by_name.insert(name.into(), bytes);
    }

    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.by_name.get(name).map(Vec::as_slice)
    }

    fn entry(&self, name: &str) -> Option<(&str, &[u8])> {
        let (name, bytes) = self.by_name.get_key_value(name)?;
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
        let of_texts = deed::FILES.contains(&name) || writing::FILES.contains(&name);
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
    pub specials: Specials,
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

    /// The limits in the zone commands, including repeated numbers and those nobody can find.
    pub(super) fn limits(&self) -> impl Iterator<Item = (Target, i32)> {
        let commands = self.zones.iter().flat_map(|zone| &zone.commands);
        commands.filter_map(|command| command.action.limits())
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
        specials: files.specials,
        shops: match files.specials {
            Specials::Assigned => shop::load(files, SHOPS, &mut findings)?,
            Specials::Suppressed => Vec::new(),
        },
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
