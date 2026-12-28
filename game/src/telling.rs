//! Telling somebody something: `comm.c`.
//!
//! All that a player reads of the game goes through here, whoever has it to say. There are three
//! ways: [`Telling::tell`] is for one, [`Telling::tell_room`] and [`Telling::tell_all`] are for
//! many who all read the same, and [`Telling::act`] tells what somebody does, where each reads
//! only the names of those whom they see.
//!
//! Who is there, who sees whom and what is called how is the world's and [`crate::sight`]'s. What
//! else it takes is asked of [`Connections`]. A part of the game that tells somebody something
//! asks for that, and has all of [`Telling`].

use crate::channels::entry::{LogLine, file_only};
pub use crate::color::colored;
use crate::color::sign::{Sign, sign};
use crate::color::{NORMAL, code_in_act};
use crate::find::first_letters;
use crate::moment::{LastWords, Reported};
use crate::random::Chances;
use crate::sight::{Looks, View, can_see, can_see_item, sees_item};
use crate::world::flags::ItemFlags;
use crate::world::live::{CharacterId, Entered, Faded, ItemId, Light, RoomId, World};
use crate::world::number::ItemNumber;
use crate::world::template::WithCodes;

/// Whether somebody is connected to a character, and reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Attention {
    /// Nobody is connected: a monster, or a player who has lost their link.
    Away,
    Reads,
    /// They write a text, such as a message on a board. They read only what is for them alone.
    Writes,
}

/// What telling needs to know of the players and the programs, besides the world.
pub trait Connections: View {
    /// Anyone still speaking during a death in this scene.
    fn last_words(&self) -> LastWords<'_, CharacterId> {
        LastWords::NONE
    }

    fn attention(&self, who: CharacterId) -> Attention;
    /// All who play, the one who connected last first.
    fn playing(&self) -> Vec<CharacterId>;
    /// This goes to the client behind all that waits for it: `write_to_q`. It is only called for
    /// somebody who is not [`Attention::Away`].
    fn send(&mut self, who: CharacterId, text: &[u8]);

    /// A monster with a program for what others do around it: `ACT_PROG`.
    fn watches(&self, who: CharacterId) -> bool;
    /// Such a monster has seen something. Its program does not run now, but when its turn comes.
    fn noticed(&mut self, who: CharacterId, what: Noticed);
    /// A line for the file of the server's log. Whoever has something to say goes to
    /// [`channels::log`](crate::channels::log).
    fn keep(&mut self, line: LogLine<'_>);
}

/// The same account of a person for Score, Look, posture commands and spell targets.
pub(crate) fn reported(game: &impl Connections, who: CharacterId) -> Option<Reported> {
    let life = game.world().character(who)?.life();
    Some(
        game.last_words()
            .report(who, life.position(), life.hit_points()),
    )
}

/// Whoever shows more than fits on a screen asks for this.
pub trait Pages: Connections {
    /// For one alone, page by page if they want pages, with [colors](colored): `page_string`.
    fn page(&mut self, who: CharacterId, text: &[u8]);
}

/// All of telling, and the world to change. What is done in the game asks for a trait that is one of
/// these, with what it needs besides. Whoever only tells or shows something asks for
/// [`Connections`], and changes nothing.
pub trait Stage: Connections + Chances {
    fn world_mut(&mut self) -> &mut World;
}

