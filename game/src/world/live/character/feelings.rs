//! Whom a monster cannot stand, and of whom it is afraid. Only here is that written, together with
//! the flag that lets the monster act on it: Opinion.c.
//!
//! A monster remembers people in person, and besides that what others are like. Two questions about
//! somebody in person have nothing to do with each other here:
//!
//! - whether it remembers them, which is what comes and goes with them;
//! - whether it hates or fears them now, which it does not while it is paralysed.
//!
//! The original asked the second before it took somebody off a list, so whoever was paralysed at that
//! moment kept them: patch 0173.

use super::super::super::flags::{AffectFlags, MonsterFlags};
use super::super::super::number::MonsterNumber;
use super::super::super::text::Text;
use super::{Character, CharacterId, Kind, World};
use crate::class::ClassSet;

/// Of whom somebody thinks ill: `struct opinion`, with the bits of `hatefield` or `fearfield` that
/// say which of its numbers count.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dislikes {
    pub sex: Option<i32>,
    pub race: Option<i32>,
    /// A set of classes, as bits.
    pub class: Option<u16>,
    /// Those whose alignment is below this.
    pub evil: Option<i32>,
    /// Those whose alignment is above this.
    pub good: Option<i32>,
    /// A kind of monster, by its number.
    pub kind: Option<i32>,
    /// Those in person, whoever came last at the end. Nobody is in it twice.
    people: Vec<Person>,
}

/// Somebody as a monster remembers them.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Person {
    /// The words that mean them, as they were then.
    name: Text,
    who: Whereabouts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Whereabouts {
    Here(CharacterId),
    /// A player who has left. Whoever comes with this name is taken for them.
    Away,
}

impl Person {
    fn is(&self, who: CharacterId, name: &[u8]) -> bool {
        match self.who {
            Whereabouts::Here(id) => id == who,
            Whereabouts::Away => self.name.as_bytes() == name,
        }
    }
}

impl Dislikes {
    /// `sizeof(name)` of `struct char_list`, with the byte that ends a name.
    const LONGEST_NAME: usize = 50;

    /// By the number that a zone file has for what it is about: `OP_SEX` and those behind it. There
    /// is one of each at most. Any other number means nothing: 3 is for somebody in person.
    fn add(&mut self, what: i32, which: i32) {
        let field = match what {
            1 => &mut self.sex,
            2 => &mut self.race,
            4 => {
                self.class = Some(which as u16);
                return;
            }
            5 => &mut self.evil,
            6 => &mut self.good,
            7 => &mut self.kind,
            _ => return,
        };
        *field = Some(which);
    }

    /// Those in person, whoever came last first: by which name, and who it is, or none for a player
    /// who has left.
    pub fn people(&self) -> impl Iterator<Item = (&[u8], Option<CharacterId>)> {
        self.people.iter().rev().map(|one| match one.who {
            Whereabouts::Here(id) => (one.name.as_bytes(), Some(id)),
            Whereabouts::Away => (one.name.as_bytes(), None),
        })
    }

    /// False if the name is too long to be remembered.
    fn remember(&mut self, who: CharacterId, name: &[u8]) -> bool {
        if name.len() >= Dislikes::LONGEST_NAME {
            return false;
        }
        self.forget(who, name);
        self.people.push(Person {
            name: name.into(),
            who: Whereabouts::Here(who),
        });
        true
    }

    /// Takes them off, and nobody else. Whether they were on it.
    fn forget(&mut self, who: CharacterId, name: &[u8]) -> bool {
        let before = self.people.len();
        self.people.retain(|one| !one.is(who, name));
        self.people.len() < before
    }

    fn has_left(&mut self, who: CharacterId) {
        for one in &mut self.people {
            if one.who == Whereabouts::Here(who) {
                one.who = Whereabouts::Away;
            }
        }
    }

    fn is_nothing(&self) -> bool {
        *self == Dislikes::default()
    }

