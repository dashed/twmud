//! The brief check before the game waits for each pulse. The visitor
//! is never one of the game connections.

use game::calendar::UnixTime;
use game::channels::log::all_gods_read;
use game::session::Hostname;
use game::telling::Telling;
use game::who::startup::{self, Arrival, Listener};

use super::{Host, Moment, NameReply};

/// Only the startup check can ask for or close this listener.
pub struct Pass(());

/// The visitor can only receive the reply. Dropping it ends the visit.
pub trait Visitor {
    fn send(&mut self, bytes: &[u8]);
}

impl Visitor for std::convert::Infallible {
    fn send(&mut self, _: &[u8]) {
        match *self {}
    }
}

pub struct Check<L> {
    listener: Listener<L>,
    waiting: Option<(L, Hostname<NameReply>, startup::Totals)>,
}

impl<L: Visitor> Check<L> {
    pub fn opened() -> Self {
        Self {
            listener: Listener::opened(),
            waiting: None,
        }
    }

    pub(crate) fn when_closed<T>(&self) -> Option<Check<T>> {
        if self.waiting.is_some() {
            return None;
        }
        Some(Check {
            listener: self.listener.when_closed()?,
            waiting: None,
        })
    }

    /// The hostname policy belongs to these sessions. The default is
    /// numeric and a requested name never holds up a game pulse.
    pub fn before_wait<H: Host<Visitor = L>, G: Telling>(
        &mut self,
        now: UnixTime,
        host: &mut H,
        game: &mut G,
        name: impl FnOnce(&G, Vec<u8>, &mut H) -> Hostname<NameReply>,
    ) {
        let closes = self.listener.advance(now, || {
            let (mut line, from, totals) = match self.waiting.take() {
                Some(waiting) => waiting,
                None => match host.accept_who(Pass(())) {
                    Ok(None) => return Arrival::Empty,
                    Err(_) => return Arrival::Again,
                    Ok(Some((line, address))) => {
                        (line, name(game, address, host), startup::totals(game))
                    }
                },
            };
            let address = match from.take(NameReply::poll) {
                Ok(address) => address,
                Err(pending) => {
                    self.waiting = Some((line, pending, totals));
                    return Arrival::Again;
                }
            };
            startup::serve(game, totals, &address, |text| {
                host.observes(Moment::Shown(text));
                line.send(text);
            });
            Arrival::Served(line)
        });
        if closes {
            close(host, game);
        }
    }

    pub fn finish(&mut self, host: &mut impl Host<Visitor = L>, game: &mut impl Telling) {
        if self.listener.finish() {
            self.waiting = None;
            close(host, game);
        }
    }
}

fn close(host: &mut impl Host, game: &mut impl Telling) {
    host.close_who(Pass(()));
    all_gods_read(game, startup::CLOSED);
}
