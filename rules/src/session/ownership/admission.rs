//! A login authorizes one connection to enter as the character it proved.
//! Keep the name as it was at admission. The account or seat at use may come
//! from another read. A different spelling is fine, a different body is not.

use super::{Links, Permit};
use crate::session::{may_load, name_is_enough, same_password};

/// Login confers one grant. Hand it to a reconnect or a new entry. Even a failed
/// attempt spends the grant, and releasing the seat does not give it back.
///
/// ```compile_fail,E0382
/// use rules::session::ownership::{Links, admission::Grant};
/// fn reuse(links: &mut Links<u64>, login: Grant<u64>) {
///     let _ = links.reserve(1, login, 77);
///     links.release(1);
///     let _ = links.enter(1, login, 77, false, false);
/// }
/// ```
///
/// Nor can a caller keep a copy before choosing how to enter.
///
/// ```compile_fail,E0277
/// use rules::session::ownership::admission::Grant;
/// fn duplicate(login: &Grant<u64>) -> Grant<u64> {
///     Grant::clone(login)
/// }
/// ```
#[derive(Debug)]
pub struct Grant<N> {
    connection: u64,
    confirmed: N,
}

impl<N> Grant<N> {
    pub fn password(id: u64, who: N, kept: &[u8], made: &[u8]) -> Option<Self> {
        if same_password(kept, made) {
            Some(Self {
                connection: id,
                confirmed: who,
            })
        } else {
            None
        }
    }

    pub fn by_name(
        id: u64,
        who: N,
        passwords: bool,
        has_password: bool,
        used: bool,
    ) -> Option<Self> {
        if name_is_enough(passwords, has_password, used) {
            Some(Self {
                connection: id,
                confirmed: who,
            })
        } else {
            None
        }
    }

    /// The policies for the first character, an open door and explicit approval.
    pub fn newcomer(id: u64, who: N, first: bool, open: bool, approved: bool) -> Option<Self> {
        if first || open || approved {
            Some(Self {
                connection: id,
                confirmed: who,
            })
        } else {
            None
        }
    }

    pub fn confirmed(&self) -> &N {
        &self.confirmed
    }
}

impl<N: Eq> Links<N> {
    /// Quit, death or rent. Only the player who held a seat can go on as its owner.
    pub fn to_menu(&mut self, id: u64) -> Option<Grant<N>> {
        match self.release(id) {
            Some(confirmed) => Some(Grant {
                connection: id,
                confirmed,
            }),
            None => None,
        }
    }

    /// Claim the seat before the world can run any callbacks. The session becomes visible
    /// after a successful callback. A failed entry releases the reservation.
    pub fn reserve(&mut self, id: u64, grant: Grant<N>, body: N) -> Result<(), N> {
        if grant.connection == id && grant.confirmed == body {
            self.attach(id, body)
        } else {
            Err(body)
        }
    }
}

impl<N: Eq + Clone> Links<N> {
    /// A reconnect uses reserve alone. Only a new entry also needs a right to create
    /// the body. The caller observes the menu and adrift seats in the same turn.
    pub fn enter(
        &mut self,
        id: u64,
        grant: Grant<N>,
        body: N,
        adrift: bool,
        at_menu: bool,
    ) -> Option<Permit<N>> {
        match may_load(adrift, at_menu) {
            Err(_) => None,
            Ok(()) => {
                let (body, permit) = Permit::issue(body);
                match self.reserve(id, grant, body) {
                    Ok(()) => Some(permit),
                    Err(_) => None,
                }
            }
        }
    }
}
