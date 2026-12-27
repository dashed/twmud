//! Since when somebody has not been in the game. Players may ask as well.

use crate::calendar::{Dates, UnixTime};
use crate::commands::first_that_counts;
use crate::find::unseen::{self, real_names};
use crate::save::{Character, LongText, Private};
use crate::session::Name;
use crate::telling::Telling;
use crate::world::live::CharacterId;
use crate::world::trust::{LORD, Trust};

/// What laston and page use of a saved player. Only laston may give out the address.
#[derive(Debug)]
pub struct Visit {
    pub(super) trust: Trust,
    name: LongText,
    when: UnixTime,
    host: Private,
}

impl Visit {
    /// The name used by the game can differ from the one inside an old file.
    pub fn named(is: &Character, name: &LongText) -> Visit {
        Visit {
            trust: Trust::from_number(is.trust),
            name: name.clone(),
            when: UnixTime(is.times.logon.into()),
            host: is.host.clone(),
        }
    }
}

/// A character read from a save, without loading their equipment.
pub trait Records {
    fn visit(&mut self, who: &Name) -> Option<Visit>;
}

enum News<'a> {
    Private,
    Playing,
    Away(UnixTime, Option<&'a [u8]>),
}

/// A god trusted more than whoever asks has the same privacy in and out of the game.
fn news(asks: Trust, theirs: Trust, last: Option<(UnixTime, &[u8])>) -> News<'_> {
    if theirs.is_god() && theirs > asks {
        return News::Private;
    }
    match last {
        None => News::Playing,
        Some((time, host)) => News::Away(time, (asks >= LORD).then_some(host)),
    }
}

/// Somebody types `laston` and this behind it. The trust of the body counts, even in a shape.
pub fn laston(game: &mut (impl Telling + Dates + Records), who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "I'm sorry, but I don't have ESP.\n\r");
    }
    let world = game.world();
    let asks = world.rank(who).trust;
    let saved;
    let (name, theirs, last) = if let Some(player) = unseen::player(world, &name) {
        (real_names(world, player), world.rank(player).trust, None)
    } else {
        let Some(visit) = Name::typed(&name).and_then(|name| game.visit(&name)) else {
            return game.tell(who, "\n\rAre you sure you know this person?\n\r");
        };
        saved = visit;
        let last = (saved.when, saved.host.0.as_bytes());
        (saved.name.as_bytes(), saved.trust, Some(last))
    };
    match news(asks, theirs, last) {
        News::Private => game.tell(
            who,
            "\n\rHe deserves a little privacy now and again don't you think?\n\r",
        ),
        News::Playing => {
            let start = b"You have a feeling that you might have seen ";
            let text = [&start[..], name, b" recently.\n\r"].concat();
            game.tell(who, &text);
        }
        News::Away(time, host) => {
            let when = game.ctime(time);
            let text = [name, b" was last seen ", &when, b".\n\r"].concat();
            game.tell(who, &text);
            if let Some(host) = host {
                let host = if host.is_empty() { b"(null)" } else { host };
                let text = [b"  and was logged in from ", host, b".\n\r"].concat();
                game.tell(who, &text);
            }
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn only_a_lord_can_learn_the_host_of_somebody_away() {
        let (ours, theirs): (i8, i8) = kani::any();
        let away: bool = kani::any();
        let time = UnixTime(kani::any());
        let host = [kani::any::<u8>()];
        let last = away.then_some((time, &host[..]));
        let answer = news(Trust::from_number(ours), Trust::from_number(theirs), last);
        let hidden = theirs != 0 && ours < theirs;
        kani::cover!(away && ours == 8 && theirs == ours);
        kani::cover!(!away && !hidden);
        kani::cover!(!away && hidden);
        kani::cover!(away && hidden && ours >= 8);
        match answer {
            News::Private => assert!(hidden),
            News::Playing => assert!(!hidden && !away),
            News::Away(when, address) => {
                assert!(!hidden && away && when == time);
                assert!(address.is_some() == (ours >= 8));
                if let Some(bytes) = address {
                    assert!(bytes.len() == 1 && bytes[0] == host[0]);
                }
            }
        }
    }
}
