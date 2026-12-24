//! What a save keeps of an item that no file of the world has.

/// It is 0 for an item that was just made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// How long it lasts, for what falls apart: `timer`.
    pub timer: i32,
    /// Its owner has it marked as nothing for a robber, if it is not 0: `no_loot`.
    pub no_loot: i32,
}
