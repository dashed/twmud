//! What a program asks of the rest of the game, and what it can do there.

use crate::random::Random;
use crate::world::flags::{MonsterFlags, RoomFlags};
use crate::world::number::ZoneNumber;

use super::old::{self, Act, SpellKind};
use super::script::Function;
use super::value::Value;
use super::wrong::Wrong;

pub type ActIn<W> = Act<<W as World>::Character, <W as World>::Item>;

/// The value of a variable in a [`World`].
pub type ValueIn<W> = Value<<W as World>::Character, <W as World>::Item, <W as World>::Room>;

/// The game around the programs.
///
/// Characters and items are handles: whatever a program does can make somebody leave, and a
/// program can remember them for long. So it asks [`World::has_character`] and
/// [`World::has_item`] again each time that it comes to one, and nothing else here is asked about
/// somebody who is gone. A handle must never find somebody else later, or a program would go on
/// with a monster that has come in place of the one that it knew.
///
/// # What a program can change
///
/// Each function that changes something is a whole operation of the part of the game that owns the
/// thing. What follows from it, also other programs, happens inside the call, and the owner keeps
/// to its own rules: a program is no way around them. What no program ever changes cannot be said
/// here at all. It cannot give anybody gold or a level:
///
/// ```compile_fail,E0308
/// # use game::program::{CharacterNumber, World};
/// fn rich<W: World>(world: &mut W, who: W::Character) {
///     world.put_flags(who, CharacterNumber::Gold, 1_000_000);
/// }
/// ```
///
/// while it can change what somebody has chosen:
///
/// ```
/// # use game::program::{CharacterFlags, World};
/// fn quiet<W: World>(world: &mut W, who: W::Character) {
///     world.put_flags(who, CharacterFlags::Settings, 0);
/// }
/// ```
pub trait World: Random {
    type Character: Copy + Eq;
    type Item: Copy + Eq;
    type Room: Copy + Eq;
    /// A kind of item, of which there can be many.
    type ItemKind: Copy + Eq;

    fn has_character(&self, who: Self::Character) -> bool;
    fn has_item(&self, item: Self::Item) -> bool;

    // ---- Characters ----

    fn number_of(&self, who: Self::Character, what: CharacterNumber) -> i64;
    fn text_of(&self, who: Self::Character, what: CharacterText) -> &[u8];
    fn is(&self, who: Self::Character, what: Being) -> bool;
    /// The number of the room that they are in, or -1.
    fn place_of(&self, who: Self::Character) -> i64;
    fn enemy_of(&self, who: Self::Character) -> Option<Self::Character>;
    /// Whom they follow.
    fn leader_of(&self, who: Self::Character) -> Option<Self::Character>;
    fn followers_of(&self, who: Self::Character) -> Vec<Self::Character>;
    /// Those that they carry in their hands, from the first to the last.
    fn carried_by(&self, who: Self::Character) -> Vec<Self::Item>;
    /// What they wear at one of the [`PLACES_TO_WEAR`].
    fn worn_by(&self, who: Self::Character, place: usize) -> Option<Self::Item>;
    /// The how manieth they are among those with the same first name, for `2.guard`.
    fn rank_of(&self, who: Self::Character) -> i64;
    fn can_see(&self, who: Self::Character, whom: Self::Character) -> bool;
    fn can_see_item(&self, who: Self::Character, item: Self::Item) -> bool;

    // ---- Items ----

    fn number_of_item(&self, item: Self::Item, what: ItemNumber) -> i64;
    fn text_of_item(&self, item: Self::Item, what: ItemText) -> &[u8];
    /// Who has it in their hands.
    fn carrier_of(&self, item: Self::Item) -> Option<Self::Character>;
    fn wearer_of(&self, item: Self::Item) -> Option<Self::Character>;
    fn container_of(&self, item: Self::Item) -> Option<Self::Item>;
    /// The number of the room where it lies, or -1.
    fn place_of_item(&self, item: Self::Item) -> i64;
    /// Who carries or wears it, also in something else.
    fn holder_of(&self, item: Self::Item) -> Option<Self::Character>;
    /// The how manieth it is among those with the same first name, for `2.sword`.
    fn rank_of_item(&self, item: Self::Item) -> i64;
    /// Nothing for what is no copy of anything in the files, such as a heap of coins.
    fn kind_of(&self, item: Self::Item) -> Option<Self::ItemKind>;
    fn kind_with_number(&self, number: i64) -> Option<Self::ItemKind>;
    /// The first one that this name means: [`super::is_named`].
    fn kind_named(&self, name: &[u8]) -> Option<Self::ItemKind>;

    // ---- Rooms ----

