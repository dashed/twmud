//! Numbers that stand for one of a list, such as the kind of an item. The files have some that
//! are on no list: three monsters are in position 10 of 0 to 9. They stay as they are.

use std::fmt;
use std::marker::PhantomData;

use rules::position::Position;

/// One of a list, with a number for each in the files.
pub trait Code: Copy + 'static {
    /// Every one of them.
    const ALL: &[Self];

    fn number(self) -> i8;
}

/// The number of a `T`, or a number that stands for none.
pub struct Coded<T> {
    number: i8,
    of: PhantomData<T>,
}

impl<T: Code> Coded<T> {
    pub fn from_number(number: i8) -> Coded<T> {
        Coded {
            number,
            of: PhantomData,
        }
    }

    pub fn number(self) -> i8 {
        self.number
    }

    /// What it stands for, if it is on the list.
    pub fn known(self) -> Option<T> {
        T::ALL
            .iter()
            .copied()
            .find(|known| known.number() == self.number)
    }
}

impl<T: Code> From<T> for Coded<T> {
    fn from(known: T) -> Coded<T> {
        Coded::from_number(known.number())
    }
}

// Derived ones would ask the same of T.
impl<T> Clone for Coded<T> {
    fn clone(&self) -> Coded<T> {
        *self
    }
}
impl<T> Copy for Coded<T> {}
impl<T> PartialEq for Coded<T> {
    fn eq(&self, other: &Coded<T>) -> bool {
        self.number == other.number
    }
}
impl<T> Eq for Coded<T> {}

impl<T: Code + fmt::Debug> fmt::Debug for Coded<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.known() {
            Some(known) => known.fmt(f),
            None => write!(f, "{}", self.number),
        }
    }
}

macro_rules! codes {
    ($($(#[$doc:meta])* $list:ident { $($name:ident = $number:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $list { $($name = $number,)* }

        impl Code for $list {
            const ALL: &[$list] = &[$($list::$name),*];

            fn number(self) -> i8 {
                self as i8
            }
        }
    )*};
}

codes! {
    /// What it is like to move in a room.
    Sector {
        Inside = 0,
        City = 1,
        Field = 2,
        Forest = 3,
        Hills = 4,
        Mountain = 5,
        WaterSwim = 6,
        WaterNoSwim = 7,
        Air = 8,
        Underwater = 9,
        Desert = 10,
        Sky = 11,
    }

    /// What can be in a bottle: `drinks`.
    Liquid {
        Water = 0,
        Beer = 1,
        Wine = 2,
        Ale = 3,
        DarkAle = 4,
        Whisky = 5,
        Lemonade = 6,
        Firebreather = 7,
        LocalSpecialty = 8,
        SlimeMold = 9,
        Milk = 10,
        Tea = 11,
        Coffee = 12,
        Blood = 13,
        SaltWater = 14,
        Coke = 15,
    }

    /// What an item is. It also says what the four values of the item mean.
    ItemKind {
        Light = 1,
        Scroll = 2,
        Wand = 3,
        Staff = 4,
        Weapon = 5,
        FireWeapon = 6,
        Missile = 7,
        Treasure = 8,
        Armor = 9,
        Potion = 10,
        Worn = 11,
        Other = 12,
        Trash = 13,
        Trap = 14,
        Container = 15,
        Note = 16,
        DrinkContainer = 17,
        Key = 18,
        Food = 19,
        Money = 20,
        Pen = 21,
        Boat = 22,
        Audio = 23,
        Board = 24,
        SpellBook = 25,
        Sky = 26,
    }

    Sex {
        Neutral = 0,
        Male = 1,
        Female = 2,
    }
}

impl Code for Position {
    const ALL: &[Position] = &[
        Position::Dead,
        Position::MortallyWounded,
        Position::Incapacitated,
        Position::Stunned,
        Position::Sleeping,
        Position::Resting,
        Position::Sitting,
        Position::Fighting,
        Position::Standing,
        Position::Mounted,
    ];

    fn number(self) -> i8 {
        self as i8
    }
}
