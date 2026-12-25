//! The functions that the game has for programs, and what each of them takes.

use super::value::Kind;

/// What somebody may write in one place.
type Kinds = &'static [Kind];
const NUMBER: Kinds = &[Kind::Number];
const TEXT: Kinds = &[Kind::Text];
const CHARACTER: Kinds = &[Kind::Character];
const ITEM: Kinds = &[Kind::Item];
const ROOM: Kinds = &[Kind::Room];
/// A room, or its number.
const PLACE: Kinds = &[Kind::Number, Kind::Room];
const NUMBER_OR_TEXT: Kinds = &[Kind::Number, Kind::Text];
const CHARACTER_OR_ITEM: Kinds = &[Kind::Character, Kind::Item];
const CHARACTER_OR_ROOM: Kinds = &[Kind::Character, Kind::Room];
const THING: Kinds = &[Kind::Character, Kind::Item, Kind::Room];
const ANY: Kinds = &[
    Kind::None,
    Kind::Number,
    Kind::Text,
    Kind::Character,
    Kind::Item,
    Kind::Room,
];

/// What a function gives if it was called in a wrong way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fallback {
    Nothing,
    MinusOne,
    Text(&'static str),
    NoCharacter,
    NoItem,
}
use Fallback::{MinusOne, NoCharacter, NoItem, Nothing};
const WRONG_ARGS: Fallback = Fallback::Text("<wrong args>");
const ILLEGAL: Fallback = Fallback::Text("<illegal type>");
const ILLEGAL_TYPE: Fallback = Fallback::Text("<Illegal type>");
const EMPTY: Fallback = Fallback::Text("");

pub(super) struct Rule {
    pub name: &'static str,
    /// What it takes. The last [`Rule::optional`] of them may be missing.
    pub takes: &'static [Kinds],
    pub optional: usize,
    /// With another number of arguments, and with other kinds.
    pub wrong_count: Fallback,
    pub wrong_kinds: Fallback,
}

macro_rules! builtins {
    ($($name:ident: $takes:expr, $optional:literal, $count:expr, $kinds:expr;)*) => {
        /// A function of the game: `HandleSpecificFunc` in `mobprog2.c`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Builtin { $($name),* }

        impl Builtin {
            /// In the order of the server's list.
            pub const ALL: &[Builtin] = &[$(Builtin::$name),*];

            pub(super) fn rule(self) -> &'static Rule {
                const RULES: &[Rule] = &[$(Rule {
                    name: stringify!($name),
                    takes: &$takes,
                    optional: $optional,
                    wrong_count: $count,
                    wrong_kinds: $kinds,
                }),*];
                &RULES[self as usize]
            }
        }
    };
}
builtins! {
    Dice: [NUMBER, NUMBER], 0, MinusOne, MinusOne;
    GetCarriedBy: [ITEM], 0, Nothing, Nothing;
    GetChar: [TEXT], 0, Nothing, Nothing;
    GetCharInRoom: [TEXT, PLACE], 0, Nothing, Nothing;
    GetClan: [CHARACTER], 0, MinusOne, MinusOne;
    GetDesc: [CHARACTER], 0, WRONG_ARGS, ILLEGAL_TYPE;
    GetEquippedBy: [ITEM], 0, MinusOne, Nothing;
    GetFlags: [THING, NUMBER_OR_TEXT, NUMBER], 1, MinusOne, MinusOne;
    GetInRoom: [CHARACTER], 0, Nothing, Nothing;
    GetInsideOf: [ITEM], 0, MinusOne, Nothing;
    GetLong: [CHARACTER_OR_ITEM], 0, WRONG_ARGS, ILLEGAL_TYPE;
    GetName: [THING], 0, WRONG_ARGS, ILLEGAL;
    GetNum: [THING], 0, MinusOne, MinusOne;
    GetOnChar: [ITEM], 0, Nothing, Nothing;
    GetObj: [TEXT], 0, Nothing, Nothing;
    GetObjEquip: [CHARACTER, NUMBER], 0, Nothing, Nothing;
    GetShort: [CHARACTER_OR_ITEM], 0, WRONG_ARGS, ILLEGAL_TYPE;
    GetTime: [TEXT], 0, MinusOne, MinusOne;
    GetUName: [CHARACTER_OR_ITEM], 0, WRONG_ARGS, ILLEGAL_TYPE;
    GetVar: [THING, TEXT], 0, MinusOne, MinusOne;
    GetZone: [ROOM], 0, MinusOne, MinusOne;
    HasObj: [CHARACTER_OR_ROOM, NUMBER_OR_TEXT], 0, Nothing, Nothing;
    HmHr: [CHARACTER], 0, WRONG_ARGS, Fallback::Text("<Illegal argument>");
    HsHr: [CHARACTER], 0, WRONG_ARGS, Fallback::Text("<incorrect args>");
    HsSh: [CHARACTER], 0, WRONG_ARGS, Fallback::Text("<illegal argument>");
    InStr: [TEXT, TEXT, NUMBER], 0, MinusOne, MinusOne;
    IsNpc: [CHARACTER], 0, MinusOne, MinusOne;
    IsFighting: [CHARACTER], 0, NoCharacter, NoCharacter;
    IsFollowing: [CHARACTER], 0, NoCharacter, NoCharacter;
    IsImmortal: [CHARACTER], 0, MinusOne, MinusOne;
    IsNumber: [TEXT], 0, MinusOne, MinusOne;
    IsPeaceful: [PLACE], 0, MinusOne, MinusOne;
    IsTracking: [CHARACTER], 0, MinusOne, MinusOne;
    Left: [TEXT, NUMBER], 0, WRONG_ARGS, ILLEGAL;
    LoadObjOnChar: [CHARACTER, NUMBER_OR_TEXT], 0, NoItem, Nothing;
    Log: [TEXT], 0, Nothing, Nothing;
    Mid: [TEXT, NUMBER, NUMBER], 0, WRONG_ARGS, ILLEGAL;
    Num: [TEXT], 0, MinusOne, MinusOne;
    Number: [NUMBER, NUMBER], 0, Nothing, Nothing;
    Rand: [NUMBER], 0, MinusOne, MinusOne;
    Right: [TEXT, NUMBER], 0, WRONG_ARGS, ILLEGAL;
    SendCharToRoom: [CHARACTER, PLACE], 0, Nothing, Nothing;
    SendToChar: [TEXT, CHARACTER], 0, Nothing, Nothing;
    SendToRoom: [TEXT, PLACE], 0, Nothing, Nothing;
    SendToRoomExcept: [TEXT, PLACE, CHARACTER], 0, Nothing, Nothing;
    SendToRoomExceptTwo: [TEXT, PLACE, CHARACTER, CHARACTER], 0, Nothing, Nothing;
    // It gives -1 if only the first is wrong.
    SetFlags: [THING, NUMBER_OR_TEXT, NUMBER, ANY], 1, Nothing, Nothing;
    SetHuntChar: [CHARACTER, CHARACTER], 0, Nothing, Nothing;
    SetHuntObj: [CHARACTER, ITEM], 0, Nothing, Nothing;
    SetHuntRoom: [CHARACTER, PLACE], 0, Nothing, Nothing;
    SetDesc: [CHARACTER, TEXT], 0, Nothing, Nothing;
    SetLong: [CHARACTER_OR_ITEM, TEXT], 0, Nothing, Nothing;
    SetName: [THING, TEXT], 0, Nothing, Nothing;
    SetShort: [CHARACTER_OR_ITEM, TEXT], 0, Nothing, Nothing;
    SetVar: [THING, TEXT, ANY], 0, Nothing, Nothing;
    SetWaitState: [CHARACTER, NUMBER], 0, Nothing, Nothing;
    Str: [NUMBER], 0, WRONG_ARGS, ILLEGAL;
    StrLen: [TEXT], 0, MinusOne, MinusOne;
    StringName: [TEXT], 0, EMPTY, EMPTY;
    StopFighting: [CHARACTER], 0, Nothing, Nothing;
    StopTracking: [CHARACTER], 0, Nothing, Nothing;
    ToUpper: [TEXT], 0, WRONG_ARGS, ILLEGAL;
    ToLower: [TEXT], 0, WRONG_ARGS, ILLEGAL;
    Val: [TEXT], 0, MinusOne, MinusOne;
    VarType: [ANY], 0, MinusOne, MinusOne;
}

