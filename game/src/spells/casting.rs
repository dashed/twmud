//! One cast, from the line that somebody types to what it has cost them: `do_cast` in
//! spell_parser.c, and `do_sing` in skills.c, which is the same for songs.
//!
//! [`cast`] is all of it. Inside, each step can only be reached from the one before it, and uses it
//! up, so that nobody pays twice or not at all, and no spell works before the words are said:
//!
//! | | From here on | Or it ends here, |
//! |---|---|---|
//! | `Wish` | there is a spell of this name, and they may cast it | [refused](Refusal): nothing has happened |
//! | `Cast` | the words are said, and they have to wait | |
//! | `Focused` | they kept their concentration | lost, for half the price |
//! | `Price` | the spell has done what it does, once | |
//!
//! From outside there is only [`cast`]: nobody can say what one costs, or that one is over.
//!
//! ```
//! use game::spells::casting::cast;
//! ```
//! ```compile_fail,E0603
//! use game::spells::casting::Price;
//! ```
//! ```compile_fail,E0603
//! use game::spells::casting::Focused;
//! ```
//!
//! `spec/casting.spock` proves what each end costs, and drives this and the C++ server through the
//! same casts. What a spell does, who hears what, and whose mana it is are not here: a [`Scene`]
//! does what this part says.

use rules::position::Position;

use crate::class::{Class, ClassSet};
use crate::commands::first_that_counts;
use crate::random::Random;
use crate::skills::{Known, Learner, Skill, Targets};
use crate::telling::{Act, Connections, Phrase, Telling, To};
use crate::world::live::CharacterId;

use super::target::{Around, Target, find};

#[cfg(kani)]
mod proofs;

/// The two ways to cast with one's voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Art {
    /// `cast`
    Magic,
    /// `sing`, for bards.
    Song,
}

/// What of somebody counts when they cast.
#[derive(Clone, Debug)]
pub struct Caster {
    /// A god, or a monster that is like one. Most of the rules are not for them.
    pub is_god: bool,
    pub learner: Learner,
    /// Whether they can know any spells or skills. No monster does but those that a god taught.
    pub has_skills: bool,
    pub position: Position,
    pub mana: i32,
    /// A monster under a charm.
    pub is_charmed: bool,
    /// Somebody else is in the monster: a god, who can cast in spite of the charm.
    pub is_a_gods: bool,
    /// Whether they have a mouth and hands: a player, or a monster of such a race.
    pub is_humanoid: bool,
    /// They wield something, and hold something in the other hand.
    pub hands_are_full: bool,
    /// The spells in the book that they hold.
    pub pages: Vec<Skill>,
    pub silence: Option<Silence>,
    /// Whether the room is a peaceful one.
    pub in_peace: bool,
}

/// Why somebody cannot make a sound: `apply_soundproof`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// They are under a spell.
    Theirs,
    /// Of the room, for all but gods.
    Around,
}

/// Why nothing is cast. Whoever tried reads [why](Refusal::text), and may try again at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// They only sing. Everybody around reads that.
    NoWords,
    Charmed,
    WrongForm,
    /// This class counts for them, and it knows no magic.
    WrongClass(Class),
    Silence(Silence),
    /// There is nothing behind the command.
    NoSpell,
    NoQuotes,
    /// There is nothing between the quotes.
    EmptyQuotes,
    /// They cannot know any spell. They read nothing.
    NoSkills,
    /// No spell has this name. It is one of five answers.
    Unknown(u8),
    Position(Position),
    NotLearned,
    InPeace,
    /// The spell is for those with a single class.
    TooManyClasses,
    NoMana,
    HandsFull,
}

