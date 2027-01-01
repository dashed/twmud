//! The rules of the game that everything else rests on.
//!
//! There are two kinds. A **rule on values**, such as [`position`], is ported from the C++ server:
//! it gets all that it depends on, and answers with a value. The server has it decide when it is
//! built with `tw build --rules rust`, through `bridge/`, and by itself still uses its own. It must
//! answer as the C++ function that it names does, which the tests in `conformance/` check by
//! calling both, and by playing on both servers. [`abilities`] is only for the server in Rust, and
//! compared by calling both.
//!
//! A **core** owns something that must never be wrong: [`table`], [`handles`], [`within`],
//! [`things`], [`gold`], [`effects`] and [`timers`]. Its fields are private, so nothing goes around it. `game`
//! gives it types and whatever is convenient, and has no second copy.
//!
//! What is here is proved for every input: with Kani where it is about a few numbers, and in Lean
//! where there is no largest size (`proofs/`). So it is plain Rust, which the tools can read: no
//! closures of its own, no iterators, no unsafe code.

#![no_std]
#![forbid(unsafe_code)]
// `Option::map` needs a closure.
#![allow(clippy::manual_map)]

extern crate alloc;

pub mod abilities;
pub mod aims;
pub mod auction;
pub mod blows;
pub mod effects;
pub mod experience;
pub mod flags;
pub mod gold;
pub mod handles;
pub mod install;
pub mod life;
pub mod merit;
pub mod morals;
pub mod name;
pub mod phrase;
pub mod position;
pub mod progress;
pub mod recovery;
pub mod rename;
pub mod session;
pub mod table;
pub mod things;
pub mod timers;
pub mod votes;
pub mod web;
pub mod within;
pub mod zones;
