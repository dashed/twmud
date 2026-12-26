//! How a god ends the game, at once or in so many minutes: `do_shutdown` and `shutdown_func` in
//! act.wizard.c, as patch 0270 has them.
//!
//! What is to come waits in the [`Heart`], and nobody else keeps it. So whoever takes it back has taken
//! back all of it.

use std::num::NonZeroU32;

use crate::channels::log::{Entry, Gods, Subject, all_gods_read, logs};
use crate::commands::{CommandNumber, first_that_counts, number};
use crate::player::saving::{Saving, save};
use crate::posture::{Posture, takes};
use crate::pulse::Heart;
use crate::pulse::timers::{self, Due};
use crate::random::Random;
use crate::shapes;
use crate::socials::Acting;
use crate::telling::Audience;
use crate::world::live::{CharacterId, Timer, World};
use crate::world::trust::GRUNT;
use rules::position::Position;

/// Whether the server is to start again, which whoever runs it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum End {
    Stops,
    /// `lc_reboot`
    StartsAgain,
}

/// What comes next, when its time has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// All read that so many minutes are left.
    Warns(NonZeroU32),
    /// Everybody is made to go home, and is saved.
    Farewell,
    Ends,
}

/// Whoever can end the game.
pub trait Ending: Acting + Saving {
    fn heart(&mut self) -> &mut Heart<Timer>;
    /// The pulse that it is now is the last one. If two gods have it so, the server starts again if one of
    /// them wants that.
    fn ends(&mut self, how: End);
}

/// A god types `shutdown` and this behind it.
pub fn shutdown(game: &mut impl Ending, who: CharacterId, argument: &[u8]) {
    let is = game.world().character(who);
    // In another shape a god is a monster, and ends nothing.
    let Some(is) = is.filter(|is| is.player().is_some()) else {
        return;
    };
    let name = is.about().short_description.as_bytes().to_vec();
    let (word, behind) = first_that_counts(argument);
    match &word[..] {
        b"" => now(game, "Shutdown", &name, End::Stops),
        b"reboot" => now(game, "Reboot", &name, End::StartsAgain),
        b"timed" => timed(game, who, &name, behind),
        b"cancel" => cancel(game, who, &name),
        _ => game.tell(who, "Go shut down someone your own size.\n\r"),
    }
}

fn now(game: &mut impl Ending, what: &str, name: &[u8], how: End) {
    let text = [what.as_bytes(), b" by ", name, b"."].concat();
    all_gods_read(game, &text);
    let text = [&text[..], b"\n\r"].concat();
    game.tell_all(text.as_slice(), Audience::EvenWriters);
    game.ends(how);
}

/// `shutdown timed` says when it ends, and with minutes behind it the time runs from now on.
fn timed(game: &mut impl Ending, who: CharacterId, name: &[u8], argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    let waits = waiting(game.heart());
    if word.is_empty() {
        let Some((timer, next)) = waits else {
            return game.tell(who, "No shutdown is scheduled.\n\r");
        };
        let left = minutes_left(timer.due(), next, game);
        let text = format!("Shutdown will occur in {left:.1} minutes.\n\r");
        return game.tell(who, text.as_bytes());
    }
    let minutes = number(&word).and_then(|minutes| u32::try_from(minutes).ok());
    let Some(minutes) = minutes.and_then(NonZeroU32::new) else {
        let text = "If you want to shutdown now, just use \"shutdown\".\n\r";
        return game.tell(who, text);
    };
    if waits.is_some() {
        let text = "There is already a shutdown scheduled.  Use \"shutdown cancel\"\n\r\
                    before rescheduling.\n\r";
        return game.tell(who, text);
    }
    game.tell(who, "Okay.\n\r");
    let text = format!(" for {minutes} minutes.");
    let text = [b"Automatic shutdown started by ", name, text.as_bytes()].concat();
    is_known(game, who, &text);
    warns(game, minutes);
}

fn cancel(game: &mut impl Ending, who: CharacterId, name: &[u8]) {
    let heart = game.heart();
    let Some((timer, _)) = waiting(heart) else {
        return game.tell(who, "No shutdown had been scheduled.\n\r");
    };
    heart.cancel(timer);
    game.tell(who, "Okay.\n\r");
    let text = "Automatic shutdown has been canceled.\n\r";
    game.tell_all(text, Audience::Everybody);
    is_known(game, who, &[b"Shutdown canceled by ", name, b"."].concat());
}

/// Gods read what a god has done, but for those who may not see that god.
fn is_known(game: &mut impl Ending, who: CharacterId, text: &[u8]) {
    let hidden = game.world().unseen_below(who).into();
    let entry = Entry::new(Subject::Errors, Gods::From(GRUNT.max(hidden)), text);
    logs(game, entry);
}