impl Refusal {
    pub fn text(self, art: Art) -> &'static str {
        use Art::{Magic, Song};
        use Refusal::*;
        match (self, art) {
            (NoWords, _) => "You raise your clear (?) voice towards the sky.\n\r",
            (Charmed, Magic) => "You're not even a monkey!\n\r",
            (Charmed, Song) => "You're a charmed mob, and you wanna sing!?!\n\r",
            (WrongForm, _) => "Sorry, you don't have the right form for that.\n\r",
            (WrongClass(class), _) => match class {
                Class::Warrior => "Think you had better stick to fighting...\n\r",
                Class::Thief => "Think you should stick to robbing and killing...\n\r",
                Class::Bard => "Think you should stick to rock and roll...\n\r",
                Class::Ranger => "Think you should stick to whistling in the woods...\n\r",
                Class::Psionicist => "You couldn't carry a tune in a bucket!\n\r",
                Class::Druid => "Which type of plant have you been smoking!\n\r",
                Class::Paladin => "You should have been a choir boy - No Chance!\n\r",
                Class::Shifter => "Try shifting into Pavorati first!\n\r",
                Class::Monk => "Nahhhh - Singing is way too much fun!\n\r",
                Class::Mage => "You can barely chant - and you want to sing?\n\r",
                Class::Cleric => "You should probably just stick to hymns!\n\r",
            },
            (Silence(self::Silence::Theirs), _) => "You are silenced, you can't make a sound!\n\r",
            (Silence(self::Silence::Around), _) => {
                "You are in a silence zone, you can't make a sound!\n\r"
            }
            (NoSpell, _) => "Cast which what where?\n\r",
            (NoQuotes, Magic) => "Magic must always be enclosed by the holy magic symbols : '\n\r",
            (NoQuotes, Song) => "Lyrics should be encased by the musical symbols : '\n\r",
            (EmptyQuotes, Magic) => "Your lips do not move, no magic appears.\n\r",
            (EmptyQuotes, Song) => "Your lips do not move, no melody is heard.\n\r",
            (NoSkills, _) => "",
            (Unknown(_), Song) => "Maybe you should stick to humming.. or mumbling.\n\r",
            (Unknown(answer), Magic) => match answer {
                1 => "Bylle Grylle Grop Gryf???\n\r",
                2 => "Olle Bolle Snop Snyf?\n\r",
                3 => "Olle Grylle Bolle Bylle?!?\n\r",
                4 => "Gryffe Olle Gnyffe Snop???\n\r",
                _ => "Bolle Snylle Gryf Bylle?!!?\n\r",
            },
            (Position(position), _) => match (position, art) {
                (self::Position::Sleeping, Magic) => "You dream about great magical powers.\n\r",
                (self::Position::Sleeping, Song) => "You sing in your sleep.\n\r",
                (self::Position::Resting, Magic) => {
                    "You can't concentrate enough while resting.\n\r"
                }
                (self::Position::Resting, Song) => "You're too relaxed to carry a tune.\n\r",
                (self::Position::Sitting, _) => "You can't do this sitting!\n\r",
                (self::Position::Fighting, Magic) => {
                    "Impossible! You can't concentrate enough!.\n\r"
                }
                (self::Position::Fighting, Song) => "Uhm. You're a bit busy to play right now.\n\r",
                _ => "It seems like you're in pretty bad shape!\n\r",
            },
            (NotLearned, _) => "Sorry, you can't do that.\n\r",
            (InPeace, Magic) => "Impolite magic is banned here.\n\r",
            (InPeace, Song) => "Do you like rotten eggs and vegatables?\n\r",
            (TooManyClasses, _) => "You are too diversified to cast that spell!\n\r",
            (NoMana, Magic) => "You can't summon enough energy to cast the spell.\n\r",
            (NoMana, Song) => "You can't summon enough mana to play.\n\r",
            (HandsFull, _) => "Cast without a hand free? HOW?\n",
        }
    }
}

impl Caster {
    fn has_page(&self, spell: Skill) -> bool {
        self.pages.contains(&spell)
    }

