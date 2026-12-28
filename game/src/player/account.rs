//! What the login and the lists of the gods know of somebody by their save.

use super::item;
use crate::calendar::UnixTime;
use crate::class::Class;
use crate::rent;
use crate::save::{Item, Save};
use crate::session::{Account, MenuEffects, Name, Password, Reader, Room, Standing};
use crate::world::code::Coded;
use crate::world::flags::PlayerFlags;
use crate::world::live::{Mark, World};

/// The first read in the old game gives a connection its own temporary effects.
/// Entering the world reads the save afresh. Merely returning from play does not.
pub fn at_menu(world: &mut World, save: &Save) -> Account {
    let (effects, _) = crate::effects::saved::of_save(&save.character.effects.0);
    Account {
        menu: MenuEffects::begin(world, effects),
        ..account(save)
    }
}

/// The menu gets this after play. For a first read use [`at_menu`] so that the effects have timers.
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
        protected: is.deletion & Mark::Protect as i16 != 0,
        reader: reader(flags),
        room: Room(is.room.into()),
        home: Room(is.home.into()),
        host: Some(is.host.0.as_bytes().to_vec()).filter(|host| !host.is_empty()),
        description: Some(is.names.description.as_bytes().to_vec()),
        menu: MenuEffects::default(),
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
    standing_with(&save.character, save.items.iter().map(|(.., item)| item))
}

pub(super) fn standing_with<'a>(
    is: &crate::save::Character,
    items: impl Iterator<Item = &'a Item>,
) -> Standing {
    Standing {
        level: level_of(is).into(),
        // What an inn does not keep is in no save.
        things: items
            .filter(|item| rent::counts(item::number(item), Coded::from_number(item.kind)))
            .count() as i64,
        last_on: Some(UnixTime(is.times.logon.into())),
        host: is.host.0.as_bytes().to_vec(),
    }
}

/// `GetMaxLevel`
pub(crate) fn level(save: &Save) -> u8 {
    level_of(&save.character)
}

pub(super) fn level_of(who: &crate::save::Character) -> u8 {
    let levels = &who.levels.now[..Class::ALL.len()];
    levels.iter().copied().max().unwrap_or_default()
}
