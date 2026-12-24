//! What spells, potions, items and races do to a character while they last.
//!
//! So far, what one effect or worn item changes: the flags that it gives ([`change`]) and what it
//! adds to the numbers ([`numbers`]). The character's own flags and numbers are what a save holds.
//! What is seen is worked out from these and from all that changes them now, and is kept nowhere.
//! So whoever takes an item off, or ends an effect, has nothing to take away again.

pub mod change;
pub mod numbers;