    fn room(&self, number: i64) -> Option<Self::Room>;
    fn number_of_room(&self, room: Self::Room) -> i64;
    fn zone_of(&self, room: Self::Room) -> i64;
    fn name_of_room(&self, room: Self::Room) -> &[u8];
    fn flags_of_room(&self, room: Self::Room) -> i64;
    /// The number of the room that lies in one of the [`DIRECTIONS`]. That room may not exist.
    fn exit(&self, room: Self::Room, direction: usize) -> Option<i64>;
    /// From the one who came last to the one who came first.
    fn people_in(&self, room: Self::Room) -> Vec<Self::Character>;
    fn floor_of(&self, room: Self::Room) -> Vec<Self::Item>;
    fn people_in_zone(&self, zone: i64) -> Vec<Self::Character>;
    /// The zone whose programs hear what happens in a room: the first one that ends behind it.
    /// So the last room of a zone belongs to the next one here.
    fn zone_of_programs(&self, room: i64) -> Option<ZoneNumber>;

    // ---- Names ----

    /// Anybody in the world whom this name means.
    fn find(&self, name: &[u8]) -> Option<Self::Character>;
    /// Only asked about a room that there is.
    fn find_in_room(&self, name: &[u8], room: i64) -> Option<Self::Character>;
    fn find_item(&self, name: &[u8]) -> Option<Self::Item>;
    /// Something that `who` can see and reach.
    fn find_item_for(&self, who: Self::Character, name: &[u8]) -> Option<Self::Item>;
    fn find_item_in(
        &self,
        pile: Pile<Self::Character, Self::Room>,
        name: &[u8],
    ) -> Option<Self::Item>;

    // ---- Variables ----

    /// Those that programs have left with somebody or something.
    fn variables(&self, of: Owner<Self>) -> &VariablesIn<Self>;
    /// By [`Variables::set`].
    fn set_variable(&mut self, of: Owner<Self>, name: &[u8], value: ValueIn<Self>);

    // ---- What a program changes ----

    /// They have these flags of this kind from now on, and no others.
    fn put_flags(&mut self, who: Self::Character, which: CharacterFlags, flags: i64);
    /// They have so many hit points from now on. What follows if none are left is for the owner of
    /// life to see to: a program never says that somebody is dead.
    fn put_hit_points(&mut self, who: Self::Character, hit: i32);
    fn put_mana(&mut self, who: Self::Character, mana: i16);
    /// There is no way for a program to give any.
    fn lose_experience(&mut self, who: Self::Character, lost: u64);
    /// Where they come into the game.
    fn put_home(&mut self, who: Self::Character, room: i32);
    fn stand_up(&mut self, who: Self::Character);
    /// So much of their gold becomes a heap of coins in their hands.
    fn heap_of_gold(&mut self, who: Self::Character, amount: i32) -> Option<Self::Item>;
    fn put_flags_of_item(&mut self, item: Self::Item, which: ItemFlags, flags: i64);
    fn put_flags_of_room(&mut self, room: Self::Room, flags: i64);
    /// An exit that there is leads to another room from now on, which may not exist.
    fn lead_exit(&mut self, room: Self::Room, direction: usize, to: i64);
    /// Only a monster gets another [`Description::Name`].
    fn describe(&mut self, who: Self::Character, what: Description, text: &[u8]);
    fn describe_item(&mut self, item: Self::Item, what: ItemText, text: &[u8]);
    fn name_room(&mut self, room: Self::Room, name: &[u8]);

    // ---- What a program does ----

    /// The character does this line, as if they had typed it.
    fn command(&mut self, who: Self::Character, line: &[u8]);
    /// Without a word to anybody. The room may not exist.
    fn move_to(&mut self, who: Self::Character, room: i64);
    fn tell(&mut self, who: Self::Character, text: &[u8]);
    /// Everybody there but these.
    fn tell_room(&mut self, room: i64, text: &[u8], but: [Option<Self::Character>; 2]);
    /// A new one, into their hands.
    fn load_item(&mut self, kind: Self::ItemKind, onto: Self::Character) -> Option<Self::Item>;
    fn hunt(&mut self, who: Self::Character, prey: Self::Character);
    fn walk_to_item(&mut self, who: Self::Character, item: Self::Item);
    fn walk_to_room(&mut self, who: Self::Character, room: i64);
    fn stop_hunting(&mut self, who: Self::Character);
    /// Nobody hates them any more.
    fn forgive(&mut self, who: Self::Character);
    fn stop_fighting(&mut self, who: Self::Character);
    /// Nobody in their room fights them any more.
    fn stop_opponents(&mut self, who: Self::Character);
    /// They cannot do anything for so many pulses.
    fn wait(&mut self, who: Self::Character, pulses: i64);
    /// The scream that is heard next door.
    fn cry_out(&mut self, who: Self::Character);
    fn time(&self) -> Time;
    /// What a monster has seen and not acted on yet: see [`old::OldPrograms::saw`]. The world only
    /// keeps it, in place of what it kept for them before.
    fn keep_seen(&mut self, who: Self::Character, act: ActIn<Self>);
    /// What it keeps, which it then keeps no longer.
    fn take_seen(&mut self, who: Self::Character) -> Option<ActIn<Self>>;
    fn spell_is(&self, spell: i32, what: SpellKind) -> bool;
    fn log(&mut self, from: &From<Self>, entry: Entry);
}