/// Text for one or many.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Line<'a> {
    /// It is sent as it is.
    Plain(&'a [u8]),
    /// It has [colors](colored).
    Colored(&'a [u8]),
}

impl<'a> Line<'a> {
    pub fn colored<T: AsRef<[u8]> + ?Sized>(text: &'a T) -> Line<'a> {
        Line::Colored(text.as_ref())
    }

    /// What is sent to somebody who sees colors, or who does not.
    pub fn sent(self, sees_colors: bool) -> Vec<u8> {
        match self {
            Line::Plain(text) => text.to_vec(),
            Line::Colored(text) => colored(text, sees_colors),
        }
    }
}

impl<'a, T: AsRef<[u8]> + ?Sized> From<&'a T> for Line<'a> {
    fn from(text: &'a T) -> Line<'a> {
        Line::Plain(text.as_ref())
    }
}

/// Those who play and are told something. Whoever writes a text is left out, but by
/// [`Audience::EvenWriters`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Audience {
    /// `send_to_all`
    Everybody,
    /// `send_to_all_regardless`
    EvenWriters,
    /// `send_to_outdoor`: whoever is in a room that is not indoors.
    Outdoors,
    /// `send_to_indoor`
    Indoors,
    /// `send_to_except`
    AllBut(CharacterId),
}

/// The text of an [`Act`]. The game and the files of the world write codes into it:
///
/// | Of who does it | Of the other one | |
/// |---|---|---|
/// | `$n` | `$N` | their name |
/// | `$m` | `$M` | him, her or it |
/// | `$s` | `$S` | his, her or its |
/// | `$e` | `$E` | he, she or it |
///
/// | Of the item | Of the other item | |
/// |---|---|---|
/// | `$o` | `$O` | the first of the words that mean it |
/// | `$p` | `$P` | its name |
/// | `$a` | `$A` | a or an |
///
/// `$T` is a text, `$F` the first word of it, `$$` is one `$`, and [colors](colored) are as
/// everywhere. A code for what is not there stands for itself.
///
/// What a player typed goes in with [`Phrase::words`], and there is no other way for it. It stays
/// apart from the text that has codes, and nobody looks for any in it: whatever a player writes,
/// it means nobody, and shows no name to somebody who does not see who that is.
///
/// ```
/// # use game::telling::Phrase;
/// let typed = String::from("$N");
/// let phrase = Phrase::from("$n says '").words(typed.as_bytes()).then("'");
/// ```
///
/// Only what is written in our own source can become one just so, and neither a text that came up
/// while the game runs nor bytes from anywhere:
///
/// ```compile_fail,E0597
/// # use game::telling::Phrase;
/// let typed = String::from("$N");
/// let phrase = Phrase::from(typed.as_str());
/// ```
/// ```compile_fail,E0277
/// # use game::telling::Phrase;
/// let typed = String::from("$N");
/// let phrase = Phrase::from(typed.as_bytes());
/// ```
///
/// The files of the world have such texts, too: the socials, and what is read in a fight. They are
/// [`WithCodes`], which only the readers of these files make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phrase(Vec<Part>);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    /// From the game: its codes are read.
    Coded(&'static [u8]),
    /// From the files of the world: the same.
    Loaded(WithCodes),
    /// From a program that somebody has written for a monster: its codes are read, too.
    Programmed(Vec<u8>),
    /// From a player: it is what it is.
    Typed(Vec<u8>),
    /// The name of an item of a kind, also if there is none in the world.
    Kind(ItemNumber),
}

impl From<&'static str> for Phrase {
    fn from(text: &'static str) -> Phrase {
        Phrase(vec![Part::Coded(text.as_bytes())])
    }
}

impl From<&WithCodes> for Phrase {
    fn from(text: &WithCodes) -> Phrase {
        Phrase(vec![Part::Loaded(text.clone())])
    }
}

impl Phrase {
    /// With more behind it.
    pub fn then(mut self, text: &'static str) -> Phrase {
        self.0.push(Part::Coded(text.as_bytes()));
        self
    }

    /// What a program has its monster type. What the program has heard a player say can be in it, and
    /// then a code in that is read as well. It shows a name, and nothing else.
    pub(crate) fn of_a_program(text: &[u8]) -> Phrase {
        Phrase(vec![Part::Programmed(text.to_vec())])
    }

    /// With something behind it that a player typed, or that somebody or something is called:
    /// `escape`. Of codes, only [colors](colored) are read in it.
    pub fn words(mut self, words: &[u8]) -> Phrase {
        self.0.push(Part::Typed(words.to_vec()));
        self
    }

    /// As for $p, but with a prototype: each reader may or may not see it.
    pub(crate) fn of_kind(mut self, kind: ItemNumber) -> Phrase {
        self.0.push(Part::Kind(kind));
        self
    }

    fn is_empty(&self) -> bool {
        self.0.iter().all(|part| match part {
            Part::Kind(_) => false,
            Part::Coded(text) => text.is_empty(),
            Part::Loaded(text) => text.as_bytes().is_empty(),
            Part::Programmed(text) | Part::Typed(text) => text.is_empty(),
        })
    }
}

/// To whom, with what or about what somebody does something: `vict_obj`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Other<'a> {
    Nothing,
    Character(CharacterId),
    Item(ItemId),
    Text(&'a [u8]),
}

/// Something that somebody does, for those who read of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act<'a> {
    pub text: Phrase,
    pub actor: CharacterId,
    pub item: Option<ItemId>,
    pub other: Other<'a>,
    /// Whoever does not see who does it reads nothing.
    pub hidden: bool,
    /// It happens to the one who is told of it: they read it also when they are not awake.
    pub felt: bool,
    /// Programs take no notice.
    pub unnoticed: bool,
}

