//! Since when somebody has not been in the game: `do_laston` in act.info.c. Players may ask as well.

use super::whom::trust;
use crate::calendar::Dates;
use crate::commands::first_that_counts;
use crate::find::unseen::{self, real_names};
use crate::player::standing;
use crate::save::Writable;
use crate::session::Name;
use crate::telling::Telling;
use crate::world::live::CharacterId;
use crate::world::trust::{LORD, Trust};

/// Whoever can look into the saves of those who are not in the game.
pub trait Records {
    /// What is in their file. None if there is none that can be read.
    fn save_of(&mut self, who: &Name) -> Option<Writable>;
}

/// Somebody types `laston` and this behind it.
pub fn laston(game: &mut (impl Telling + Dates + Records), who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "I'm sorry, but I don't have ESP.\n\r");
    }
    let world = game.world();
    let asks = trust(world, who);
    let is_above = |theirs: Trust| theirs.is_god() && i32::from(theirs.number()) > asks;
    const PRIVATE: &str =
        "\n\rHe deserves a little privacy now and again don't you think?\n\r";
    if let Some(player) = unseen::player(world, &name) {
        if is_above(world.rank(player).trust) {
            return game.tell(who, PRIVATE);
        }
        let name = real_names(world, player);
        let text = [b"You have a feeling that you might have seen ", name, b" recently.\n\r"];
        let text = text.concat();
        return game.tell(who, &text);
    }
    let Some(save) = Name::typed(&name).and_then(|name| game.save_of(&name)) else {
        return game.tell(who, "\n\rAre you sure you know this person?\n\r");
    };
    let is = &save.save().character;
    if is_above(Trust::from_number(is.trust)) {
        return game.tell(who, PRIVATE);
    }
    let was = standing(save.save());
    let last_on = was.last_on.map(|time| game.ctime(time)).unwrap_or_default();
    let name = is.names.name.as_bytes();
    game.tell(who, &[name, b" was last seen ", &last_on, b".\n\r"].concat());
    if asks >= LORD {
        game.tell(who, &[b"  and was logged in from ", &was.host[..], b".\n\r"].concat());
    }
}
