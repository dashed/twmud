//! What a save says of a character. Each type has its parts in the order of the file, and each
//! number has the width that it has there.

use super::note::Change;
use super::pass::{List, Part, Pass, fields, pass_all, record, then};
use super::text::{LongText, Private, ShortText};

record! {
    /// A character, as `write_player` in db.player.c writes them: without what their effects and
    /// the items that they wear add. The items and the aliases are in parts of their own.
    pub struct Character {
        pub tongues: Tongues,
        /// What the inn asked for the last time.
        pub rent: i32,
        pub names: Names,
        pub password: Private,
        pub times: Times,
        /// The number of the town that they come from.
        pub home: i32,
        /// Where they left the game: the number of a room, or -2 for no inn.
        pub room: i32,
        pub body: Body,
        /// A bit for each class.
        pub classes: u16,
        pub levels: Levels,
        pub race: i16,
        pub abilities: Abilities,
        pub points: Points,
        pub alignment: i32,
        /// How often they can still practice.
        pub practices: i8,
        /// What they have switched on, and what gods have.
        pub flags: u32,
        /// The level from which others see them.
        pub invisible: i8,
        /// 0 for a mortal.
        pub trust: i8,
        pub skills: Skills,
        /// Not used: the server works them out from effects and items at each login.
        pub saving_throws: [i16; 5],
        pub conditions: Conditions,
        pub effects: Effects,
        pub poofs: Poofs,
        /// Whether the character may be deleted.
        pub deletion: i16,
        pub prompt: ShortText,
        pub guild: Guild,
        /// Those that they do not listen to.
        pub channels: i32,
        /// Where they played from.
        pub host: Private,
        pub death: Option<Death>,
        /// The hit points at which they flee.
        pub wimpy: i16,
        pub youth: Youth,
        pub guild_papers: GuildPapers,
        pub god: God,
        /// The kinds of messages that a god reads.
        pub log: i32,
        pub kills: Kills,
        /// By which of two rules hit points grow.
        pub hit_point_rule: i32,
        /// How often their line dropped.
        pub dropped: u16,
    }
}

record! {
    pub struct Names {
        pub name: LongText,
        pub short_description: LongText,
        pub description: LongText,
        pub title: LongText,
    }
}

record! {
    /// In seconds: two of them since 1970, and how long they played.
    pub struct Times {
        pub birth: i32,
        pub played: i32,
        /// When the character was saved for the last time.
        pub logon: i32,
    }
}

record! {
    pub struct Body {
        pub weight: u8,
        pub height: u8,
        pub sex: i8,
    }
}

record! {
    /// For each class.
    pub struct Levels {
        pub now: [u8; 16],
        /// The highest that they ever had.
        pub highest: [u8; 16],
    }
}

record! {
    pub struct Abilities {
        pub strength: i8,
        /// For those with a strength of 18: up to 100.
        pub more_strength: i8,
        pub intelligence: i8,
        pub wisdom: i8,
        pub dexterity: i8,
        pub constitution: i8,
        pub charisma: i8,
    }
}

record! {
    pub struct Points {
        pub mana: i16,
        pub more_mana: i16,
        pub hit: i32,
        pub most_hit: i32,
        pub movement: i16,
        pub more_movement: i16,
        /// Not used: the server works it out at each login.
        pub armor: i16,
        pub gold: i32,
        pub bank: i32,
        pub experience: u32,
        pub hit_bonus: i16,
        pub damage_bonus: i16,
        /// What is added to the sides of the dice of the bare hands, and to their number.
        pub hand_sides: i32,
        pub hand_dice: i32,
        pub hero: i32,
    }
}

record! {
    pub struct Conditions {
        pub drunk: i8,
        pub full: i8,
        pub thirst: i8,
    }
}

record! {
    /// What the others see when a god comes and goes.
    pub struct Poofs {
        /// Which of the two the god has set.
        pub set: i8,
        pub arrival: ShortText,
        pub departure: ShortText,
    }
}

record! {
    pub struct Guild {
        pub number: u8,
        pub level: i8,
    }
}

record! {
    /// The last death, which a resurrection undoes.
    pub struct Death {
        /// The class that lost a level.
        pub class: i8,
        pub level: u8,
        pub experience: u32,
    }
}

record! {
    pub struct Youth {
        pub mother: i8,
        pub father: i8,
        pub upbringing: i32,
        pub age_12: i8,
        pub age_13: i8,
        pub age_14: i8,
    }
}

