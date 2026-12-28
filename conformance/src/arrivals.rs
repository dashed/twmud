//! Players in a Rust test that needs no connection to the C++ game.

use game::session::{Addresses, Arrival, Door, Name, Newcomers, Password, Sessions};
use game::world::live::Login;

/// For a test that has a player's body in the world. There is no way to it but the sessions: here
/// it is the one of a god who types `load player`.
pub fn arrival(name: &[u8]) -> Arrival {
    alone(name).1
}

/// Only this body is in the world, and nobody controls it.
pub fn alone(name: &[u8]) -> (Sessions, Arrival) {
    let door = Door {
        locked: false,
        lawful: false,
        newcomers: Newcomers::Welcome,
        nobody_yet: false,
        passwords: true,
    };
    let mut sessions = Sessions::new(door, Vec::new(), Addresses::default());
    let arrival = sessions.load(Name::saved(name.to_vec()));
    (sessions, arrival.expect("nobody is there"))
}

/// Somebody who has no save.
pub fn login(name: impl AsRef<[u8]>) -> Login {
    let name = name.as_ref();
    Login::new(arrival(name), Password::Missing)
}
