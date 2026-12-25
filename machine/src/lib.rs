//! What `tw` and the game server in Rust both need of the operating system, so that there is one of
//! each: how a save takes the place of the last one ([`install`]), signals ([`signals`]), and the
//! `crypt` with which the game keeps passwords ([`crypt`]).

pub mod install;
pub mod signals;

mod password;

pub use password::crypt;