    /// Whether they are one of those, in person or by what they are like.
    fn mean(&self, who: CharacterId, them: &Them<'_>) -> bool {
        let is_here = |one: &Person| one.is(who, them.name) && one.name.as_bytes() == them.name;
        self.people.iter().any(is_here)
            // The server has -1 for no race.
            || self.race.is_some_and(|race| race != -1 && race == them.race)
            || self.sex == Some(them.sex)
            || self.good.is_some_and(|good| good < them.alignment)
            || self.evil.is_some_and(|evil| evil > them.alignment)
            || self.class.is_some_and(|class| class & them.classes.0 != 0)
            || self.kind.is_some_and(|kind| them.kind == Some(MonsterNumber(kind)))
    }
}

/// What a dislike may be about.
struct Them<'a> {
    name: &'a [u8],
    race: i32,
    sex: i32,
    alignment: i32,
    classes: ClassSet,
    kind: Option<MonsterNumber>,
}

/// What a monster holds against others. Anybody can read it, and only the functions of the [`World`]
/// below write it, so nobody is on a list without the flag that goes with it:
///
/// ```compile_fail,E0616
/// use game::world::live::{Dislikes, Feelings};
/// fn forgive_all(feelings: &mut Feelings) {
///     feelings.hates = Dislikes::default();
/// }
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Feelings {
    hates: Dislikes,
    fears: Dislikes,
}

/// One of the two, with the flag that lets a monster act on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feeling {
    /// It attacks them.
    Hate,
    /// It runs away.
    Fear,
}

impl Feeling {
    pub const ALL: [Feeling; 2] = [Feeling::Hate, Feeling::Fear];

    fn flag(self) -> MonsterFlags {
        match self {
            Feeling::Hate => MonsterFlags::HATEFUL,
            Feeling::Fear => MonsterFlags::AFRAID,
        }
    }
}

impl Feelings {
    pub fn hates(&self) -> &Dislikes {
        &self.hates
    }

    pub fn fears(&self) -> &Dislikes {
        &self.fears
    }

    fn of(&self, feeling: Feeling) -> &Dislikes {
        match feeling {
            Feeling::Hate => &self.hates,
            Feeling::Fear => &self.fears,
        }
    }

    fn of_mut(&mut self, feeling: Feeling) -> &mut Dislikes {
        match feeling {
            Feeling::Hate => &mut self.hates,
            Feeling::Fear => &mut self.fears,
        }
    }
}

impl Character {
    /// Without anything left to feel, it does not look for it any more either.
    fn forgets(&mut self, feeling: Feeling, whom: CharacterId, name: &[u8]) {
        let dislikes = self.feelings.of_mut(feeling);
        if dislikes.forget(whom, name) && dislikes.is_nothing() {
            let flags = self.traits.flags;
            self.traits.flags = flags.without(feeling.flag());
        }
    }
}

/// All of these say false if the monster, or the other one, is gone.
impl World {
    /// A monster hates whoever is like that, and attacks them. `what` and `which` are the numbers
    /// of a zone file.
    pub fn learns_to_hate(&mut self, who: CharacterId, what: i32, which: i32) -> bool {
        self.learns(Feeling::Hate, who, what, which)
    }

    /// A monster is afraid of whoever is like that, and runs away.
    pub fn learns_to_fear(&mut self, who: CharacterId, what: i32, which: i32) -> bool {
        self.learns(Feeling::Fear, who, what, which)
    }

    fn learns(&mut self, feeling: Feeling, who: CharacterId, what: i32, which: i32) -> bool {
        if let Some(who) = self.characters.get_mut(who) {
            who.feelings.of_mut(feeling).add(what, which);
        }
        self.takes_on(who, feeling.flag())
    }

