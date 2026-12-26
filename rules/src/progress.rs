//! How far somebody has come: their experience, and their level in each class.
//!
//! Nobody outside writes either of the two: whatever changes them is one of the steps here, and each says
//! what else has to change with it. So nobody can lose experience, or get it twice, by a line that was
//! forgotten elsewhere. How much a step brings or costs is in [`experience`].
//!
//! ```compile_fail,E0616
//! fn learns(progress: &mut rules::progress::Progress) {
//!     progress.experience += 1_000;
//! }
//! ```

use crate::experience::{self, CLASSES, HIGHEST_MORTAL, Learned, Learner};

/// The experience and the levels of a player or a monster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    experience: i64,
    /// 0 is for a class that they do not have.
    levels: [u8; CLASSES],
}

/// Whoever waits learns so much in an hour.
const AN_HOUR: i64 = 1200;

/// No god gives anything to whoever has so much, or would have by it.
const NEEDS_NOTHING: i64 = 150_000_000;

/// Why nobody begins again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooEarly {
    /// They have a level in the new class.
    IsOfThatClass,
    /// They have this level in one of theirs, and not the highest of mortals.
    Level(u8),
}

/// What somebody had before a death took it, for whoever brings them back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Before {
    /// The first of those in which they have their highest level.
    pub class: usize,
    pub level: u8,
    pub experience: i64,
}

/// Why somebody cannot rise by what they have learned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotRise {
    /// They have the highest level of a mortal, or more.
    Highest,
    /// They have less experience than the level costs.
    TooLittle,
}

/// Somebody has given away so much experience. It can be theirs again once:
///
/// ```compile_fail,E0382
/// use rules::progress::{Given, Progress};
/// fn twice(who: &mut Progress, given: Given) {
///     who.has_back(given);
///     who.has_back(given);
/// }
/// ```
/// and nobody else can say that there was any:
///
/// ```compile_fail,E0603
/// let given = rules::progress::Given(1_000);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "somebody else has it now"]
pub struct Given(u32);

impl Given {
    #[must_use]
    pub fn amount(&self) -> u32 {
        self.0
    }
}

impl Progress {
    #[must_use]
    pub fn new(experience: i64, levels: [u8; CLASSES]) -> Progress {
        Progress { experience, levels }
    }

    #[must_use]
    pub fn experience(&self) -> i64 {
        self.experience
    }

    #[must_use]
    pub fn levels(&self) -> [u8; CLASSES] {
        self.levels
    }

    /// What counts of their levels for who learns.
    #[must_use]
    pub fn learner(&self) -> Learner {
        Learner::of(&self.levels)
    }

    /// They gain so much, by a kill or a good deed.
    pub fn learns(&mut self, by: i32) -> Learned {
        let learned = experience::learned(self.experience, self.learner(), by);
        self.experience = learned.experience;
        learned
    }

    /// The same for whoever heals somebody.
    pub fn learns_by_healing(&mut self, by: i32) -> Learned {
        let learned = experience::learned_by_healing(self.experience, self.learner(), by);
        self.experience = learned.experience;
        learned
    }

    /// A monster that heals is worth so much more to whoever kills it. No limit holds for it but that of a
    /// single time.
    pub fn is_worth_more(&mut self, by: i32) {
        let learned = experience::learned_by_healing(self.experience, self.learner(), by);
        self.experience = self.experience.saturating_add(learned.gained);
    }

    /// Whoever is away for long learns a little each hour, until they have what the highest level needs.
    pub fn waits(&mut self) {
        if self.experience < experience::for_next(u8::MAX) {
            self.experience += AN_HOUR;
        }
    }

    /// They lose so much, as for running away. Nobody has less than none.
    pub fn forgets(&mut self, by: i32) {
        self.experience = experience::lost(self.experience, by);
    }

    /// They have no more than this from now on, and no less than none, but for whoever had that already.
    pub fn is_robbed(&mut self, to: i64) {
        self.experience = experience::robbed(self.experience, to);
    }

    /// A death takes experience and no level. None, and nothing changes, for beginners and for whoever is
    /// above all mortals.
    pub fn dies(&mut self) -> Option<Before> {
        let who = self.learner();
        if !who.pays_for_a_death() {
            return None;
        }
        let level = who.highest();
        let mut class = 0;
        while class + 1 < CLASSES && self.levels[class] != level {
            class += 1;
        }
        let had = self.experience;
        self.experience = experience::after_death(had, who);
        Some(Before {
            class,
            level,
            experience: had,
        })
    }

    /// What a death took is theirs again, as somebody has kept it: the experience, and the level of that one
    /// class. No level changes if there is no such class.
    pub fn is_brought_back(&mut self, before: Before) {
        self.experience = before.experience;
        if before.class < CLASSES {
            self.levels[before.class] = before.level;
        }
    }