    /// Why this one cannot cast at all.
    fn refusal(&self, art: Art) -> Option<Refusal> {
        let class = self.learner.classes.best_for_magic();
        let knows_none = match art {
            Art::Magic => matches!(class, Class::Warrior | Class::Thief | Class::Bard),
            Art::Song => class != Class::Bard,
        };
        if self.is_charmed && !(art == Art::Magic && self.is_a_gods) {
            Some(Refusal::Charmed)
        } else if !self.is_humanoid {
            Some(Refusal::WrongForm)
        } else if knows_none && !self.is_god {
            Some(Refusal::WrongClass(class))
        } else {
            self.silence.map(Refusal::Silence)
        }
    }
}

/// What stands between quotes, in small letters, and what comes behind them.
fn quoted(line: &[u8]) -> Option<(Vec<u8>, &[u8])> {
    let line = line.strip_prefix(b"'")?;
    let end = line.iter().position(|byte| *byte == b'\'')?;
    Some((line[..end].to_ascii_lowercase(), &line[end + 1..]))
}

fn without_spaces(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|byte| *byte != b' ');
    &line[start.unwrap_or(line.len())..]
}

/// Somebody can cast this spell, if there is something to cast it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
struct Wish<'a> {
    art: Art,
    spell: Skill,
    /// What stands behind the name of the spell.
    rest: &'a [u8],
}

impl<'a> Wish<'a> {
    /// What somebody wants who typed `line` behind the command. For a word that means no spell,
    /// `cast` draws which answer they get.
    fn new(
        art: Art,
        caster: &Caster,
        line: &'a [u8],
        random: &mut impl Random,
    ) -> Result<Wish<'a>, Refusal> {
        if art == Art::Song && line.is_empty() {
            return Err(Refusal::NoWords);
        }
        if let Some(refusal) = caster.refusal(art) {
            return Err(refusal);
        }
        let line = without_spaces(line);
        if art == Art::Magic && line.is_empty() {
            return Err(Refusal::NoSpell);
        }
        let (name, rest) = quoted(line).ok_or(Refusal::NoQuotes)?;
        if name.is_empty() {
            return Err(Refusal::EmptyQuotes);
        }
        if art == Art::Magic && !caster.has_skills {
            return Err(Refusal::NoSkills);
        }
        let spell = Skill::named(&name).filter(|spell| spell.terms().is_cast);
        let Some(spell) = spell else {
            return Err(Refusal::Unknown(match art {
                Art::Magic => random.number(1, 5) as u8,
                Art::Song => 0,
            }));
        };
        let terms = spell.terms();
        let has_page = art == Art::Magic && caster.has_page(spell);
        if caster.position < terms.position {
            Err(Refusal::Position(caster.position))
        } else if !caster.is_god && !spell.is_open_to(&caster.learner.classes) && !has_page {
            Err(Refusal::NotLearned)
        } else if terms.targets.has(Targets::VIOLENT) && caster.in_peace {
            Err(Refusal::InPeace)
        } else {
            let rest = without_spaces(rest);
            Ok(Wish { art, spell, rest })
        }
    }

    /// They say the words, on whatever they have found to cast it on.
    fn say(self, caster: &Caster) -> Result<Cast, Refusal> {
        let Wish { art, spell, .. } = self;
        let terms = spell.terms();
        let is_magic = art == Art::Magic;
        let needs_a_hand = spell != Skill::WordOfRecall && !caster.has_page(spell);
        if is_magic && terms.targets.has(Targets::PURE_CLASS) && !caster.learner.classes.is_pure() {
            Err(Refusal::TooManyClasses)
        } else if !caster.is_god && caster.mana < i32::from(terms.mana) {
            Err(Refusal::NoMana)
        } else if is_magic && needs_a_hand && caster.hands_are_full {
            Err(Refusal::HandsFull)
        } else {
            let is_god = caster.is_god;
            Ok(Cast { art, spell, is_god })
        }
    }
}

/// The words are said.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "what was begun has an end"]
struct Cast {
    art: Art,
    spell: Skill,
    is_god: bool,
}

impl Cast {
    /// For how many pulses there is no other command: not at all for a god. Who has to wait, the
    /// caster or whoever has them under a charm, is the same for all commands: `WAIT_STATE`.
    fn wait(&self) -> Option<u8> {
        (!self.is_god).then_some(self.spell.terms().wait)
    }

