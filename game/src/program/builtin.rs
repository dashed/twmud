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

pub(super) struct Rule {
    pub name: &'static str,
    /// What it takes. The last [`Rule::optional`] of them may be missing.
    pub takes: &'static [Kinds],
    pub optional: usize,
}

macro_rules! builtins {
    ($($name:ident: $takes:expr, $optional:literal;)*) => {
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
                }),*];
                &RULES[self as usize]
            }
        }
    };
}
builtins! {
    Dice: [NUMBER, NUMBER], 0;
    GetCarriedBy: [ITEM], 0;
    GetChar: [TEXT], 0;
    GetCharInRoom: [TEXT, PLACE], 0;
    GetClan: [CHARACTER], 0;
    GetDesc: [CHARACTER], 0;
    GetEquippedBy: [ITEM], 0;
    GetFlags: [THING, NUMBER_OR_TEXT, NUMBER], 1;
    GetInRoom: [CHARACTER], 0;
    GetInsideOf: [ITEM], 0;
    GetLong: [CHARACTER_OR_ITEM], 0;
    GetName: [THING], 0;
    GetNum: [THING], 0;
    GetOnChar: [ITEM], 0;
    GetObj: [TEXT], 0;
    GetObjEquip: [CHARACTER, NUMBER], 0;
    GetShort: [CHARACTER_OR_ITEM], 0;
    GetTime: [TEXT], 0;
    GetUName: [CHARACTER_OR_ITEM], 0;
    GetVar: [THING, TEXT], 0;
    GetZone: [ROOM], 0;
    HasObj: [CHARACTER_OR_ROOM, NUMBER_OR_TEXT], 0;
    HmHr: [CHARACTER], 0;
    HsHr: [CHARACTER], 0;
    HsSh: [CHARACTER], 0;
    InStr: [TEXT, TEXT, NUMBER], 0;
    IsNpc: [CHARACTER], 0;
    IsFighting: [CHARACTER], 0;
    IsFollowing: [CHARACTER], 0;
    IsImmortal: [CHARACTER], 0;
    IsNumber: [TEXT], 0;
    IsPeaceful: [PLACE], 0;
    IsTracking: [CHARACTER], 0;
    Left: [TEXT, NUMBER], 0;
    LoadObjOnChar: [CHARACTER, NUMBER_OR_TEXT], 0;
    Log: [TEXT], 0;
    Mid: [TEXT, NUMBER, NUMBER], 0;
    Num: [TEXT], 0;
    Number: [NUMBER, NUMBER], 0;
    Rand: [NUMBER], 0;
    Right: [TEXT, NUMBER], 0;
    SendCharToRoom: [CHARACTER, PLACE], 0;
    SendToChar: [TEXT, CHARACTER], 0;
    SendToRoom: [TEXT, PLACE], 0;
    SendToRoomExcept: [TEXT, PLACE, CHARACTER], 0;
    SendToRoomExceptTwo: [TEXT, PLACE, CHARACTER, CHARACTER], 0;
    SetFlags: [THING, NUMBER_OR_TEXT, NUMBER, ANY], 1;
    SetHuntChar: [CHARACTER, CHARACTER], 0;
    SetHuntObj: [CHARACTER, ITEM], 0;
    SetHuntRoom: [CHARACTER, PLACE], 0;
    SetDesc: [CHARACTER, TEXT], 0;
    SetLong: [CHARACTER_OR_ITEM, TEXT], 0;
    SetName: [THING, TEXT], 0;
    SetShort: [CHARACTER_OR_ITEM, TEXT], 0;
    SetVar: [THING, TEXT, ANY], 0;
    SetWaitState: [CHARACTER, NUMBER], 0;
    Str: [NUMBER], 0;
    StrLen: [TEXT], 0;
    StringName: [TEXT], 0;
    StopFighting: [CHARACTER], 0;
    StopTracking: [CHARACTER], 0;
    ToUpper: [TEXT], 0;
    ToLower: [TEXT], 0;
    Val: [TEXT], 0;
    VarType: [ANY], 0;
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