    /// Somebody else has so much of it from now on. None, and nothing changes, if they have less.
    pub fn gives(&mut self, amount: u32) -> Option<Given> {
        if self.experience < amount as i64 {
            return None;
        }
        self.experience -= amount as i64;
        Some(Given(amount))
    }

    /// What they gave away is theirs again.
    pub fn has_back(&mut self, Given(amount): Given) {
        self.experience = self.experience.saturating_add(amount as i64);
    }

    /// Nothing is left of their experience. No level goes with it.
    pub fn loses_all(&mut self) {
        self.experience = 0;
    }

    /// Whoever has learned nothing yet, in any class, has this experience from now on. False for everybody
    /// else, who keeps theirs.
    #[must_use = "whoever has learned something gets nothing"]
    pub fn begins_with(&mut self, alms: i64) -> bool {
        let is_new = self.learner().highest() <= 1 && self.experience <= 1;
        if is_new {
            self.experience = alms;
        }
        is_new
    }

    /// A god gives or takes so much. False, and nothing changes, if it leaves less than none, or as much as
    /// nobody needs.
    #[must_use = "the god reads whether they got it"]
    pub const fn is_granted(&mut self, by: i64) -> bool {
        let sum = self.experience.saturating_add(by);
        let is_granted = 0 <= sum && sum < NEEDS_NOTHING;
        if is_granted {
            self.experience = sum;
        }
        is_granted
    }

    /// A god says how much they have. Nobody has less than none.
    pub const fn has_experience(&mut self, points: i32) {
        self.experience = if points > 0 { points as i64 } else { 0 };
    }

    /// A god says which level they have in a class. None is every class, also those that they do not have.
    pub fn has_level(&mut self, class: Option<usize>, level: u8) {
        match class {
            Some(class) => self.levels[class] = level,
            None => self.levels = [level; CLASSES],
        }
    }

    /// Whoever has the highest level of mortals in all of their classes begins with level 1 in each of them
    /// and in a new one, and has learned nothing. Nothing changes if they cannot.
    pub fn begins_again(&mut self, new: usize) -> Result<(), TooEarly> {
        if self.levels[new] != 0 {
            return Err(TooEarly::IsOfThatClass);
        }
        let mut levels = self.levels;
        let mut class = 0;
        while class < CLASSES {
            match levels[class] {
                0 => {}
                HIGHEST_MORTAL => levels[class] = 1,
                level => return Err(TooEarly::Level(level)),
            }
            class += 1;
        }
        levels[new] = 1;
        (self.experience, self.levels) = (0, levels);
        Ok(())
    }

    /// One level more in this class, for the experience that it takes, and which level it is now.
    ///
    /// # Errors
    ///
    /// Nothing changes for whoever has the highest level of a mortal, or too little experience.
    pub fn earns_a_level(&mut self, class: usize) -> Result<u8, CannotRise> {
        let level = self.levels[class];
        if level >= HIGHEST_MORTAL {
            return Err(CannotRise::Highest);
        }
        let costs = experience::for_next(level);
        if self.experience < costs {
            return Err(CannotRise::TooLittle);
        }
        self.experience -= costs;
        Ok(self.rises(class))
    }

    /// One level more in this class for nothing, and which level it is now: for whoever begins to play, and
    /// by a god.
    pub fn rises(&mut self, class: usize) -> u8 {
        self.levels[class] = self.levels[class].wrapping_add(1);
        self.levels[class]
    }

    /// A monster is of this class as well, at its own level.
    pub fn takes_up(&mut self, class: usize) {
        self.levels[class] = self.learner().highest();
    }

    /// Their experience goes along into a body of their own, which has its levels.
    #[must_use]
    pub fn comes_home(self, own: Progress) -> Progress {
        Progress {
            experience: self.experience,
            levels: own.levels,
        }
    }
}

