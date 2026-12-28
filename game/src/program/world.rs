//! What a program asks of the rest of the game, and what it can do there.

use crate::moment::{Acting, Deaths, Here, Holds};
use crate::random::Chances;
use crate::world::flags::{MonsterFlags, RoomFlags};
use crate::world::flags::{MoreAffectFlags, PlayerFlags};
use crate::world::live::{Habits, Unbound};
use crate::world::number::{RoomNumber, ZoneNumber};

use super::old::{self, Act};
use super::script::Function;
use super::value::Value;
use super::wrong::Wrong;

pub type ActIn<W> = Act<<W as World>::Character, <W as World>::Item>;

/// The value of a variable in a [`World`].
pub type ValueIn<W> = Value<<W as World>::Character, <W as World>::Item, <W as World>::Room>;

/// The same at this moment: whoever has left is nobody.
pub type ValueHere<'moment, W> = Value<
    Here<'moment, <W as World>::Character>,
    Here<'moment, <W as World>::Item>,
    <W as World>::Room,
>;

/// What shows that somebody has died in a [`World`].
pub type DeathIn<W> = <W as Deaths<<W as World>::Character>>::Death;

/// Somebody who does something in a [`World`].
pub type ActingIn<'moment, W> = Acting<'moment, <W as World>::Character, DeathIn<W>>;