impl Builtin {
    pub fn name(self) -> &'static str {
        self.rule().name
    }

    /// Capital letters make no difference.
    pub fn named(name: &[u8]) -> Option<Builtin> {
        let mut all = Builtin::ALL.iter();
        let same = |builtin: &&Builtin| builtin.name().as_bytes().eq_ignore_ascii_case(name);
        all.find(same).copied()
    }

    /// Whether it can be called with so many arguments.
    pub(super) fn takes(self, count: usize) -> bool {
        let rule = self.rule();
        (rule.takes.len() - rule.optional..=rule.takes.len()).contains(&count)
    }
}

macro_rules! blocks {
    ($($name:ident: [$($takes:expr),*];)*) => {
        /// A function of the game that has lines of its own: `HandleSpecificBrFunc`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Block { $($name),* }

        impl Block {
            /// In the order of the server's list.
            pub const ALL: &[Block] = &[$(Block::$name),*];

            pub fn name(self) -> &'static str {
                match self { $(Block::$name => stringify!($name)),* }
            }

            pub(super) fn takes(self) -> &'static [Kinds] {
                match self { $(Block::$name => &[$($takes),*]),* }
            }
        }
    };
}
blocks! {
    DoAt: [&[Kind::Number, Kind::Character, Kind::Room]];
    DoWith: [CHARACTER];
    ForEachMobInDir: [TEXT, PLACE, NUMBER];
    ForEachMobInGroup: [TEXT, CHARACTER];
    ForEachMobInRoom: [TEXT, PLACE];
    ForEachMobInZone: [TEXT, PLACE];
    MakeString: [TEXT];
    While: [];
}

impl Block {
    pub fn named(name: &[u8]) -> Option<Block> {
        let mut all = Block::ALL.iter();
        let same = |block: &&Block| block.name().as_bytes().eq_ignore_ascii_case(name);
        all.find(same).copied()
    }

    pub fn arguments(self) -> usize {
        self.takes().len()
    }

    /// Whether its first argument is the name of a variable that it gives values.
    pub(super) fn sets_a_variable(self) -> bool {
        !matches!(self, Block::DoAt | Block::DoWith | Block::While)
    }
}