impl<'a> Act<'a> {
    pub fn new(text: impl Into<Phrase>, actor: CharacterId) -> Act<'a> {
        Act {
            text: text.into(),
            actor,
            item: None,
            other: Other::Nothing,
            hidden: false,
            felt: false,
            unnoticed: false,
        }
    }

    pub fn with(self, item: ItemId) -> Act<'a> {
        Act {
            item: Some(item),
            ..self
        }
    }

    pub fn other(self, other: Other<'a>) -> Act<'a> {
        Act { other, ..self }
    }

    /// The other one is this character.
    pub fn towards(self, who: CharacterId) -> Act<'a> {
        self.other(Other::Character(who))
    }

    pub fn hidden(self) -> Act<'a> {
        Act {
            hidden: true,
            ..self
        }
    }

    pub fn felt(self) -> Act<'a> {
        Act { felt: true, ..self }
    }

    pub fn unnoticed(self) -> Act<'a> {
        Act {
            unnoticed: true,
            ..self
        }
    }

    fn victim(&self) -> Option<CharacterId> {
        match self.other {
            Other::Character(who) => Some(who),
            _ => None,
        }
    }
}

/// Who reads of an [`Act`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum To {
    /// Who does it: `TO_CHAR`.
    Actor,
    /// The character to whom it is done: `TO_VICT`.
    Other,
    /// Everybody else in the room: `TO_ROOM`, and `TO_NOTVICT`, which is the same.
    Room,
    /// Everybody in the world who is not in the room: `TO_WORLD_NOTVICT`.
    Elsewhere,
    /// All gods wherever they are, and the log: `TO_LOG`.
    Gods,
}

/// What a monster has seen, as it would have read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Noticed {
    pub text: Vec<u8>,
    pub actor: CharacterId,
    pub item: Option<ItemId>,
    pub other: Option<Target>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Character(CharacterId),
    Item(ItemId),
}

pub trait Telling: Connections + Sized {
    /// For one alone: `send_to_char`.
    fn tell<'a>(&mut self, who: CharacterId, line: impl Into<Line<'a>>) {
        if self.attention(who) == Attention::Away {
            return;
        }
        match line.into() {
            Line::Plain(text) => self.send(who, text),
            Line::Colored(text) => {
                let text = colored(text, self.world().sees_colors(who));
                self.send(who, &text);
            }
        }
    }

    /// For everybody in a room but these: `send_to_room` and `send_to_room_except`.
    fn tell_room<'a>(&mut self, room: RoomId, line: impl Into<Line<'a>>, but: &[CharacterId]) {
        let line = line.into();
        let people: Vec<_> = self.world().people(room).collect();
        for who in people {
            if !but.contains(&who) && self.attention(who) == Attention::Reads {
                self.tell(who, line);
            }
        }
    }

    /// For many, wherever they are.
    fn tell_all<'a>(&mut self, line: impl Into<Line<'a>>, audience: Audience) {
        let line = line.into();
        for who in self.playing() {
            let reads = match audience {
                Audience::Everybody | Audience::EvenWriters => true,
                Audience::Outdoors => self.world().outdoors(who),
                Audience::Indoors => !self.world().outdoors(who),
                Audience::AllBut(one) => who != one,
            };
            let writes = self.attention(who) == Attention::Writes;
            if reads && (!writes || audience == Audience::EvenWriters) {
                self.tell(who, line);
            }
        }
    }

    /// Somebody has come into a room, before anything else is told of it: whoever wore something
    /// that gave light or darkness reads that its magic has faded, if it met the other. Says where
    /// they were before.
    fn arrived(&mut self, entered: Entered) -> Option<RoomId> {
        for Faded { who, item, lit } in entered.faded {
            let is = self.world().item(item);
            let (Some(is), Some(looks)) = (is, Looks::new(self, who)) else {
                continue;
            };
            let light = self.world().room_of(who).map(|room| Light {
                lit,
                ..self.light(room)
            });
            let name = match sees_item(&looks, light, is.flags.has(ItemFlags::INVISIBLE)) {
                true => is.short_description.as_bytes(),
                false => b"something",
            };
            let text = Phrase::from("Some magic fades away from ").words(name);
            let act = Act::new(text.then("."), who).with(item);
            self.act(&act, To::Actor);
        }
        entered.from
    }

    /// One reads what somebody does, whoever that is and wherever they are: `act_to_char`.
    fn act_for(&mut self, act: &Act, reader: CharacterId) {
        if !act.text.is_empty() && self.world().character(act.actor).is_some() {
            show(self, act, reader, act.felt);
        }
    }

    /// Those who are meant read what somebody does, each in their own words. Nobody does who
    /// sleeps, unless they feel it, or who writes a text.
    fn act(&mut self, act: &Act, to: To) {
        let (Some(actor), false) = (self.world().character(act.actor), act.text.is_empty()) else {
            return;
        };
        let room = self.stands(act.actor);
        match to {
            To::Actor => show(self, act, act.actor, act.felt),
            To::Other => {
                if let Some(victim) = act.victim() {
                    show(self, act, victim, act.felt);
                }
            }
            To::Room => {
                let Some(room) = room else {
                    let name = actor.about().short_description.clone();
                    let text = Phrase::from("").words(name.as_bytes());
                    let text = text.then(" acting in non-existent room #-1");
                    return self.act(&Act::new(text, act.actor).hidden(), To::Gods);
                };
                let people: Vec<_> = self.world().people(room).collect();
                for who in people {
                    if who != act.actor && Some(who) != act.victim() {
                        show(self, act, who, false);
                    }
                }
            }
            To::Elsewhere => {
                let world = self.world();
                let all = world.characters().map(|(who, _)| who);
                let far = all.filter(|who| world.room_of(*who) != room);
                for who in far.collect::<Vec<_>>() {
                    if who != act.actor && Some(who) != act.victim() {
                        show(self, act, who, false);
                    }
                }
            }
            To::Gods => {
                let all = self.world().characters().map(|(who, _)| who);
                let gods = all.filter(|who| self.world().rank(*who).trust != 0);
                for who in gods.collect::<Vec<_>>() {
                    show(self, act, who, false);
                }
                let text = expand(self, act, act.actor);
                file_only(&text, |line| self.keep(line));
            }
        }
    }
}

