//! What `tw` and the game server in Rust both need of the operating system, so that there is one of
//! each: how a save takes the place of the last one ([`install`]), signals ([`signals`]), the
//! `crypt` with which the game keeps passwords ([`crypt`]), and how a time is written ([`ctime`]).

pub mod install;
pub mod signals;

mod clock;
mod password;

pub use clock::ctime;
pub use password::crypt;