record! {
    pub struct GuildPapers {
        pub number: i32,
        pub flags: i32,
        pub spare: i32,
    }
}

record! {
    pub struct God {
        pub position: i32,
        /// A bit for each group of commands.
        pub commands: u32,
    }
}

record! {
    pub struct Kills {
        pub flags: i32,
        pub count: i32,
        /// How often they were killed by a player.
        pub killed: i32,
    }
}

record! {
    pub struct Skill {
        /// In percent, 0 for not at all.
        pub learned: u8,
        pub recognised: bool,
    }
}

record! {
    /// What a spell does to the character for a while.
    pub struct Effect {
        /// The number of the spell.
        pub spell: i16,
        /// In hours of the game.
        pub duration: i16,
        pub modifier: i32,
        /// What the modifier is added to: `APPLY_*` in structs.h.
        pub applies_to: i8,
        /// The flags that it gives, as a number with a sign.
        pub flags: i32,
    }
}

record! {
    pub struct ItemEffect {
        pub applies_to: i16,
        pub modifier: i32,
    }
}

record! {
    /// An item: [`Items`] knows where it is.
    pub struct Item {
        /// Of its kind, or [`Item::OF_NO_KIND`]. No file of the world may have it.
        pub number: u16,
        pub kind: i8,
        pub wear: i32,
        pub values: [i32; 4],
        pub flags: u32,
        pub weight: i32,
        pub timer: i32,
        pub rent: i32,
        pub level: i32,
        pub durability: i32,
        pub encumbrance: i32,
        pub no_loot: i32,
        pub name: LongText,
        pub short_description: LongText,
        pub description: LongText,
        pub action_description: LongText,
        place,
        pub effects: [ItemEffect; 5],
    }
}

impl Item {
    /// The number of an item that was made in the game, such as a heap of coins.
    pub const OF_NO_KIND: u16 = u16::MAX;
}

record! {
    /// Where an item is, in the numbers of the file.
    pub struct Place {
        /// Where it is worn, or -1.
        pub position: i16,
        /// The number that the file gave to what it is in, or 0.
        pub owner: i16,
        /// The number that the file gives to it: they count from 1.
        pub own: i16,
    }
}

/// Which tongues they speak, or once did: nothing in the game asks for them any more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tongues(pub [u8; Tongues::ALL]);

impl Tongues {
    pub const ALL: usize = 20;
    /// The file has a byte more. The first servers wrote whatever was next in their memory, and the
    /// later ones write 0.
    const IN_FILE: usize = Tongues::ALL + 1;
}

impl Part for Tongues {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mark = through.here();
        let mut count = Tongues::IN_FILE as i32;
        count.pass(through)?;
        if count < 0 {
            return Err(through.below_none(mark, count));
        }
        let count = count as usize;
        let known = if count < Tongues::ALL {
            count
        } else {
            Tongues::ALL
        };
        through.bytes(&mut self.0[..known])?;
        let last = through.here();
        let mut others = vec![0; Tongues::IN_FILE - Tongues::ALL];
        through.run(count - known, &mut others)?;
        if count != Tongues::IN_FILE {
            through.change(mark, Change::Tongues { count });
        } else if others[0] != 0 {
            through.change(last, Change::NoTongue);
        }
        Ok(())
    }
}

/// By their numbers. The file has them up to the last one that is not 0, and so has this.
///
/// ```compile_fail,E0423
/// let skills = savefile::Skills(vec![savefile::Skill::default()]);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skills(Vec<Skill>);

impl Skills {
    /// `MAX_SKILLS` in structs.h.
    pub const MOST: usize = 490;

    pub fn get(&self, number: usize) -> Skill {
        if number < self.0.len() {
            self.0[number].clone()
        } else {
            Skill::default()
        }
    }
}

/// See [`Skills::new`].
impl FromIterator<Skill> for Skills {
    fn from_iter<I: IntoIterator<Item = Skill>>(skills: I) -> Skills {
        Skills::new(skills.into_iter().take(Skills::MOST).collect())
    }
}

impl Skills {
    /// From all of them in order. Those from [`Skills::MOST`] on are left out: there are none.
    pub fn new(skills: Vec<Skill>) -> Skills {
        let mut skills = Skills(skills);
        skills.end_with_the_last();
        skills
    }

    /// Leaves out those that there are no skills for, and then all that are 0 at the end.
    fn end_with_the_last(&mut self) {
        let mut length = self.0.len();
        if length > Skills::MOST {
            length = Skills::MOST;
        }
        while length > 0 && self.0[length - 1].is_none() {
            length -= 1;
        }
        self.0.resize(length, Skill::default());
    }
}

