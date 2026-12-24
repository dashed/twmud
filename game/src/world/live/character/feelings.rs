//! Whom a monster cannot stand, and of whom it is afraid. Only here is that written, together with
//! the flag that lets the monster act on it.

use super::super::super::flags::MonsterFlags;
use super::{CharacterId, World};

/// Of whom somebody thinks ill, by what they are: `struct opinion`, with the bits of `hatefield`
/// or `fearfield` that say which of its numbers count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
}

impl Dislikes {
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
}

/// What a monster holds against others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Feelings {
    hates: Dislikes,
    fears: Dislikes,
}

impl Feelings {
    pub fn hates(&self) -> &Dislikes {
        &self.hates
    }

    pub fn fears(&self) -> &Dislikes {
        &self.fears
    }
}

/// Both say false if the monster is gone.
impl World {
    /// A monster hates whoever is like that, and attacks them. `what` and `which` are the numbers
    /// of a zone file.
    pub fn learns_to_hate(&mut self, who: CharacterId, what: i32, which: i32) -> bool {
        if let Some(who) = self.characters.get_mut(who) {
            who.feelings.hates.add(what, which);
        }
        self.takes_on(who, MonsterFlags::HATEFUL)
    }

    /// A monster is afraid of whoever is like that, and runs away.
    pub fn learns_to_fear(&mut self, who: CharacterId, what: i32, which: i32) -> bool {
        if let Some(who) = self.characters.get_mut(who) {
            who.feelings.fears.add(what, which);
        }
        self.takes_on(who, MonsterFlags::AFRAID)
    }
}
