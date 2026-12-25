//! What programs can ask about somebody and something.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterNumber {
    /// In the files. A player has that of the first monster there.
    Number,
    /// `ACT_`: how a monster behaves.
    Behaviour,
    /// `PLR_`: what a player has chosen.
    Settings,
    Affections,
    MoreAffections,
    /// The highest of their levels.
    Level,
    Hit,
    Mana,
    MostHit,
    MostMana,
    Experience,
    Home,
    /// The number of the guild that they are in, or 0: see
    /// [`World::guild_of`](crate::world::live::World::guild_of).
    Clan,
    Gold,
    Alignment,
    /// The one that they are shown as.
    Class,
    Position,
    Sex,
    /// What a god is allowed, or 0.
    Trust,
    /// Two numbers that only the older language uses.
    State,
    Quest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemNumber {
    /// In the files.
    Number,
    /// Where it can be worn.
    Wear,
    Extra,
    Type,
    /// One of the four whose meaning depends on the type.
    Value(usize),
    /// Which of the pulses is its own.
    Tick,
}

/// The words for somebody that depend on their sex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pronoun {
    He,
    Him,
    His,
}