/// The game around the programs.
///
/// Characters and items are handles: whatever a program does can make somebody leave, and a
/// program can remember them for long. A handle must never find somebody else later, or a program
/// would go on with a monster that has come in place of the one that it knew. And everything here
/// that is about somebody takes a [`Here`], so nothing can be asked about somebody who is gone, or
/// done with them:
///
/// ```compile_fail,E0502
/// # use game::{moment::Moment, program::World};
/// fn leaves<W: World>(world: &mut W, moment: &mut Moment, who: W::Character) {
///     let Some(here) = moment.here(world, who) else { return };
///     let Some(acts) = moment.acting(world, who, None) else { return };
///     world.command(acts, b"quit");
///     world.stand_up(here);
/// }
/// ```
///
/// # What a program can change
///
/// Each function that changes something is a whole operation of the part of the game that owns the
/// thing. What follows from it, also other programs, happens inside the call, and the owner keeps
/// to its own rules: a program is no way around them. What no program ever changes cannot be said
/// here at all. It cannot give anybody gold or a level:
///
/// ```compile_fail,E0308
/// # use game::{moment::Here, program::{CharacterNumber, World}};
/// fn rich<W: World>(world: &mut W, who: Here<W::Character>) {
///     world.put_flags(who, CharacterNumber::Gold);
/// }
/// ```
///
/// while it can change what somebody has chosen:
///
/// ```
/// # use game::{moment::Here, program::{CharacterFlags, World}, world::flags::PlayerFlags};
/// fn quiet<W: World>(world: &mut W, who: Here<W::Character>) {
///     world.put_flags(who, CharacterFlags::Settings(PlayerFlags::default()));
/// }
/// ```
pub trait World:
    Chances + Deaths<<Self as World>::Character> + Holds<<Self as World>::Item>
{
    type Character: Copy + Eq;
    type Item: Copy + Eq;
    type Room: Copy + Eq;
    /// A kind of item, of which there can be many.
    type ItemKind: Copy + Eq;

    // ---- Characters ----

    fn number_of(&self, who: Here<Self::Character>, what: CharacterNumber) -> i64;
    fn text_of(&self, who: Here<Self::Character>, what: CharacterText) -> &[u8];
    fn is(&self, who: Here<Self::Character>, what: Being) -> bool;
    /// The number of the room that they are in, or -1.
    fn place_of(&self, who: Here<Self::Character>) -> i64;
    fn enemy_of(&self, who: Here<Self::Character>) -> Option<Self::Character>;
    /// Whom they follow.
    fn leader_of(&self, who: Here<Self::Character>) -> Option<Self::Character>;
    fn followers_of(&self, who: Here<Self::Character>) -> Vec<Self::Character>;
    /// Those that they carry in their hands, from the first to the last.
    fn carried_by(&self, who: Here<Self::Character>) -> Vec<Self::Item>;
    /// What they wear at one of the [`PLACES_TO_WEAR`].
    fn worn_by(&self, who: Here<Self::Character>, place: usize) -> Option<Self::Item>;
    /// The how manieth they are among those with the same first name, for `2.guard`.
    fn rank_of(&self, who: Here<Self::Character>) -> i64;
    fn can_see(&self, who: Here<Self::Character>, whom: Here<Self::Character>) -> bool;
    fn can_see_item(&self, who: Here<Self::Character>, item: Here<Self::Item>) -> bool;

    // ---- Items ----

    fn number_of_item(&self, item: Here<Self::Item>, what: ItemNumber) -> i64;
    fn text_of_item(&self, item: Here<Self::Item>, what: ItemText) -> &[u8];
    /// Who has it in their hands.
    fn carrier_of(&self, item: Here<Self::Item>) -> Option<Self::Character>;
    fn wearer_of(&self, item: Here<Self::Item>) -> Option<Self::Character>;
    fn container_of(&self, item: Here<Self::Item>) -> Option<Self::Item>;
    /// The number of the room where it lies, or -1.
    fn place_of_item(&self, item: Here<Self::Item>) -> i64;
    /// Who carries or wears it, also in something else.
    fn holder_of(&self, item: Here<Self::Item>) -> Option<Self::Character>;
    /// The how manieth it is among those with the same first name, for `2.sword`.
    fn rank_of_item(&self, item: Here<Self::Item>) -> i64;
    /// Nothing for what is no copy of anything in the files, such as a heap of coins.
    fn kind_of(&self, item: Here<Self::Item>) -> Option<Self::ItemKind>;
    fn kind_with_number(&self, number: i32) -> Option<Self::ItemKind>;
    /// The first one that this name means: [`crate::find::is_named`].
    fn kind_named(&self, name: &[u8]) -> Option<Self::ItemKind>;

    // ---- Rooms ----

    fn room(&self, number: i64) -> Option<Self::Room>;
    fn number_of_room(&self, room: Self::Room) -> i64;
    /// Only while this room still owns its program.
    fn room_with_script(&self, room: Self::Room) -> Option<RoomNumber>;
    fn zone_of(&self, room: Self::Room) -> ZoneNumber;
    fn name_of_room(&self, room: Self::Room) -> &[u8];
    fn flags_of_room(&self, room: Self::Room) -> i64;
    /// The number of the room that lies in one of the [`DIRECTIONS`]. That room may not exist.
    fn exit(&self, room: Self::Room, direction: usize) -> Option<i64>;
    /// From the one who came last to the one who came first.
    fn people_in(&self, room: Self::Room) -> Vec<Self::Character>;
    fn floor_of(&self, room: Self::Room) -> Vec<Self::Item>;
    /// All in the game, in the server's order: from the one who came last to the one who came first.
    fn everybody(&self) -> Vec<Self::Character>;

    // ---- Names ----

    /// Anybody in the world whom this name means.
    fn find(&self, name: &[u8]) -> Option<Self::Character>;
    /// Only asked about a room that there is.
    fn find_in_room(&self, name: &[u8], room: i64) -> Option<Self::Character>;
    fn find_item(&self, name: &[u8]) -> Option<Self::Item>;
    /// Something that `who` can see and reach.
    fn find_item_for(&self, who: Here<Self::Character>, name: &[u8]) -> Option<Self::Item>;
    fn find_item_in(
        &self,
        pile: Pile<Here<Self::Character>, Self::Room>,
        name: &[u8],
    ) -> Option<Self::Item>;

    // ---- Variables ----

    /// Those that programs have left with somebody or something.
    fn variables(&self, of: OwnerHere<Self>) -> &VariablesIn<Self>;
    /// By [`Variables::set`].
    fn set_variable(&mut self, of: OwnerHere<Self>, name: &[u8], value: ValueIn<Self>);

    // ---- What a program changes ----

    /// They have these flags of this kind from now on, and no others. Those that say something of
    /// somebody else, such as that they are charmed, are in none of these types and stay as they are.
    fn put_flags(&mut self, who: Here<Self::Character>, flags: CharacterFlags);
    /// They have so many hit points from now on, or what is nearest to that of what they can have,
    /// and get up if they lay there wounded. A program neither kills anybody nor brings back the
    /// dead: there is no [`Living`](rules::life::Living) for that.
    fn give_hit_points(&mut self, who: Here<Self::Character>, asked: i64);
    fn put_mana(&mut self, who: Here<Self::Character>, mana: i16);
    /// They have no more experience than this from now on, and no less than none:
    /// [`Progress::is_robbed`](rules::progress::Progress::is_robbed). There is no way for a program to give any.
    fn lose_experience(&mut self, who: Here<Self::Character>, to: i64);
    /// Where they come into the game.
    fn put_home(&mut self, who: Here<Self::Character>, room: i32);
    fn stand_up(&mut self, who: Here<Self::Character>);
    /// Whoever has died stands while they do what their programs say. Whatever asks for their
    /// position meanwhile gets that, and nothing else about them changes: they are as dead as before.
    fn rises(&mut self, death: &DeathIn<Self>);
    /// So much of their gold becomes a heap of coins in their hands.
    fn heap_of_gold(&mut self, who: Here<Self::Character>, amount: i32) -> Option<Self::Item>;
    fn put_flags_of_item(&mut self, item: Here<Self::Item>, which: ItemFlags, flags: i64);
    fn put_flags_of_room(&mut self, room: Self::Room, flags: i64);
    /// An exit that there is leads to another room from now on, which may not exist.
    fn lead_exit(&mut self, room: Self::Room, direction: usize, to: i64);
    /// Only a monster gets another [`Description::Name`].
    fn describe(&mut self, who: Here<Self::Character>, what: Description, text: &[u8]);
    fn describe_item(&mut self, item: Here<Self::Item>, what: ItemText, text: &[u8]);
    fn name_room(&mut self, room: Self::Room, name: &[u8]);

    // ---- What a program does ----

    /// The character does this line, as if they had typed it, and with nothing but the rights of
    /// their body ([`Whose::HANDED_ON`](crate::commands::Whose)). Nothing else here starts a program or
    /// makes anybody leave. A line of a program can be longer than any that somebody types; whoever
    /// takes lines cuts them all at the same length.
    fn command(&mut self, who: ActingIn<Self>, line: &[u8]);
    /// Without a word to anybody. The room may not exist.
    fn move_to(&mut self, who: Here<Self::Character>, room: i64);
    fn tell(&mut self, who: Here<Self::Character>, text: &[u8]);
    /// Everybody there but these.
    fn tell_room(&mut self, room: i32, text: &[u8], but: [Option<Here<Self::Character>>; 2]);
    /// A new one, into their hands.
    fn load_item(
        &mut self,
        kind: Self::ItemKind,
        onto: Here<Self::Character>,
    ) -> Option<Self::Item>;
    fn hunt(&mut self, who: Here<Self::Character>, prey: Here<Self::Character>);
    fn walk_to_item(&mut self, who: Here<Self::Character>, item: Here<Self::Item>);
    fn walk_to_room(&mut self, who: Here<Self::Character>, room: i64);
    fn stop_hunting(&mut self, who: Here<Self::Character>);
    /// Nobody hates them any more.
    fn forgive(&mut self, who: Here<Self::Character>);
    fn stop_fighting(&mut self, who: Here<Self::Character>);
    /// Nobody in their room fights them any more.
    fn stop_opponents(&mut self, who: Here<Self::Character>);
    /// They cannot do anything for so many pulses.
    fn wait(&mut self, who: Here<Self::Character>, pulses: i64);
    fn time(&self) -> Time;
    /// What a monster has seen and not acted on yet: see [`old::OldPrograms::saw`]. The world only
    /// keeps it, in place of what it kept for them before.
    fn keep_seen(&mut self, who: Here<Self::Character>, act: ActIn<Self>);
    /// What it keeps, which it then keeps no longer.
    fn take_seen(&mut self, who: Here<Self::Character>) -> Option<ActIn<Self>>;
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

/// The flags of somebody that a program can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharacterFlags {
    /// `ACT_`
    Behaviour(Habits),
    /// `PLR_`
    Settings(PlayerFlags),
    /// `AFF_`
    Affections(Unbound),
    /// `AFF2_`
    MoreAffections(MoreAffectFlags),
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner<C, I, R> {
    Character(C),
    Item(I),
    Room(R),
}

pub type OwnerIn<W> = Owner<<W as World>::Character, <W as World>::Item, <W as World>::Room>;

pub type OwnerHere<'moment, W> = Owner<
    Here<'moment, <W as World>::Character>,
    Here<'moment, <W as World>::Item>,
    <W as World>::Room,
>;

/// A program belongs to a zone or to somebody or something that can also have variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin<O> {
    Owner(O),
    Zone(ZoneNumber),
}

/// The program that has something to say.
pub struct From<'a, W: World + ?Sized> {
    /// Whose program it is. Nothing in the older language.
    pub origin: Option<Origin<OwnerIn<W>>>,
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
    pub(super) fn of<W: World + ?Sized>(self, world: &W, who: Here<W::Character>) -> &'static [u8] {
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
pub(super) fn immortality<W: World + ?Sized>(world: &W, who: Here<W::Character>) -> i64 {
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
