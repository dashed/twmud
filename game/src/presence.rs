//! How a player comes from the menu into the game and leaves it again: `enter_game` in
//! interpreter.c, `do_quit` and `do_save` in act.other.c, and what `close_socket` in comm.c does
//! with a body whose player is gone.
//!
//! [`crate::session`] says who controls which body, and [`crate::player`] brings a save into the
//! world and writes it down. This is what lies between the two: what it costs, what everybody
//! reads, and the order in which it happens.
//!
//! Not here yet: that a god can have the arena open, which everybody is told who comes.

use rules::position::Position;

use crate::calendar::UnixTime;
use crate::fight;
use crate::following;
use crate::gods::snoop;
use crate::looking::{self, Eyes};
use crate::movement::{self, come_into};
use crate::player::{self, Adjustment, Departed, Saved, ToWrite};
use crate::recovery;
use crate::save::Writable;
use crate::session::{self, Account, Arrival, Name, Standing};
use crate::sight;
use crate::telling::{Act, Attention, Making, Telling, To};
use crate::world::code::Coded;
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, Kind, RoomId};
use crate::world::number::{ItemNumber, RoomNumber};
use crate::world::trust;

pub mod rent;
mod start;
pub mod temple;

/// Whoever can write down what a player has.
pub trait Saves {
    /// The player who acts with this body is saved, and nobody reads of it: `do_save` without a command.
    /// Nothing happens if there is none, or if the body is one that waits for its player.
    fn saves(&mut self, who: CharacterId);
}

/// What this needs besides walking and looking around.
pub trait Scene: movement::Scene + Eyes + Making {
    /// This takes the place of their last save, for good. If it cannot, that one stays: false.
    fn keeps(&mut self, save: ToWrite) -> bool;
    /// Somebody comes in whom no connection controls yet. They read from now on.
    fn begins_to_read(&mut self, who: CharacterId);
    /// They have left the world, and whoever controls them is at the menu.
    fn has_left(&mut self, account: Account);
    /// What `find` says of them from now on.
    fn is_now(&mut self, player: &Name, standing: Standing);
    /// What they write on is gone: `stop_writing`.
    fn stops_writing(&mut self, who: CharacterId);
    /// A new thing of this kind comes to them.
    fn gets(&mut self, who: CharacterId, item: ItemNumber);

    // The rest of the game.

    /// Whether they sell or have bid in the auction that goes on.
    fn is_in_the_auction(&self, who: CharacterId) -> bool;
    /// Their link is gone, and so are they from the auction: `leave_auction`.
    fn leaves_the_auction(&mut self, who: CharacterId);
    /// They are told how many things wait for them: `do_mail_check`.
    fn asks_for_mail(&mut self, who: CharacterId);
    /// A god reads what others have left for them: `list_pages`.
    fn reads_messages(&mut self, who: CharacterId);
    /// They give up with wounds that they die of: `die`.
    fn dies(&mut self, who: CharacterId);
}

const WELCOME: &str = "\n\rEnjoy The Thieves World. Have fun... but watch your back!\n\r\n\r";
/// `AUTO_RENT`: they were saved in the game, and not in an inn.
const IN_THE_GAME: i32 = -2;
/// Where the bodies of those wait who are in another one. Nobody is saved there.
const STORE: RoomNumber = RoomNumber(3);

/// Somebody at the menu wants to play.
pub struct Coming<'a> {
    /// Their right to come in, once.
    pub arrival: Arrival,
    pub save: Writable,
    /// Where they come in. Nothing if there is no room for them.
    pub room: Option<RoomId>,
    /// See [`Entry::from`](session::Entry).
    pub from: session::Room,
    pub host: &'a [u8],
    pub sees_colors: bool,
}