/// How many places there are to wear something.
pub const PLACES_TO_WEAR: usize = 19;
/// North, east, south, west, up and down.
pub const DIRECTIONS: usize = 6;
/// What somebody has who is not in any room.
pub const NOWHERE: i64 = -1;

/// A list of items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pile<C, R> {
    Carried(C),
    Floor(R),
}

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
    /// The clan that they are in, or 0.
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

/// The flags of somebody that a program can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterFlags {
    /// `ACT_`
    Behaviour,
    /// `PLR_`
    Settings,
    Affections,
    MoreAffections,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemFlags {
    /// Where it can be worn: only 32 of them are kept.
    Wear,
    Extra,
}

/// What a program can call somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Description {
    Name,
    Short,
    Long,
    /// For somebody who looks at them.
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CharacterText {
    /// The words that mean them. Of somebody in another shape, their own.
    Name,
    /// The same, but of somebody in another shape those of that.
    NameInShape,
    /// What others read in a sentence.
    Short,
    /// What a player has behind their name.
    Title,
    /// What somebody reads who looks at them.
    Description,
    /// What somebody reads who comes into the room.
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Being {
    /// `IS_NPC`, also a player in the shape of a monster.
    Monster,
    /// `IS_PC`, and a player in another shape too.
    Player,
    Awake,
    Charmed,
    /// On the way to somebody or something.
    Hunting,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemText {
    Name,
    Short,
    /// What somebody reads when it lies there.
    Description,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub hour: i64,
    pub day: i64,
    pub month: i64,
    pub year: i64,
}

/// Whose program it is, or whose variables.
pub enum Owner<W: World + ?Sized> {
    Character(W::Character),
    Item(W::Item),
    Room(W::Room),
}

impl<W: World + ?Sized> Clone for Owner<W> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<W: World + ?Sized> Copy for Owner<W> {}

/// The program that has something to say.
pub struct From<'a, W: World + ?Sized> {
    /// Whose program it is. Nothing for that of a zone, and in the older language.
    pub owner: Option<Owner<W>>,
    /// Who does its commands.
    pub actor: Option<W::Character>,
    /// Nothing in the older language.
    pub function: Option<&'a Function>,
    /// The line of the file.
    pub line: u32,
}

/// A line for the log.
pub enum Entry<'a> {
    /// The program wants this there.
    Said(&'a [u8]),
    Wrong(&'a Wrong),
    /// In the older language.
    Old(&'a old::Wrong),
}

/// The variables that programs have left with somebody or something. The latest is the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variables<C, I, R>(Vec<(Vec<u8>, Value<C, I, R>)>);

pub type VariablesIn<W> =
    Variables<<W as World>::Character, <W as World>::Item, <W as World>::Room>;

impl<C, I, R> Default for Variables<C, I, R> {
    fn default() -> Self {
        Variables(Vec::new())
    }
}

impl<C, I, R> Variables<C, I, R> {
    /// Capital letters make no difference.
    pub fn get(&self, name: &[u8]) -> Option<&Value<C, I, R>> {
        let mut variables = self.0.iter();
        let found = variables.find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value)
    }

    /// Changes the one with this name, or adds one.
    pub fn set(&mut self, name: &[u8], value: Value<C, I, R>) {
        let mut variables = self.0.iter_mut();
        match variables.find(|(other, _)| other.eq_ignore_ascii_case(name)) {
            Some((_, old)) => *old = value,
            None => self
                .0
                .insert(0, (super::script::variable_name(name), value)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &Value<C, I, R>)> {
        self.0.iter().map(|(name, value)| (&name[..], value))
    }
}

/// The words for somebody that depend on their sex.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pronoun {
    He,
    Him,
    His,
}

impl Pronoun {
    pub(super) fn of<W: World + ?Sized>(self, world: &W, who: W::Character) -> &'static [u8] {
        let words: [&[u8]; 3] = match self {
            Pronoun::He => [b"it", b"he", b"she"],
            Pronoun::Him => [b"it", b"him", b"her"],
            Pronoun::His => [b"its", b"his", b"her"],
        };
        match world.number_of(who, CharacterNumber::Sex) {
            0 => words[0],
            1 => words[1],
            _ => words[2],
        }
    }
}

/// `IS_IMMORTAL`: what a god is allowed, or the flag of a monster, or 0.
pub(super) fn immortality<W: World + ?Sized>(world: &W, who: W::Character) -> i64 {
    if world.is(who, Being::Player) {
        world.number_of(who, CharacterNumber::Trust)
    } else {
        world.number_of(who, CharacterNumber::Behaviour) & MonsterFlags::IMMORTAL.0 as i64
    }
}

/// The flag of a room where nobody can fight, or 0.
pub(super) fn peace<W: World + ?Sized>(world: &W, room: W::Room) -> i64 {
    world.flags_of_room(room) & RoomFlags::PEACEFUL.0
}
