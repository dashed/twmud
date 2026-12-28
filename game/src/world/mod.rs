//! The world: what its files say, in [`template`], and what is in the game now, in [`live`].
//! [`making`] makes the second from the first.

pub mod code;
pub mod flags;
pub mod known;
pub mod live;
pub mod making;
pub mod number;
#[cfg(kani)]
mod proofs;
pub mod template;
pub mod text;
pub mod trust;
pub(crate) mod variables;
