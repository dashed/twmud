//! The game server of Thieves' World: `game`, with the files, the sockets and the clock that it does
//! without.
//!
//! One thread owns the world and does everything, pulse after pulse, as in the C++ server.
//!
//! | Module | What it is |
//! |---|---|
//! | [`options`] | what it is told as it starts |
//! | [`host`] | the time and the connections, as this machine or a test has them |
//! | [`files`] | the folder `lib` |
//! | [`server`] | the loop: what comes from the connections, what the world does, what goes back |
//! | [`game`](mod@game) | the world and all that moves it, and what sessions ask of it |
//! | [`play`] | the game as its parts see it: the one type that has all their traits |
//! | [`programs`] | what programs of monsters, items, rooms and zones ask of the game |
//! | [`acting`] | one line of one character |
//! | [`handlers`] | which function does a command |
//! | [`specials`] | keepers, the bank, boards, and what else is compiled in for a kind of monster or item, or for a room |
//! | [`crash`] | everybody is saved when something is broken |
//! | [`missing`] | what is not ported yet, and how often somebody wanted it |

// They panic when nobody can write there, such as to a full disk: see `Game::log`.
#![deny(clippy::print_stderr, clippy::print_stdout)]

pub mod acting;
pub mod crash;
mod dying;
mod fighting;
pub mod files;
pub mod game;
pub mod handlers;
pub mod host;
pub mod missing;
pub mod options;
pub mod play;
pub mod programs;
pub mod server;
pub mod specials;
mod telnet;
pub mod texts;