impl<T: Connections> Telling for T {}

/// The same hearing for a room act, a greeting or a spell program.
pub fn awake(game: &impl Connections, who: CharacterId) -> bool {
    game.world().awake_during(who, game.last_words())
}

/// One of them reads it, or sees it if it is a monster with a program: `act_to_char`.
fn show(game: &mut impl Connections, act: &Act, to: CharacterId, felt: bool) {
    let attention = game.attention(to);
    let watches = game.watches(to);
    if game.world().character(to).is_none() {
        return;
    }
    let awake = awake(game, to);
    let reads = attention == Attention::Reads && (awake || felt);
    let notices = watches && awake && attention != Attention::Writes;
    if !(reads || notices) || act.hidden && !can_see(game, to, act.actor) {
        return;
    }
    let mut text = expand(game, act, to);
    text.extend(b"\n\r");
    if reads {
        game.tell(to, Line::Colored(&text));
    }
    if notices && !act.unnoticed {
        let other = match act.other {
            Other::Character(who) => Some(Target::Character(who)),
            Other::Item(item) => Some(Target::Item(item)),
            Other::Nothing | Other::Text(_) => None,
        };
        let noticed = Noticed {
            text,
            actor: act.actor,
            item: act.item,
            other,
        };
        game.noticed(to, noticed);
    }
}

enum Substitution {
    Letter(u8),
    Kind(ItemNumber),
}

/// The text for one reader: `expand_act`.
fn expand(game: &impl Connections, act: &Act, to: CharacterId) -> Vec<u8> {
    expanded(
        &act.text,
        game.world().sees_colors(to),
        |symbol| match symbol {
            Substitution::Letter(letter) => meaning(game, act, to, letter),
            Substitution::Kind(number) => game
                .world()
                .item_kinds()
                .find(number)
                .filter(|kind| crate::sight::visible_item(game, to, kind.flags))
                .map(|kind| kind.short_description.as_bytes()),
        },
    )
}

/// A god receiving an item at the menu sees its name, even without a body in a room.
pub(crate) fn delivery(text: &'static str, item: &[u8], colors: bool) -> Vec<u8> {
    let mut out = expanded(&Phrase::from(text), colors, |symbol| {
        matches!(symbol, Substitution::Letter(b'p')).then_some(item)
    });
    out.extend(b"\n\r");
    colored(&out, colors)
}