/// They are in the world now, and have read all that whoever comes in reads. It says what of their
/// save is not as it was.
pub fn comes(game: &mut impl Scene, coming: Coming<'_>) -> (CharacterId, Vec<Adjustment>) {
    let Coming {
        arrival,
        mut save,
        room,
        from,
        host,
        sees_colors,
    } = coming;
    let name = arrival.body().as_bytes().to_vec();
    game.log(&[b"Loading ", &name[..], b"'s equipment"].concat());
    let now = game.now();
    let bill = rent::charge(&mut save, from, now);
    for line in &bill.log {
        game.log(line.as_bytes());
    }
    let left = UnixTime(save.save().character.times.logon.into());
    save.is_back();

    let (world, random) = game.parts();
    let entered = player::enter(world, arrival, save, random);
    let who = entered.who;
    if let Some(mut effects) = world.effects_mut(who) {
        effects.was_away(now.0 - left.0);
    }
    world.plays_from(who, host);
    game.begins_to_read(who);
    game.tell(who, bill.text.as_slice());
    let slept = from.is_one().then_some(RoomNumber(from.0));
    if let Some(slept) = slept.and_then(|room| game.world().find_room(room)) {
        recovery::rests(game, who, slept, (left, now));
    }
    // Whether it can be written now changes nothing: they play, and the next save has it, too.
    let _ = keep(game, who, IN_THE_GAME);
    game.tell(who, WELCOME);

    if let Some(room) = room {
        // Whoever cannot come in there is put into the temple with their first command.
        let _ = come_into(game, who, room);
    }
    game.world_mut().has_checked_out(who);
    let act = Act::new("$n has entered the game.", who).hidden();
    game.act(&act, To::Room);
    let is = game.world().character(who);
    if is.is_some_and(|is| is.life().level() == 0) {
        start::begins(game, who, sees_colors);
    }
    looking::look(game, who, b"");
    game.tell(who, "\n\r");
    if is_god(game, who) {
        game.reads_messages(who);
    }
    game.asks_for_mail(who);
    let dropped = game.world().player_of(who).map(|is| is.account.dropped);
    if let Some(text) = dropped.and_then(warning) {
        game.tell(who, text);
    }
    (who, entered.adjustments)
}

/// Whoever leaves without a room in an inn is told so.
fn warning(dropped: i32) -> Option<&'static str> {
    match dropped {
        1 => Some(
            "You auto-rented after dropping link last session!\n\r\
             Be certian to rent out this time.\n\r",
        ),
        2 => Some(
            "You have auto-rented 2 times in a row!\n\r\
             Next time you will lose items! Please rent now!\n\r",
        ),
        3 => Some(
            "Due to abuse of the auto-rent system, you have\n\r\
             lost items from your character. Rent next time.\n\r",
        ),
        _ => None,
    }
}

fn is_god(game: &impl Scene, who: CharacterId) -> bool {
    let is = game.world().character(who);
    is.is_some_and(|is| sight::is_immortal(is, &game.world().rank(who)))
}

/// They are saved as they are, to be found in this room the next time. Whether that is in their file now.
fn keep(game: &mut impl Scene, who: CharacterId, room: i32) -> Option<Account> {
    let now = game.now();
    let world = game.world_mut();
    world.is_asked_for(who, 0);
    let Saved { save, .. } = player::save(world, who, room, now.0).ok()?;
    let account = player::account(save.save());
    game.keeps(save).then_some(account)
}

/// The same for whoever leaves the game right after it, as the dead do. What the menu has of them
/// then, or None if they have to stay.
pub fn is_kept(game: &mut impl Scene, who: CharacterId) -> Option<Account> {
    keep(game, who, IN_THE_GAME)
}

/// Somebody types `save`, or the server saves them by itself and says nothing: `do_save`.
pub fn saves(game: &mut impl Scene, who: CharacterId, says: bool) {
    let world = game.world();
    let stored = world.room_of(who).and_then(|room| world.room(room));
    let is_stored = stored.is_some_and(|room| room.number() == STORE);
    if !world.has_what_a_player_owns(who) || is_stored {
        return;
    }
    if says {
        game.tell(who, "Saving.\n\r");
    }
    if keep(game, who, IN_THE_GAME).is_none() && says {
        game.tell(who, "!!!SAVE FAILED!!!\n\r");
    }
}

/// Where they are, somebody writes down what they have, such as a bank: `SaveChar` with their room.
/// Whoever cannot leave the game as they should comes back there.
pub fn saves_here(game: &mut impl Scene, who: CharacterId) {
    let world = game.world();
    let room = world.room_of(who).and_then(|room| world.room(room));
    if let Some(room) = room.and_then(|room| i32::try_from(room.number().0).ok()) {
        let _ = keep(game, who, room);
    }
}

