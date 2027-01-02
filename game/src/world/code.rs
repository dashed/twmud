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

/// One of a list that the server has a word for each of. `identify` and a god's `stat` show it.
pub trait Named: Code {
    fn name(self) -> &'static str;
}

impl<T: Named> Coded<T> {
    /// The word for it, also for a number that is on no list: `sprinttype` in util_str.c.
    pub fn name(self) -> &'static str {
        self.known().map_or(UNDEFINED, T::name)
    }
}

/// What the server says of whatever it has no word for.
pub(crate) const UNDEFINED: &str = "UNDEFINED";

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

/// The same with the word that the server has for each: `sector_types` and `item_types` in
/// constants.c.
macro_rules! named {
    ($($(#[$doc:meta])* $list:ident { $($name:ident = $number:literal $word:literal,)* })*) => {
        codes! { $($(#[$doc])* $list { $($name = $number,)* })* }
        $(
            impl Named for $list {
                fn name(self) -> &'static str {
                    match self {
                        $($list::$name => $word,)*
                    }
                }
            }
        )*
    };
}

named! {
    /// What it is like to move in a room.
    Sector {
        Inside = 0 "Inside",
        City = 1 "City",
        Field = 2 "Field",
        Forest = 3 "Forest",
        Hills = 4 "Hills",
        Mountain = 5 "Mountains",
        WaterSwim = 6 "Water Swim",
        WaterNoSwim = 7 "Water NoSwim",
        Air = 8 "Air",
        Underwater = 9 "Underwater",
        Desert = 10 "Desert",
        Sky = 11 "Sky",
    }

    /// What an item is. It also says what the four values of the item mean.
    ItemKind {
        Light = 1 "LIGHT",
        Scroll = 2 "SCROLL",
        Wand = 3 "WAND",
        Staff = 4 "STAFF",
        Weapon = 5 "WEAPON",
        FireWeapon = 6 "FIRING WEAPON",
        Missile = 7 "MISSILE",
        Treasure = 8 "TREASURE",
        Armor = 9 "ARMOR",
        Potion = 10 "POTION",
        Worn = 11 "WORN",
        Other = 12 "OTHER",
        Trash = 13 "TRASH",
        Trap = 14 "TRAP",
        Container = 15 "CONTAINER",
        Note = 16 "NOTE",
        DrinkContainer = 17 "LIQUID CONTAINER",
        Key = 18 "KEY",
        Food = 19 "FOOD",
        Money = 20 "MONEY",
        Pen = 21 "PEN",
        Boat = 22 "BOAT",
        Audio = 23 "AUDIO",
        Board = 24 "BOARD",
        SpellBook = 25 "SPELLBOOK",
        Sky = 26 "AIR",
    }
}

impl Sector {
    /// What players call the ground in `terrain` and on their maps. The
    /// builder's names differ, especially for the two kinds of water.
    pub fn terrain(self) -> &'static str {
        match self {
            Self::Inside => "inside",
            Self::City => "city",
            Self::Field => "field",
            Self::Forest => "forest",
            Self::Hills => "hills",
            Self::Mountain => "mountain",
            Self::WaterSwim => "water",
            Self::WaterNoSwim => "river",
            Self::Air => "air",
            Self::Underwater => "underwater",
            Self::Desert => "desert",
            Self::Sky => "sky",
        }
    }
}

codes! {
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

    /// A god's `stat` has words of its own for them.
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

/// The order of the positions counts, and a number that is none of them has its place in it, too:
///
/// ```
/// use game::world::code::Coded;
/// use rules::position::Position;
///
/// let of_a_monster = Coded::from_number(10);
/// assert!(of_a_monster.is_above(Position::Mounted));
/// assert!(!of_a_monster.is_below(Position::Mounted));
/// ```
impl Coded<Position> {
    /// Better than this one. Whoever is above [`Position::Sleeping`] does not sleep.
    #[must_use]
    pub fn is_above(self, position: Position) -> bool {
        self.number > position.number()
    }

    /// Worse than this one. Whoever is below [`Position::Stunned`] lies there with wounds.
    #[must_use]
    pub fn is_below(self, position: Position) -> bool {
        self.number < position.number()
    }
}

impl Named for Position {
    fn name(self) -> &'static str {
        match self {
            Position::Dead => "Dead",
            Position::MortallyWounded => "Mortally wounded",
            Position::Incapacitated => "Incapacitated",
            Position::Stunned => "Stunned",
            Position::Sleeping => "Sleeping",
            Position::Resting => "Resting",
            Position::Sitting => "Sitting",
            Position::Fighting => "Fighting",
            Position::Standing => "Standing",
            Position::Mounted => "Mounted",
        }
    }
}

/// The word for what an effect or an item [changes](rules::effects::change::Change::on), also for
/// a number that is on no list: `apply_types` in constants.c.
pub fn name_of_change(on: i16) -> &'static str {
    const NAMES: [&str; 53] = [
        "NONE",
        "STR",
        "DEX",
        "INT",
        "WIS",
        "CON",
        "SEX",
        "CLASS",
        "LEVEL",
        "AGE",
        "CHAR_WEIGHT",
        "CHAR_HEIGHT",
        "MANA",
        "HIT",
        "MOVE",
        "GOLD",
        "EXP",
        "ARMOR",
        "HITROLL",
        "DAMROLL",
        "SAVING_PARA",
        "SAVING_ROD",
        "SAVING_PETRI",
        "SAVING_BREATH",
        "SAVING_SPELL",
        "SAVING_ALL",
        "RESISTANCE",
        "SUSCEPTIBILITY",
        "IMMUNITY",
        "SPELL AFFECT",
        "WEAPON SPELL",
        "EAT SPELL",
        "BACKSTAB",
        "KICK",
        "SNEAK",
        "HIDE",
        "BASH",
        "PICK",
        "STEAL",
        "TRACK",
        "HIT-N-DAM",
        "NUM-DICE",
        "SIZE-DICE",
        "BARE-HAND-DAM",
        "APPLY44",
        "APPLY45",
        "APPLY46",
        "RIDE",
        "SPELL AFFECT2",
        "AFFECT BY",
        "CHARISMA",
        "SPELLBOOK",
        "HP DRAIN",
    ];
    let on = usize::try_from(on).ok();
    on.and_then(|on| NAMES.get(on))
        .copied()
        .unwrap_or(UNDEFINED)
}