fn expanded<'a>(
    phrase: &Phrase,
    sees_colors: bool,
    code: impl Fn(Substitution) -> Option<&'a [u8]>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut has_colors = false;
    for part in &phrase.0 {
        let text = match part {
            Part::Coded(text) => *text,
            Part::Loaded(text) => text.as_bytes(),
            Part::Programmed(text) => text,
            Part::Kind(number) => {
                let words = code(Substitution::Kind(*number)).unwrap_or(b"something");
                out.extend_from_slice(words);
                continue;
            }
            Part::Typed(words) => {
                out.extend_from_slice(words);
                continue;
            }
        };
        let mut at = 0;
        while at < text.len() {
            let (sign, next) = sign(text, at);
            at = next;
            match sign {
                Sign::Byte(byte) => out.push(byte),
                Sign::Code(letter) => match code(Substitution::Letter(letter)) {
                    Some(meant) => out.extend_from_slice(meant),
                    None => out.extend_from_slice(&[b'$', letter]),
                },
                Sign::Color(plane, letter) => {
                    if sees_colors {
                        let color = code_in_act(plane, letter).unwrap_or_default();
                        out.extend_from_slice(color.as_bytes());
                        has_colors = true;
                    }
                }
                Sign::CutOff => has_colors |= sees_colors,
            }
        }
    }
    if let Some(first) = out.first_mut() {
        first.make_ascii_uppercase();
    }
    if has_colors {
        out.extend_from_slice(NORMAL.as_bytes());
    }
    out
}

/// What a code means to one reader, or nothing if there is no such code, or nobody and nothing
/// that it could mean.
fn meaning<'a>(
    game: &'a impl Connections,
    act: &'a Act,
    to: CharacterId,
    letter: u8,
) -> Option<&'a [u8]> {
    // A capital letter is about the other one.
    let who = match letter {
        b'N' | b'M' | b'S' | b'E' => act.victim()?,
        _ => act.actor,
    };
    let item = match (letter, act.other) {
        (b'O' | b'P' | b'A', Other::Item(item)) => Some(item),
        (b'O' | b'P' | b'A', _) => None,
        _ => act.item,
    };
    let text = match act.other {
        Other::Text(text) => Some(text),
        _ => None,
    };
    Some(match letter {
        b'n' | b'N' => name(game, who, to),
        b'm' | b'M' => pronoun(game, who, ["it", "him", "her"]),
        b's' | b'S' => pronoun(game, who, ["its", "his", "her"]),
        b'e' | b'E' => pronoun(game, who, ["it", "he", "she"]),
        b'o' | b'O' => item_name(game, item?, to, true),
        b'p' | b'P' => item_name(game, item?, to, false),
        b'a' | b'A' => article(game, item?),
        b'T' => text?,
        b'F' => first_letters(text?),
        _ => return None,
    })
}

/// What somebody is called by one who reads of them: `PERS`.
pub fn name(view: &impl View, who: CharacterId, to: CharacterId) -> &[u8] {
    match view.world().character(who) {
        Some(one) if can_see(view, to, who) => one.about().short_description.as_bytes(),
        _ => b"someone",
    }
}

/// In a column that has so many letters at least.
pub(crate) fn padded(line: &mut Vec<u8>, word: &[u8], width: usize) {
    line.extend(word);
    line.resize(line.len() + width.saturating_sub(word.len()), b' ');
}

/// Of the three words the one for nobody's, a male or a female.
pub(crate) fn pronoun(
    view: &impl View,
    who: CharacterId,
    words: [&'static str; 3],
) -> &'static [u8] {
    let sex = view.world().numbers_of(who).map(|numbers| numbers.sex);
    let word = match sex.unwrap_or_default() {
        0 => words[0],
        1 => words[1],
        _ => words[2],
    };
    word.as_bytes()
}

/// What an item is called by one who reads of it: `OBJS`. Or the first word that means it: `OBJN`.
pub(crate) fn item_name(view: &impl View, item: ItemId, to: CharacterId, word: bool) -> &[u8] {
    match view.world().item(item) {
        Some(one) if can_see_item(view, to, item) => match word {
            true => first_letters(one.name.as_bytes()),
            false => one.short_description.as_bytes(),
        },
        _ => b"something",
    }
}

/// `SANA`. What has no name gets "an".
fn article(view: &impl View, item: ItemId) -> &'static [u8] {
    let item = view.world().item(item);
    let first = item.and_then(|item| item.name.as_bytes().first());
    match first {
        Some(first) if !b"aeiouyAEIOUY".contains(first) => b"a",
        _ => b"an",
    }
}