    /// Whether `who` would attack or flee from `whom` now: `Hates` and `Fears`. Nobody does while they
    /// are paralysed. Of the two only fear asks for the flag, and nobody hates themselves.
    pub fn feels(&self, feeling: Feeling, who: CharacterId, whom: CharacterId) -> bool {
        self.does_feel(feeling, who, whom).unwrap_or(false)
    }

    fn does_feel(&self, feeling: Feeling, who: CharacterId, whom: CharacterId) -> Option<bool> {
        let (is, them) = (self.character(who)?, self.character(whom)?);
        let can = !self.flags_of(who)?.affected.has(AffectFlags::PARALYSIS)
            && match feeling {
                Feeling::Hate => who != whom,
                Feeling::Fear => is.traits.flags.has(MonsterFlags::AFRAID),
            };
        let them = Them {
            name: them.name(),
            race: them.traits.race.into(),
            sex: self.numbers_of(whom)?.sex.into(),
            alignment: them.traits.alignment,
            classes: self.classes_of(whom)?.set,
            kind: match them.kind() {
                Kind::Monster(number) => Some(number),
                Kind::Player => None,
            },
        };
        Some(can && is.feelings.of(feeling).mean(whom, &them))
    }

    /// From now on `who` hates or fears `whom` in person: `AddHated` and `AddFeared`. False, and nothing
    /// changes, for a name of 50 bytes or more, and for somebody whom they hate for whatever reason
    /// already, which is not so with fear.
    pub fn begins_to_feel(
        &mut self,
        feeling: Feeling,
        who: CharacterId,
        whom: CharacterId,
    ) -> bool {
        let is_new = match feeling {
            Feeling::Hate => who != whom && !self.feels(feeling, who, whom),
            Feeling::Fear => true,
        };
        let Some(name) = self.name_of(whom).map(Text::from) else {
            return false;
        };
        let Some(is) = self.characters.get_mut(who).filter(|_| is_new) else {
            return false;
        };
        is.feelings.of_mut(feeling).remember(whom, name.as_bytes())
            && self.takes_on(who, feeling.flag())
    }

    /// `who` has nothing against `whom` in person any more: `RemHated` and `RemFeared`. What they are
    /// like may still be enough.
    pub fn stops_feeling(&mut self, feeling: Feeling, who: CharacterId, whom: CharacterId) {
        let name = self.name_of(whom).map(Text::from);
        if let Some((name, who)) = name.zip(self.characters.get_mut(who)) {
            who.forgets(feeling, whom, name.as_bytes());
        }
    }

    /// Nobody holds anything against them in person any more, as after their death: `DeleteHatreds`
    /// and `DeleteFears`.
    pub fn is_forgiven(&mut self, whom: CharacterId) {
        for feeling in Feeling::ALL {
            self.nobody_feels(feeling, whom);
        }
    }

    /// The same for one of the two.
    pub fn nobody_feels(&mut self, feeling: Feeling, whom: CharacterId) {
        let Some(name) = self.name_of(whom).map(Text::from) else {
            return;
        };
        self.for_everybody(|who| who.forgets(feeling, whom, name.as_bytes()));
    }

    /// Whoever goes out of the world goes through here. Monsters keep the name of a player, who may
    /// come back, and forget each other. Nobody hunts them any more.
    pub(in super::super) fn leaves_the_minds(&mut self, whom: CharacterId, them: &Character) {
        self.for_everybody(|who| {
            who.hunts_no_more(whom);
            for feeling in Feeling::ALL {
                match them.kind() {
                    Kind::Player => who.feelings.of_mut(feeling).has_left(whom),
                    Kind::Monster(_) => who.forgets(feeling, whom, them.name()),
                }
            }
        });
    }

    pub(super) fn for_everybody(&mut self, mut change: impl FnMut(&mut Character)) {
        let all: Vec<CharacterId> = self.characters.iter().map(|(id, _)| id).collect();
        for id in all {
            if let Some(who) = self.characters.get_mut(id) {
                change(who);
            }
        }
    }
}
