//! The numbers by which the world's files, the saves and the programs name things.
//!
//! None of them is a place in memory or in a table, and none is checked: a number that names
//! nothing stays what it is, and looking it up finds nothing. What is in the game has an
//! [`Id`](super::live::Id) as well, and that is what the rest of the game holds.

use std::fmt;
use std::ops::{Index, IndexMut};

/// The number of a room.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RoomNumber(pub i64);

impl RoomNumber {
    /// What the files write for an exit that leads nowhere.
    pub const NOWHERE: RoomNumber = RoomNumber(-1);

    // Where the server itself takes somebody, by the names that the rooms have in the world.

    /// Whoever is in the way of a sweep, or is sent to a room that is not there. No zone cleans it.
    pub const VOID: RoomNumber = RoomNumber(0);
    /// "Storage", where the own body of a player waits while they have another shape. Nobody can be
    /// there by themselves, so nobody is saved there, and nobody comes into the game there.
    pub const STORAGE: RoomNumber = RoomNumber(3);
    /// "The Phoenix", where whoever plays for the first time begins. It is their town, too.
    pub const PHOENIX: RoomNumber = RoomNumber(1800);
    /// "Portal of Creation", for whoever has no other home, and in place of a room that is not there.
    pub const PORTAL: RoomNumber = RoomNumber(3001);
}

/// The number of a monster: of the kind, not of one of them. The C++ code says `virt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MonsterNumber(pub i32);

impl MonsterNumber {
    /// Each end of a dimensional gateway.
    pub const GATE: Self = Self(29900);
}

/// The number of an item: of the kind, not of one of them. The C++ code says `virt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemNumber(pub i32);

impl ItemNumber {
    /// What an item has that was made in the game, such as a heap of coins, and what a save
    /// has for one that no file describes any more.
    pub const NONE: ItemNumber = ItemNumber(-1);
}

/// Which zone, counted from 0 in the order of the file. The number that the file writes in front
/// of a zone is another one, and the server throws it away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ZoneNumber(pub u16);

macro_rules! show {
    ($($number:ident)*) => {$(
        impl fmt::Display for $number {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    )*};
}
show!(RoomNumber MonsterNumber ItemNumber ZoneNumber);

/// Where an exit leads to, by its number in the files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    North,
    East,
    South,
    West,
    Up,
    Down,
}

impl Direction {
    pub const ALL: [Direction; 6] = [
        Direction::North,
        Direction::East,
        Direction::South,
        Direction::West,
        Direction::Up,
        Direction::Down,
    ];

    pub fn from_number(number: i64) -> Option<Direction> {
        let number = usize::try_from(number).ok()?;
        Direction::ALL.get(number).copied()
    }

    pub fn number(self) -> u8 {
        self as u8
    }

    /// "north"
    pub fn name(self) -> &'static str {
        ["north", "east", "south", "west", "up", "down"][self as usize]
    }

    /// The first one that somebody can mean who types this: any beginning of its name, in letters of
    /// any size. Nobody means one by nothing. `search_block`, with `dirs`.
    pub fn typed(word: &[u8]) -> Option<Direction> {
        let starts = |direction: &Direction| {
            let start = direction.name().as_bytes().get(..word.len());
            start.is_some_and(|start| !word.is_empty() && start.eq_ignore_ascii_case(word))
        };
        Direction::ALL.into_iter().find(starts)
    }

    /// The way back.
    pub fn opposite(self) -> Direction {
        use Direction::*;
        [South, West, North, East, Down, Up][self as usize]
    }
}

/// One of something for each direction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PerDirection<T>([T; 6]);

impl<T> PerDirection<T> {
    /// From north to down.
    pub fn iter(&self) -> impl Iterator<Item = (Direction, &T)> {
        Direction::ALL.into_iter().zip(&self.0)
    }
}

impl<T> Index<Direction> for PerDirection<T> {
    type Output = T;
    fn index(&self, direction: Direction) -> &T {
        &self.0[direction as usize]
    }
}

impl<T> IndexMut<Direction> for PerDirection<T> {
    fn index_mut(&mut self, direction: Direction) -> &mut T {
        &mut self.0[direction as usize]
    }
}