    /// Whether they keep their concentration, with a [chance](Skill::chance) in percent. Of 101
    /// times it fails once at least. Gods do not fail, nor does who reads it from a page.
    fn concentrate(
        self,
        chance: i32,
        has_page: bool,
        random: &mut impl Random,
    ) -> Result<Focused, Price> {
        let Cast { art, spell, is_god } = self;
        let from_a_page = art == Art::Magic && has_page;
        if is_god || from_a_page || random.number(1, 101) <= chance {
            Ok(Focused { art, spell, is_god })
        } else {
            Err(match art {
                Art::Magic => Price {
                    mana: i32::from(spell.terms().mana) / 2,
                    page: None,
                    teaches: Some(spell),
                },
                Art::Song => Price::NOTHING,
            })
        }
    }
}

/// How a cast ends that they could concentrate on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum End {
    /// It was meant for somebody who is dead.
    Fizzled,
    /// No magic works in this room.
    Faded,
    Done,
}

/// They did not lose their concentration, so the spell can do what it does.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "what was begun has an end"]
struct Focused {
    art: Art,
    spell: Skill,
    is_god: bool,
}

impl Focused {
    /// What it costs, now that it is over. `has_page` is whether they hold a book with the spell
    /// *now*: some spells take it from them, and then they pay as everybody does.
    fn end(self, end: End, has_page: bool) -> Price {
        let Focused { art, spell, is_god } = self;
        match (art, end) {
            // Nobody pays for songs. They only need to have the mana.
            (Art::Song, _) | (Art::Magic, End::Fizzled) => Price::NOTHING,
            (Art::Magic, End::Faded | End::Done) if has_page => Price {
                mana: 0,
                page: Some(spell),
                teaches: None,
            },
            (Art::Magic, End::Faded | End::Done) => Price {
                mana: if is_god { 0 } else { spell.terms().mana.into() },
                page: None,
                teaches: Some(spell),
            },
        }
    }
}

/// The page of a book with a spell: how often it can still be read. From 1000 on it lasts forever.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Page(pub i32);

impl Page {
    /// What is left when it was read once more, or nothing: then it goes blank. `UpdateBook`.
    pub fn read(self) -> Option<Page> {
        let left = if self.0 < 1000 {
            self.0.saturating_sub(1)
        } else {
            self.0
        };
        (left > 0).then_some(Page(left))
    }
}

/// What a cast costs whoever cast it. There is no other way to get one than to end a cast.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "somebody has to pay for it"]
struct Price {
    mana: i32,
    /// The page of their book that is used once more.
    page: Option<Skill>,
    /// What they may get better at by this.
    teaches: Option<Skill>,
}

impl Price {
    const NOTHING: Price = Price {
        mana: 0,
        page: None,
        teaches: None,
    };

    fn take_from<S: Scene>(self, scene: &mut S) {
        scene.takes_mana(self.mana);
        if let Some(spell) = self.page {
            scene.reads_page(spell);
        }
        if let Some(spell) = self.teaches {
            scene.has_used(spell);
        }
    }
}

/// What the game around it does for a cast.
pub trait Scene: Connections + Around {
    /// Where random numbers come from.
    fn random(&mut self) -> &mut impl Random;

    /// The one who casts, as they are now.
    fn caster(&self) -> Caster;

    /// How well they know a spell.
    fn known(&self, spell: Skill) -> Known;

    fn is_dead(&self, who: CharacterId) -> bool;

    /// No magic works in this room. Gods do not ask.
    fn is_magic_free(&self) -> bool;

    /// The classes of anybody.
    fn classes_of(&self, who: CharacterId) -> ClassSet;

    /// They get no other command for so many pulses: `WAIT_STATE`.
    fn waits(&mut self, pulses: u8);

    /// The spell does what it does, at the level that they have in their best class for magic.
    /// `argument` is all that was typed behind its name.
    fn works(&mut self, art: Art, spell: Skill, on: Target, argument: &[u8]);

