//! A meteor takes a player out of the game for good: `do_zap` in act.wizard.c.

use super::admission::Doorkeeping;
use super::whom::{Meteor, right, trust_of_player};
use crate::channels::log::all_gods_read;
use crate::commands::first_that_counts;
use crate::fight::{self, Dying, cries};
use crate::find::{self, People, Wanted};
use crate::leaving::{self, Leaver};
use crate::newcomers::{self, Finish};
use crate::program::deeds;
use crate::telling::{Audience, Line, Telling};
use crate::world::live::{Character, CharacterId, Place};
use crate::world::number::ItemNumber;

const CRATER: ItemNumber = ItemNumber(28_007);

const FALLS: &str = "  You see a tiny dot in the sky ...\n\r\
                     After a moment you realise its a large\n\r \
                     blazing rock falling out of the sky! \n\r";

/// `meteor NAME`. All who play read of it, whatever they do. They are where their shape is, if they have
/// one. A monster that they have borrowed stays, and it is their own body that goes.
pub fn meteor(
    game: &mut (impl Doorkeeping + Dying + deeds::Scene),
    who: CharacterId,
    argument: &[u8],
) {
    let (name, _) = first_that_counts(argument);
    let found = match name.is_empty() {
        true => None,
        false => find::person(game, who, Wanted::read(&name), People::World),
    };
    let Some(other) = found else {
        return game.tell(who, "Who?\n\r");
    };
    let world = game.world();
    let Ok(right) = right::<Meteor>(world, who, other) else {
        let name = world.name_of(world.who_is(who)).unwrap_or_default();
        let text = [name, b" tried to delete you.\n\r"].concat();
        game.tell(who, "ow fishy fish fish!\n\r");
        return game.tell(other, &text);
    };
    let own = world.who_is(right.to());
    let login = world.character(own).and_then(Character::login);
    let is_a_players = |is: &Character| is.is_player();
    let (Some(login), true) = (
        login.map(|login| login.name().clone()),
        world.character(right.to()).is_some_and(is_a_players),
    ) else {
        return game.tell(who, "this command kills and deletes a PLAYER!\n\r");
    };
    let victim = world.has_theirs(own);
    let room = world.room_of(victim);
    let feeling = [
        b"You get the feeling you won't be seeing ",
        world.name_of(own).unwrap_or_default(),
        b" again.\n\r",
    ]
    .concat();

    game.tell_all(Line::Colored(FALLS.as_bytes()), Audience::EvenWriters);
    if let Some(room) = room
        && newcomers::item_or_log(game, CRATER, Place::Room(room), Finish::Varied).is_err()
    {
        all_gods_read(game, "couldnt created crater object???");
    }
    if game.world().opponent(victim).is_some() {
        fight::stop(game, victim);
    }
    cries(game, victim);
    // That saves them, so it comes before their file goes.
    let trust = trust_of_player(game.world(), victim);
    let acts_in = game.world().body_of(own);
    game.turns_out(acts_in, b"");
    let gone = game.deletes(&login, trust, |game, gone| {
        // They were there a line ago, and it is their file.
        let _ = leaving::leaves(game, Leaver::Deleted(victim, gone));
        let end = "You hear an huge explosion and a faint splat!\n\r";
        game.tell_all(Line::Colored(end.as_bytes()), Audience::EvenWriters);
        game.tell_all(Line::Colored(&feeling), Audience::EvenWriters);
    });
    if !gone {
        game.tell(who, "They are still there. The log says why.\n\r");
    }
}