/// Somebody types `quit`: `do_quit`. They leave with all that they own, or read why not.
pub fn quits(game: &mut impl Scene, who: CharacterId) {
    let world = game.world();
    let (Some(is), Some(flags)) = (world.character(who), world.flags_of(who)) else {
        return;
    };
    let is_player = is.kind() == Kind::Player;
    let is_charmed = flags.affected.has(AffectFlags::CHARM);
    if !is_player || is_charmed || game.attention(who) == Attention::Away {
        return;
    }
    let position = is.life().position();
    if position == Position::Fighting.into() {
        return game.tell(who, "No way! You are fighting.\n\r");
    }
    if position.number() < Coded::from(Position::Stunned).number() {
        game.tell(who, "You die before your time!\n\r");
        return game.dies(who);
    }
    if game.is_in_the_auction(who) {
        let text = "Wait till you have sold/bought the item on auction.\n\r";
        return game.tell(who, text);
    }
    let act = Act::new("Goodbye, friend.. Come back soon!", who);
    game.act(&act, To::Actor);
    let act = Act::new("$n has left the game.", who).hidden();
    game.act(&act, To::Room);
    if is_kept(game, who).is_none() {
        return game.tell(who, "!!! SAVE FAILED !!!\n\r");
    }
    leaves(game, who);
}

/// Out of the world, once their save is in their file: `UpdateCharFull` and `extract_char`. What `find`
/// says of the dead stays as it was.
fn leaves(game: &mut impl Scene, who: CharacterId) {
    following::part(game, who);
    game.stops_writing(who);
    snoop::is_gone(game, who);
    let now = game.now();
    // Nothing has changed since it was written, so what comes now is in the file already.
    if let Ok(gone) = player::leave(game.world_mut(), who, IN_THE_GAME, now.0) {
        // Who followed or rode them has read so already.
        let Departed {
            saved, attackers, ..
        } = gone;
        fight::stop_all(game, attackers);
        let save = saved.save.save();
        let account = player::account(save);
        game.is_now(&account.name, player::standing(save));
        game.has_left(account);
    }
}

/// Why nobody controls a body any more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// The connection is gone.
    Link,
    /// Somebody else controls it from the next moment on.
    TakenOver,
}

/// The body stays where it is, and is saved: `close_socket`. A god in another shape is no god here, nor
/// in [`is_back`].
pub fn loses_the_link(game: &mut impl Scene, who: CharacterId, why: Lost) {
    if why == Lost::TakenOver {
        let text = "$n suddenly keels over in pain, surrounded by a white aura...\r\n\
                    $n's body has been taken over by a new spirit!";
        game.act(&Act::new(text, who).hidden(), To::Room);
    }
    snoop::is_gone(game, who);
    game.leaves_the_auction(who);
    saves(game, who, false);
    if why == Lost::Link {
        let act = Act::new("$n has lost $s link.", who).hidden();
        game.act(&act, To::Room);
        let name = game.world().name_of(game.world().who_is(who));
        let text = [b"Closing link to: ", name.unwrap_or_default(), b"."].concat();
        game.log(&text);
    }
    game.stops_writing(who);
    following::part(game, who);
    // Nobody below a great god sees them without a link.
    let own = trust_of(game, who);
    let below = if i32::from(own) >= trust::GREAT_GOD {
        own
    } else {
        1
    };
    game.world_mut().hides_below(who, below);
}

/// That of this body, which is 0 in another shape.
fn trust_of(game: &impl Scene, who: CharacterId) -> i8 {
    let player = game.world().character(who).and_then(|is| is.player());
    player.map_or(0, |player| player.rank.trust)
}

/// Somebody controls a body again that has waited for them. They read in [`Attention::Reads`] by
/// now. From where they played before, for them to read.
pub fn is_back(game: &mut impl Scene, who: CharacterId, host: &[u8]) -> Option<Vec<u8>> {
    let is_god = is_god(game, who);
    if !is_god {
        game.world_mut().hides_below(who, 0);
    }
    // Whoever has more power than a lord comes back without a word to the others.
    if i32::from(trust_of(game, who)) <= trust::LORD {
        let act = Act::new("$n has reconnected.", who).hidden();
        game.act(&act, To::Room);
    }
    if is_god {
        game.reads_messages(who);
    }
    let before = game.world().player_of(who)?.account.host.0.clone();
    game.world_mut().plays_from(who, host);
    Some(before.as_bytes().to_vec()).filter(|host| !host.is_empty())
}
