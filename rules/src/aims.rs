//! Who aims at whom, such as who fights or charges whom: each at one or at nobody, from the last who
//! began to the first; and a round in which each has one turn, whoever begins or stops on the way.

use alloc::vec::Vec;

use crate::handles::Birth;

/// Somebody aims at somebody.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Aim {
    who: Birth,
    at: Birth,
}

impl Aim {
    pub fn who(self) -> Birth {
        self.who
    }

    pub fn at(self) -> Birth {
        self.at
    }
}

/// What becomes of it when somebody is to aim at somebody else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Beginning {
    /// They do from now on.
    Begun,
    /// They aim at somebody already. Nothing has changed.
    Busy,
    /// Nobody aims at themselves. Nothing has changed.
    Themselves,
}

/// Who aims at whom. `spec/fights.spock` says what must hold.
///
/// ```
/// use rules::aims::{Aims, Beginning};
/// use rules::handles::Handles;
/// let mut people = Handles::new();
/// let ann = people.insert("Ann").unwrap();
/// let ben = people.insert("Ben").unwrap();
/// let mut fights = Aims::new();
/// assert_eq!(fights.begin(ann, ben), Beginning::Begun);
/// assert_eq!(fights.begin(ben, ann), Beginning::Begun);
/// assert_eq!(fights.begin(ann, ben), Beginning::Busy);
/// fights.start_round();
/// assert_eq!(fights.next_turn().map(|aim| aim.who()), Some(ben));
/// // Ann has had no turn yet, and gets none if she stops now.
/// assert_eq!(fights.stop(ann), Some(ben));
/// assert_eq!(fights.next_turn(), None);
/// ```
///
/// Nobody else can write any of it, nor give somebody a second turn:
///
/// ```compile_fail,E0616
/// let mut fights = rules::aims::Aims::new();
/// fights.waiting = 1;
/// ```
#[derive(Clone, Debug)]
pub struct Aims {
    /// Whoever began first is first here. Nobody is in it twice.
    all: Vec<Aim>,
    /// So many of these, from the first on, wait for their turn in this round. Turns go from the
    /// last to the first, so that whoever begins now has none before the next round.
    waiting: usize,
}

impl Aims {
    pub const fn new() -> Aims {
        Aims {
            all: Vec::new(),
            waiting: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// From the first who began to the last.
    pub fn all(&self) -> &[Aim] {
        &self.all
    }

    /// Those who wait for their turn in this round. The last of them is next.
    pub fn waiting(&self) -> &[Aim] {
        &self.all[..self.waiting]
    }

    /// Where somebody is in the list, or its length.
    fn place(&self, who: Birth) -> usize {
        let mut place = 0;
        while place < self.all.len() && self.all[place].who.number() != who.number() {
            place += 1;
        }
        place
    }

    /// At whom somebody aims.
    pub fn at(&self, who: Birth) -> Option<Birth> {
        let place = self.place(who);
        if place < self.all.len() {
            Some(self.all[place].at)
        } else {
            None
        }
    }

    /// The last who began to aim at somebody, and still does.
    pub fn last_at(&self, at: Birth) -> Option<Birth> {
        let mut place = self.all.len();
        while place > 0 {
            place -= 1;
            if self.all[place].at.number() == at.number() {
                return Some(self.all[place].who);
            }
        }
        None
    }

    /// Somebody is to aim at somebody else from now on, and to be the first of all.
    pub fn begin(&mut self, who: Birth, at: Birth) -> Beginning {
        if who.number() == at.number() {
            return Beginning::Themselves;
        }
        if self.place(who) < self.all.len() {
            return Beginning::Busy;
        }
        self.all.push(Aim { who, at });
        Beginning::Begun
    }

    /// Whoever aims at somebody aims at another one now, in the same place of the list. False if
    /// they aim at nobody, or would aim at themselves: then nothing has changed.
    pub fn turn_to(&mut self, who: Birth, at: Birth) -> bool {
        let place = self.place(who);
        if who.number() == at.number() || place >= self.all.len() {
            return false;
        }
        self.all[place] = Aim { who, at };
        true
    }

    /// Somebody aims at nobody any more, and waits for no turn. Says at whom they did.
    pub fn stop(&mut self, who: Birth) -> Option<Birth> {
        let place = self.place(who);
        if place >= self.all.len() {
            return None;
        }
        let aim = self.all.remove(place);
        if place < self.waiting {
            self.waiting -= 1;
        }
        Some(aim.at)
    }

    /// All who aim at somebody have a turn from now on.
    pub fn start_round(&mut self) {
        self.waiting = self.all.len();
    }

    /// Whose turn it is now: the last who began, of those who have not had one in this round. None
    /// if there is nobody left.
    pub fn next_turn(&mut self) -> Option<Aim> {
        if self.waiting == 0 {
            return None;
        }
        self.waiting -= 1;
        Some(self.all[self.waiting])
    }
}

impl Default for Aims {
    fn default() -> Aims {
        Aims::new()
    }
}
