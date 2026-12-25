//! What the login and the lists of the gods know of somebody by their save.

use crate::calendar::UnixTime;
use crate::class::Class;
use crate::save::{Item, Save};
use crate::session::{Account, Name, Password, Reader, Room, Standing};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::PlayerFlags;

/// `PROTECT` in structs.h.
const PROTECTED: i16 = 2;

/// The login asks for this when somebody types a name, and the menu has it after they have played.
pub fn account(save: &Save) -> Account {
    let is = &save.character;
    let flags = PlayerFlags(is.flags.into());
    Account {
        name: Name::saved(is.names.name.as_bytes().to_vec()),
        password: Password::saved(is.password.0.as_bytes()),
        trust: is.trust.into(),
        unseen_below: is.invisible.into(),
        level: level(save).into(),
        denied: flags.has(PlayerFlags::DENY),
        protected: is.deletion & PROTECTED != 0,
        reader: reader(flags),
        room: Room(is.room.into()),
        home: Room(is.home.into()),
        host: Some(is.host.0.as_bytes().to_vec()).filter(|host| !host.is_empty()),
        description: Some(is.names.description.as_bytes().to_vec()),
    }
}

/// How somebody reads who has chosen this.
pub fn reader(flags: PlayerFlags) -> Reader {
    Reader {
        colors: flags.has(PlayerFlags::COLOR),
        pages: !flags.has(PlayerFlags::CONTINUOUS),
        compact: flags.has(PlayerFlags::COMPACT),
    }
}

/// What `find` says of them: `UpdateCharFull` in trackchar.c.
pub fn standing(save: &Save) -> Standing {
    let is = &save.character;
    Standing {
        level: level(save).into(),
        things: save.items.iter().filter(|(.., item)| counts(item)).count() as i64,
        last_on: Some(UnixTime(is.times.logon.into())),
        host: is.host.0.as_bytes().to_vec(),
    }
}

/// `GetMaxLevel`
fn level(save: &Save) -> u8 {
    let levels = &save.character.levels.now[..Class::ALL.len()];
    levels.iter().copied().max().unwrap_or_default()
}

/// Whether an inn counts it: `excluded_item` in recept.c. What it does not keep is in no save.
fn counts(item: &Item) -> bool {
    let is_eaten = matches!(
        Coded::<ItemKind>::from_number(item.kind).known(),
        Some(ItemKind::Food | ItemKind::Potion | ItemKind::DrinkContainer | ItemKind::Scroll)
    );
    let is_kept_apart = match item.number {
        22006 | 22051 => true, // The tokens for quests and trivia.
        5230..=5244 => true,
        8716..=8749 => true, // Plants.
        _ => false,
    };
    !is_eaten && !is_kept_apart
}