/// Proofs for everybody, from the compiled code. Nobody else can change a [`Progress`], so what holds for
/// each step holds for any number of them.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn anybody() -> Progress {
        Progress::new(kani::any(), kani::any())
    }

    fn any_class() -> usize {
        let class = kani::any();
        kani::assume(class < CLASSES);
        class
    }

    /// Whatever they learn and lose, nobody has less than none who had not, and every level stays.
    #[kani::proof]
    fn whoever_learns_or_loses_keeps_their_levels() {
        let before = anybody();
        kani::assume(before.experience() >= 0);
        let mut after = before;
        let step: u8 = kani::any();
        match step {
            0 => assert!(after.learns(kani::any()).experience == after.experience()),
            1 => assert!(after.learns_by_healing(kani::any()).experience == after.experience()),
            2 => after.is_worth_more(kani::any()),
            3 => after.waits(),
            4 => after.forgets(kani::any()),
            5 => after.is_robbed(kani::any()),
            6 => after.loses_all(),
            7 => {
                let (by, had) = (kani::any(), after.experience());
                let is_granted = after.is_granted(by);
                assert!(after.experience() == if is_granted { had + by } else { had });
            }
            _ => {
                let alms = kani::any();
                kani::assume(alms >= 0);
                let had = after.experience();
                let is_new = after.begins_with(alms);
                assert!(after.experience() == if is_new { alms } else { had });
            }
        }
        let has = after.experience();
        kani::cover!(step == 0 && has > before.experience(), "they learn");
        kani::cover!(step == 0 && has < before.experience(), "beyond the limit");
        kani::cover!(step == 5 && 0 < has && has < before.experience(), "robbed");
        kani::cover!(step == 7 && has != before.experience(), "granted");
        kani::cover!(step > 7 && has != before.experience(), "alms");
        assert!(has >= 0);
        assert!(after.levels() == before.levels());
        // Nobody gets any by what takes some.
        assert!(!(4..=6).contains(&step) || has <= before.experience());
        assert!(!(2..=3).contains(&step) || has >= before.experience());
    }

    /// Whoever had less than none is not robbed of more, and gets nothing by it.
    #[kani::proof]
    fn a_robber_gives_nothing() {
        let (before, to) = (anybody(), kani::any());
        let mut after = before;
        after.is_robbed(to);
        let (had, has) = (before.experience(), after.experience());
        assert!(has == experience::robbed(had, to));
        kani::cover!(had < 0 && to < had, "less than none");
        kani::cover!(has == to && has < had, "just that");
        assert!(has <= had && (has >= 0 || has == had));
        assert!(has == to || to < 0 || to > had);
    }

    /// Just so much is gone as somebody else gets, and what comes back is all of it. Whoever has less
    /// gives nothing.
    #[kani::proof]
    fn what_was_given_can_come_back() {
        let (before, amount) = (anybody(), kani::any());
        let mut after = before;
        let given = after.gives(amount);
        assert!(given.is_some() == (before.experience() >= amount as i64));
        kani::cover!(given.is_none(), "too little");
        kani::cover!(given.is_some() && amount > 0, "enough");
        if let Some(given) = given {
            assert!(given.amount() == amount);
            assert!(after.experience() == before.experience() - amount as i64);
            assert!(after.experience() >= 0);
            after.has_back(given);
        }
        assert!(after == before);
    }

    /// One death costs what [`after_death`](experience::after_death) says, and no level. What it took
    /// can be told from what is remembered. It takes nothing from beginners and from whoever is above
    /// all mortals.
    fn costs_once(dies: impl FnOnce(&mut Progress) -> Option<Before>) {
        let before = anybody();
        let who = before.learner();
        let could_rise = before.experience() > experience::for_next(who.highest());
        kani::cover!(!who.pays_for_a_death(), "for nothing");
        kani::cover!(who.pays_for_a_death() && could_rise, "one point is missing");
        let mut after = before;
        let took = dies(&mut after);
        assert!(after.levels() == before.levels());
        assert!(after.experience() == experience::after_death(before.experience(), who));
        assert!(took.is_some() == who.pays_for_a_death());
        if let Some(Before {
            class,
            level,
            experience,
        }) = took
        {
            assert!(experience == before.experience());
            assert!(class < CLASSES && before.levels()[class] == level && level == who.highest());
        }
    }

    #[kani::proof]
    fn a_death_costs_once() {
        costs_once(Progress::dies);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_death_that_costs_twice_is_noticed() {
        costs_once(|who| {
            let before = who.dies();
            who.dies();
            before
        });
    }

    /// Whoever is brought back is as if they had never died. If they have learned or risen in between, only
    /// what was kept counts: the experience, and one class at most.
    fn takes_nothing(is_brought_back: impl Fn(&mut Progress, Before)) {
        let alive = anybody();
        let mut who = alive;
        if let Some(before) = who.dies() {
            kani::cover!(who != alive, "a death took something");
            is_brought_back(&mut who, before);
            assert!(who == alive);
        }
        let (since, class, level) = (anybody(), kani::any(), kani::any());
        let before = Before {
            class,
            level,
            experience: kani::any(),
        };
        let mut who = since;
        is_brought_back(&mut who, before);
        assert!(who.experience() == before.experience);
        let one = any_class();
        kani::cover!(
            one == class && level != since.levels()[one],
            "another level"
        );
        kani::cover!(class >= CLASSES, "no such class");
        let should_be = if one == class {
            level
        } else {
            since.levels()[one]
        };
        assert!(who.levels()[one] == should_be);
    }

    #[kani::proof]
    fn whoever_is_brought_back_has_lost_nothing() {
        takes_nothing(Progress::is_brought_back);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_level_that_stays_lost_is_noticed() {
        takes_nothing(|who, before| who.experience = before.experience);
    }

    /// One class changes, and nothing else.
    #[kani::proof]
    fn a_level_is_one_of_one_class() {
        let (before, class) = (anybody(), any_class());
        let mut after = before;
        let rises = kani::any();
        if rises {
            assert!(after.rises(class) == before.levels()[class].wrapping_add(1));
            assert!(after.levels()[class] == before.levels()[class].wrapping_add(1));
        } else {
            after.takes_up(class);
            assert!(after.levels()[class] == before.learner().highest());
        }
        let other = any_class();
        kani::cover!(rises && other != class, "another");
        assert!(other == class || after.levels()[other] == before.levels()[other]);
        assert!(after.experience() == before.experience());
    }

    /// Whoever rises has paid just what the level costs, from what they have, and has one level more in this
    /// class and in no other. Whoever does not has all that they had.
    fn a_level_is_paid(earns: impl FnOnce(&mut Progress, usize) -> Result<u8, CannotRise>) {
        let (before, class) = (anybody(), any_class());
        let (had, level) = (before.experience(), before.levels()[class]);
        let costs = experience::for_next(level);
        kani::cover!(level > HIGHEST_MORTAL, "above all mortals");
        kani::cover!(level == 10 && had == costs, "just enough");
        kani::cover!(level == 10 && had == costs - 1, "one point is missing");
        let mut after = before;
        let earned = earns(&mut after, class);
        let is_mortal = level < HIGHEST_MORTAL;
        match earned {
            Ok(now) => {
                assert!(is_mortal && had >= costs);
                assert!(after.experience() == had - costs && after.experience() >= 0);
                assert!(now == level + 1 && after.levels()[class] == now);
                let other = any_class();
                assert!(other == class || after.levels()[other] == before.levels()[other]);
            }
            Err(why) => {
                assert!(after == before);
                assert!(!is_mortal || had < costs);
                assert!(is_mortal == (why == CannotRise::TooLittle));
            }
        }
    }

    #[kani::proof]
    fn a_level_costs_its_experience() {
        a_level_is_paid(Progress::earns_a_level);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_level_for_nothing_is_noticed() {
        a_level_is_paid(|who, class| {
            let had = who.experience;
            let earned = who.earns_a_level(class);
            who.experience = had;
            earned
        });
    }

    /// What a god sets is what they have, and all the rest is as before.
    #[kani::proof]
    #[kani::unwind(12)]
    fn a_god_sets_one_thing() {
        let (before, points, level) = (anybody(), kani::any(), kani::any());
        let mut after = before;
        after.has_experience(points);
        kani::cover!(points < 0, "less than none");
        kani::cover!(
            points == i32::MAX && after.experience() != before.experience(),
            "all that fits"
        );
        assert!(after.experience() == i64::from(points).max(0));
        assert!(after.levels() == before.levels());

        let (all, class, other) = (kani::any(), any_class(), any_class());
        let mut after = before;
        after.has_level(if all { None } else { Some(class) }, level);
        kani::cover!(!all && other != class, "another class");
        kani::cover!(
            !all && other == class && level != before.levels()[other],
            "just one"
        );
        kani::cover!(
            all && other == CLASSES - 1 && level != before.levels()[other],
            "the last one too"
        );
        let is_set = all || other == class;
        let has = if is_set {
            level
        } else {
            before.levels()[other]
        };
        assert!(after.levels()[other] == has);
        assert!(after.experience() == before.experience());
    }

    /// Whoever begins again had the highest level of mortals wherever they had one, and has 1 in just these
    /// classes and the new one. Nobody else loses anything.
    #[kani::proof]
    fn nobody_begins_again_for_nothing() {
        let (before, new, class) = (anybody(), any_class(), any_class());
        let mut after = before;
        let begins = after.begins_again(new);
        let had = before.levels()[class];
        kani::cover!(
            begins == Err(TooEarly::IsOfThatClass),
            "the class that they have"
        );
        kani::cover!(begins == Err(TooEarly::Level(124)), "one level is missing");
        kani::cover!(begins.is_ok() && had > 0, "again");
        if begins.is_err() {
            assert!(after == before);
            return;
        }
        assert!(after.experience() == 0 && before.levels()[new] == 0);
        assert!(had == 0 || had == HIGHEST_MORTAL);
        let is_of_it = had > 0 || class == new;
        assert!(after.levels()[class] == u8::from(is_of_it));
    }

    #[kani::proof]
    fn experience_comes_home_and_no_level_does() {
        let (shape, own) = (anybody(), anybody());
        kani::cover!(shape.levels() != own.levels(), "a shape has others");
        let home = shape.comes_home(own);
        assert!(home.experience() == shape.experience() && home.levels() == own.levels());
    }
}