impl Skill {
    fn is_none(&self) -> bool {
        self.learned == 0 && !self.recognised
    }
}

/// Those that there are no skills for are read, and forgotten.
impl List for Skills {
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop> {
        if n < Skills::MOST {
            self.0.pass_nth(n, through)
        } else {
            Skill::default().pass(through)
        }
    }
}

impl Part for Skills {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mark = through.here();
        let mut count = self.0.len() as u16; // At most Skills::MOST.
        count.pass(through)?;
        let count = usize::from(count);
        pass_all(self, count, through)?;
        if count > Skills::MOST {
            let count = count - Skills::MOST;
            through.change(mark, Change::LeftOut { count });
        }
        self.end_with_the_last();
        Ok(())
    }
}

/// From the newest to the oldest. A login turns them round.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Effects(pub Vec<Effect>);

/// A byte before each says that one more comes, and a 0 ends them.
impl Part for Effects {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut more = Ok(true);
        let mut n = 0;
        while let Ok(true) = more {
            more = self.pass_if_any(n, through);
            n += 1;
        }
        match more {
            Ok(_) => Ok(()),
            Err(stop) => Err(stop),
        }
    }
}

impl Effects {
    /// Says whether there was one at `n`.
    fn pass_if_any<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<bool, P::Stop> {
        let mut any = n < self.0.len();
        any.pass(through)?;
        if any {
            self.0.pass_nth(n, through)?;
        }
        Ok(any)
    }
}

/// A byte before it says whether there is one.
impl Part for Option<Death> {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let (mut any, mut death) = match self {
            Some(death) => (true, death.clone()),
            None => (false, Death::default()),
        };
        any.pass(through)?;
        *self = None;
        if any {
            death.pass(through)?;
            *self = Some(death);
        }
        Ok(())
    }
}

/// Another line for a word that a player types. Neither is empty, and the word is not `!`, which
/// the C++ server has where there is no alias.
///
/// ```compile_fail,E0451
/// use savefile::{Alias, ShortText};
///
/// let alias = Alias { word: ShortText::default(), line: ShortText::default() };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alias {
    word: ShortText,
    line: ShortText,
}

impl Alias {
    pub fn new(word: ShortText, line: ShortText) -> Option<Alias> {
        let is_the_mark = word.as_bytes().len() == 1 && word.as_bytes()[0] == b'!';
        if word.is_empty() || is_the_mark || line.is_empty() {
            return None;
        }
        Some(Alias { word, line })
    }

    pub fn word(&self) -> &ShortText {
        &self.word
    }

    pub fn line(&self) -> &ShortText {
        &self.line
    }
}

/// At most [`Aliases::MOST`].
///
/// ```compile_fail,E0423
/// let aliases = savefile::Aliases(Vec::new());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Aliases(Vec<Alias>);

impl Aliases {
    /// `MAX_ALIAS_SAVE` in structs.h.
    pub const MOST: usize = 20;

    /// Gives the alias back if there is no room for it.
    pub fn add(&mut self, alias: Alias) -> Result<(), Alias> {
        if self.0.len() == Aliases::MOST {
            return Err(alias);
        }
        self.0.push(alias);
        Ok(())
    }

    pub fn iter(&self) -> std::slice::Iter<'_, Alias> {
        self.0.iter()
    }
}

impl List for Aliases {
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop> {
        through.nth(n);
        let is_new = n >= self.0.len();
        let mut word = ShortText::default();
        let mut line = ShortText::default();
        if !is_new {
            word = self.0[n].word.clone();
            line = self.0[n].line.clone();
        }
        through.next("word");
        let mark = through.here();
        word.pass(through)?;
        through.next("line");
        line.pass(through)?;
        if is_new {
            match Alias::new(word, line) {
                Some(alias) => self.0.push(alias),
                None => through.change(mark, Change::NoAlias),
            }
        }
        Ok(())
    }
}

impl Part for Aliases {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut count = self.0.len() as u8; // At most Aliases::MOST.
        through.next("count");
        let mark = through.here();
        count.pass(through)?;
        let count = usize::from(count);
        if count <= Aliases::MOST {
            return pass_all(self, count, through);
        }
        pass_all(self, Aliases::MOST, through)?;
        let count = count - Aliases::MOST;
        through.change(mark, Change::LeftOut { count });
        Ok(())
    }
}
