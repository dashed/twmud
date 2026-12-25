//! How much a god is trusted: `TRUST_*` in structs.h. The order counts, and whoever has 0 is no god.

pub(crate) const CREATOR: i32 = 2;
pub(crate) const SAINT: i32 = 3;
pub(crate) const GOD: i32 = 6;
/// `TRUST_GRGOD`
pub(crate) const GREAT_GOD: i32 = 7;
/// `TRUST_IMP`, the highest that has a name.
pub(crate) const IMPLEMENTOR: i32 = 9;