    fn takes_mana(&mut self, mana: i32);

    /// A page with this spell in the book that they hold is [read](Page::read) once more.
    fn reads_page(&mut self, spell: Skill);

    /// They [learn](Skill::learn) from what they did, or not.
    fn has_used(&mut self, spell: Skill);
}

/// Somebody types `cast` or `sing`, and `line` behind it.
pub fn cast<S: Scene>(scene: &mut S, art: Art, line: &[u8]) {
    if let Err(why) = try_to(scene, art, line) {
        scene.tell(scene.myself(), why);
    }
}

/// `say_spell` in spell_parser.c. Those of just the same classes hear the name of the spell, and
/// all others only its [words](Skill::magic_words). Everybody knows a song.
fn say<S: Scene>(scene: &mut S, art: Art, spell: Skill) {
    let me = scene.myself();
    let name = spell.terms().name;
    if art == Art::Song {
        let own = Phrase::from("You raise your voice to the sky and sing '").then(name);
        let others = Phrase::from("$n sings the song '").then(name);
        scene.act(&Act::new(own.then("'."), me), To::Actor);
        scene.act(&Act::new(others.then("'."), me), To::Room);
        return;
    }
    let Some(room) = scene.world().room_of(me) else {
        return;
    };
    let others: Vec<_> = scene
        .world()
        .people(room)
        .filter(|who| *who != me)
        .collect();
    let words = spell.magic_words();
    for who in others {
        let begun = Phrase::from("$n utters the words, '");
        let said = match scene.classes_of(who) == scene.classes_of(me) {
            true => begun.then(name),
            false => begun.words(words.as_bytes()),
        };
        scene.act(&Act::new(said.then("'"), me).towards(who), To::Other);
    }
}

/// The whole cast, or why there is none.
fn try_to<S: Scene>(scene: &mut S, art: Art, line: &[u8]) -> Result<(), &'static str> {
    let caster = scene.caster();
    let wish = Wish::new(art, &caster, line, scene.random()).map_err(|refusal| {
        if refusal == Refusal::NoWords {
            let warning = "SEEK SHELTER AT ONCE! $n has begun to sing.";
            scene.act(&Act::new(warning, scene.myself()).hidden(), To::Room);
        }
        refusal.text(art)
    })?;
    let (spell, argument) = (wish.spell, wish.rest);
    let (name, _) = first_that_counts(argument);
    let name = Some(name.as_slice()).filter(|name| !name.is_empty());
    let target = find(spell.terms().targets, name, scene).map_err(|no| no.text())?;
    let begun = wish.say(&caster).map_err(|refusal| refusal.text(art))?;
    say(scene, art, spell);
    if let Some(pulses) = begun.wait() {
        scene.waits(pulses);
    }

    let chance = spell.chance(scene.known(spell), &caster.learner);
    let has_page = caster.has_page(spell);
    let price = match begun.concentrate(chance, has_page, scene.random()) {
        Ok(focused) => {
            let end = release(scene, art, spell, target, argument);
            // Some spells take the book out of their hands.
            focused.end(end, scene.caster().has_page(spell))
        }
        Err(price) => {
            scene.tell(scene.myself(), "You lost your concentration!\n\r");
            price
        }
    };
    price.take_from(scene);
    Ok(())
}

/// They have kept their concentration, and the spell works if nothing is in its way.
fn release<S: Scene>(
    scene: &mut S,
    art: Art,
    spell: Skill,
    target: Target,
    argument: &[u8],
) -> End {
    let me = scene.myself();
    if let Target::Character(who) = target
        && scene.is_dead(who)
    {
        scene.tell(me, "The magic fizzles against the dead body\n");
        return End::Fizzled;
    }
    scene.tell(me, "Ok.\n\r");
    if scene.is_magic_free() && !scene.caster().is_god {
        if let Some(room) = scene.world().room_of(me) {
            scene.tell_room(room, "The magic fades away.\n\r", &[]);
        }
        return End::Faded;
    }
    scene.works(art, spell, target, argument);
    End::Done
}
