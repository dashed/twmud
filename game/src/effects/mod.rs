//! What spells, potions, items and races do to a character while they last.
//!
//! The rules are those of [`rules::effects`]: who gives what, what takes it away, how long it lasts,
//! and what is seen of it all. Here are what each race and each item gives, what an attack or a
//! spell takes away, and what is read when an effect ends.
//!
//! Where items are is not known here: whoever asks says what is worn, in [`Besides`].

use crate::world::live::CharacterId;

pub use rules::effects::{Besides, EffectId, change, numbers};

pub mod cuts;
pub mod race;
pub mod saved;
pub mod texts;
pub mod worn;

/// What a character is under, besides what they are and wear.
pub type Effects = rules::effects::Effects<CharacterId>;

/// One effect, and how long it lasts.
pub mod lasting {
    use crate::world::live::CharacterId;

    pub use rules::effects::Over;
    pub use rules::effects::lasting::{Caster, Due, Form, Hands, Joining, Kept, Lasts, Passed};

    /// What a spell, a potion, a skill or a trap does to somebody while it lasts.
    pub type Effect = rules::effects::lasting::Effect<CharacterId>;
}

pub use lasting::Kept;
