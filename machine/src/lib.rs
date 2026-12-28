//! What `tw` and the game server in Rust both need of the operating system, so that there is one of
//! each: how a save takes the place of the last one ([`install`]), signals ([`signals`]), the
//! `crypt` with which the game keeps passwords ([`crypt`]), how a time is written ([`ctime`]), and how long the
//! processor has worked ([`worked`]). [`Resolver`] asks for a host name in its own thread.

pub mod install;
pub mod recording;
pub mod signals;

mod clock;
mod password;
mod resolver;

pub use clock::{ctime, local_date, weekday_hour, worked};
pub use password::crypt;
pub use resolver::Resolver;