fn waiting(heart: &Heart<Timer>) -> Option<(timers::Timer, Next)> {
    heart
        .timers()
        .waiting()
        .find_map(|(timer, what)| match what {
            Timer::Shutdown(next) => Some((timer, *next)),
            _ => None,
        })
}

/// The minutes are a `float` in C++, and round as one does. The last pulse is no time at all.
fn minutes_left(due: Due, next: Next, game: &mut impl Ending) -> f32 {
    let Due::Time(at) = due else {
        return 0.0;
    };
    let left = match next {
        Next::Warns(minutes) => minutes.get(),
        Next::Farewell | Next::Ends => 0,
    };
    (at.0 - game.heart().now().0) as f32 / 60.0 + left as f32
}

/// The time has come for this.
pub fn is_due(game: &mut impl Ending, next: Next) {
    match next {
        Next::Warns(minutes) => warns(game, minutes),
        Next::Farewell => farewell(game),
        Next::Ends => game.ends(End::StartsAgain),
    }
}

fn warns(game: &mut impl Ending, minutes: NonZeroU32) {
    let s = if minutes.get() == 1 { "" } else { "s" };
    let text = format!("\n\r\x07The game will autoreboot in {minutes} minute{s}.\n\r\n\r");
    game.tell_all(text.as_bytes(), Audience::EvenWriters);
    let (wait, next) = after(minutes);
    game.heart().in_minutes(wait, Timer::Shutdown(next));
}

/// What comes after all have read that so many minutes are left, and in how many.
const fn after(minutes: NonZeroU32) -> (NonZeroU32, Next) {
    let left = match minutes.get() {
        11.. => 10,
        6..=10 => 5,
        2..=5 => 1,
        0 | 1 => 0,
    };
    match (NonZeroU32::new(minutes.get() - left), NonZeroU32::new(left)) {
        (Some(wait), Some(left)) => (wait, Next::Warns(left)),
        _ => (minutes, Next::Farewell),
    }
}

/// Who makes them do something for a last time, what it is, and at whom.
const LAST: [(&str, CommandNumber, &[u8]); 5] = [
    (
        "Seraph has forced you to 'cough'.\n\r",
        CommandNumber(109),
        b"",
    ),
    (
        "Raist has forced you to 'crash'.\n\r",
        CommandNumber(430),
        b"",
    ),
    (
        "Harrier has forced you to 'BONK'.\n\r",
        CommandNumber(94),
        b" self",
    ),
    (
        "Mallune has forced you to 'ROFL'.\n\r",
        CommandNumber(453),
        b"",
    ),
    (
        "Moiraine has forced you to 'violin'.\n\r",
        CommandNumber(468),
        b"",
    ),
];

/// All who play wake up, go back into their own bodies and are saved. The next pulse is the last one.
fn farewell(game: &mut impl Ending) {
    let now = game.heart().now();
    for body in game.playing() {
        let own = game.world().who_is(body);
        if !is_wounded(game.world(), body) {
            game.tell(body, "The demi-lich has forced you to 'wake'.\n\r");
            takes(game, body, Posture::Wake);
            game.tell(body, "Evenita has forced you to 'stand'.\n\r");
            takes(game, body, Posture::Stand);
        }
        let text = "The avatar of Lue Chi Woe has forced you to 'return'.\n\r";
        game.tell(body, text);
        shapes::come_back(game, body, now);
        let body = game.world().body_of(own);
        let text = "The Purple Spotted Snorklewacker has forced you to 'save'.\n\r";
        game.tell(body, text);
        save(game, body, true);
        let last = LAST[game.random().number(0, 4) as usize];
        let (text, command, whom) = last;
        game.tell(body, text);
        game.acts_out(body, command, whom);
    }
    let text = "Rebooting... Thieves World will return in just a moment.\n\r";
    game.tell_all(text, Audience::EvenWriters);
    game.world_mut().waits(1, Next::Ends);
}

/// Whether their wounds hold them down.
fn is_wounded(world: &World, who: CharacterId) -> bool {
    let is = world.character(who);
    let position = is.and_then(|is| is.life().position().known());
    position.is_some_and(|position| position < Position::Sleeping)
}

/// The time that a god has given is what passes, for every number of minutes.
#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn the_waits_add_up() {
        let minutes: NonZeroU32 = kani::any();
        let (wait, next) = after(minutes);
        kani::cover!(next == Next::Farewell, "the last minute");
        kani::cover!(minutes.get() == u32::MAX, "all that somebody can type");
        match next {
            Next::Warns(left) => {
                assert!(wait.get() + left.get() == minutes.get());
                // Nobody waits longer than ten minutes without another warning, but for the first one.
                assert!(left.get() <= 10);
            }
            Next::Farewell => assert!(wait == minutes && minutes.get() == 1),
            Next::Ends => unreachable!(),
        }
    }
}
