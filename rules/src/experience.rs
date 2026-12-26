//! What somebody learns and forgets: how much experience they keep of what they gain, what a death
//! costs them, and what each of a group gets for a kill.

/// So many classes there are.
pub const CLASSES: usize = 11;

/// What counts of somebody who learns: how many classes they have, and the lowest, the highest and
/// the sum of their levels in these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Learner {
    classes: u8,
    sum: u16,
    lowest: u8,
    highest: u8,
}

impl Learner {
    /// Somebody who has no class.
    pub const NONE: Learner = Learner {
        classes: 0,
        sum: 0,
        lowest: 0,
        highest: 0,
    };

    /// Of somebody who has these levels, 0 for a class that they do not have.
    #[must_use]
    pub fn of(levels: &[u8; CLASSES]) -> Learner {
        let mut who = Learner::NONE;
        let mut class = 0;
        while class < CLASSES {
            who = who.with(levels[class]);
            class += 1;
        }
        who
    }

    /// They have this level in one class more.
    #[must_use]
    pub fn with(self, level: u8) -> Learner {
        if level == 0 || self.classes as usize >= CLASSES {
            return self;
        }
        Learner {
            classes: self.classes + 1,
            sum: self.sum + level as u16,
            lowest: if self.classes == 0 || level < self.lowest {
                level
            } else {
                self.lowest
            },
            highest: if level > self.highest {
                level
            } else {
                self.highest
            },
        }
    }

    #[must_use]
    pub fn highest(self) -> u8 {
        self.highest
    }

    /// Of all their classes, rounded down.
    #[must_use]
    pub fn average(self) -> u8 {
        if self.classes == 0 {
            0
        } else {
            (self.sum / self.classes as u16) as u8
        }
    }

    /// They lose experience when they die, and a resurrection can give it back.
    #[must_use]
    pub fn pays_for_a_death(self) -> bool {
        self.highest >= 2 && self.highest <= HIGHEST_MORTAL
    }
}

/// `MAXEXP`: nobody gains more at once. The game says 300k.
pub const MOST_AT_ONCE: i64 = 999_999_999;

/// Whoever kills alone and in no group gets no more than this for it.
const MOST_ALONE: i64 = 250_000;

/// Whoever dies above this level loses nothing, and nobody rises beyond it by what they have learned
/// (`MAX_MORT`).
pub const HIGHEST_MORTAL: u8 = 125;

/// What comes of a gain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Learned {
    /// What they had until then.
    pub before: i64,
    /// All that they have now.
    pub experience: i64,
    /// What they are told that they get. They may not get all of it: see `wasted`.
    pub gained: i64,
    /// What they are told that they lost, for one of the two limits.
    pub wasted: i64,
    /// They can learn no more before they gain a level.
    pub full: bool,
}

/// Somebody who has so much gains `by`: `gain_exp` of the server. A gain below 0 is none; see
/// [`lost`].
#[must_use]
pub fn learned(before: i64, who: Learner, by: i32) -> Learned {
    let (by, most) = counted(by, who.highest, who.classes);
    kept(before, by, most, limit(who))
}

/// The same for whoever heals somebody: `gain_exp_heal`. Here nobody learns less for having several
/// classes.
#[must_use]
pub fn learned_by_healing(before: i64, who: Learner, by: i32) -> Learned {
    kept(
        before,
        for_beginners(by, who.highest),
        MOST_AT_ONCE,
        limit(who),
    )
}

/// Beginners learn twice as much.
fn for_beginners(by: i32, highest: u8) -> i64 {
    let by = if by < 0 { 0 } else { by as i64 };
    if highest < 5 { by * 2 } else { by }
}

/// What a gain comes to for somebody, and the most of it that they get at once.
fn counted(by: i32, highest: u8, classes: u8) -> (i64, i64) {
    let by = for_beginners(by, highest);
    // Whoever has more than one class learns less.
    match classes {
        0 => (by, 0),
        1 => (by, MOST_AT_ONCE),
        2 => (by * 3 / 4, MOST_AT_ONCE * 3 / 4),
        _ => (by * 13 / 20, MOST_AT_ONCE * 13 / 20),
    }
}

/// Of `by`, somebody gets `most`, and keeps what is below `limit` with what they have.
fn kept(before: i64, by: i64, most: i64, limit: i64) -> Learned {
    let gained = if by < most { by } else { most };
    let sum = before.saturating_add(gained);
    if sum > limit {
        let full = limit - 1;
        Learned {
            before,
            experience: full,
            gained,
            wasted: (by - gained).saturating_add(sum.saturating_sub(full)),
            full: true,
        }
    } else {
        Learned {
            before,
            experience: sum,
            gained,
            wasted: by - gained,
            full: false,
        }
    }
}

/// Nobody learns beyond this: what they need for the next level in their lowest class, and for the
/// one after it.
#[must_use]
pub fn limit(who: Learner) -> i64 {
    for_next(who.lowest) + for_next(who.lowest.saturating_add(1))
}

/// What is left if somebody forgets so much. Nobody has less than none.
#[must_use]
pub fn lost(before: i64, by: i32) -> i64 {
    let by = if by < 0 { 0 } else { by as i64 };
    let left = before.saturating_sub(by);
    if left < 0 { 0 } else { left }
}

/// What is left if somebody takes all that is above `to`. Nobody has less than none by it, but for whoever
/// had that already, and nobody gets any.
#[must_use]
pub fn robbed(before: i64, to: i64) -> i64 {
    let least = if before < 0 { before } else { 0 };
    let to = if to < least { least } else { to };
    if to < before { to } else { before }
}

/// What a player has after a death, outside of an arena: whoever could have gained a level lacks one
/// point for it now, and everybody else has nothing.
#[must_use]
pub fn after_death(before: i64, who: Learner) -> i64 {
    if !who.pays_for_a_death() {
        before
    } else if before > for_next(who.highest) {
        for_next(who.highest) - 1
    } else {
        0
    }
}

/// What somebody gains for a kill if they are in no group.
#[must_use]
pub fn alone(worth: i64) -> i32 {
    whole(if worth < MOST_ALONE {
        worth
    } else {
        MOST_ALONE
    })
}

/// What somebody gains who gets all that a monster is worth: whoever leads a group, and nobody of
/// it is there. A worth below 0 is none.
#[must_use]
pub fn whole(worth: i64) -> i32 {
    if worth < 0 {
        0
    } else if worth < MOST_AT_ONCE {
        worth as i32
    } else {
        MOST_AT_ONCE as i32
    }
}

/// What somebody of this level needs for the next one: `exp_table`.
#[must_use]
pub const fn for_next(level: u8) -> i64 {
    FOR_NEXT[level as usize]
}

#[rustfmt::skip]
const FOR_NEXT: [i64; 256] = [
    0, 10, 800, 2_700, 6_400, 12_500, 21_500, 34_300, 51_200, 72_900, 100_000, 133_100, 172_800,
    219_700, 274_400, 337_500, 409_600, 491_300, 583_200, 685_900, 800_000, 926_100, 1_064_800,
    1_216_700, 1_382_400, 1_562_500, 1_757_600, 1_968_300, 2_195_200, 2_438_900, 2_700_000,
    2_979_100, 3_276_800, 3_593_700, 3_930_400, 4_287_500, 4_665_600, 5_065_300, 5_487_200,
    5_931_900, 6_400_000, 6_892_100, 7_408_800, 7_950_700, 8_518_400, 9_112_500, 9_733_600,
    10_382_300, 11_059_200, 11_764_900, 11_980_000, 12_506_660, 13_306_660, 14_106_660, 14_906_660,
    15_806_660, 16_706_660, 17_706_660, 18_706_660, 19_806_660, 20_906_660, 22_106_660, 23_406_660,
    24_706_660, 26_106_660, 27_506_660, 29_006_660, 30_606_660, 32_206_660, 34_006_660, 35_806_660,
    37_706_660, 39_606_660, 41_706_660, 43_806_660, 46_106_660, 48_406_660, 50_906_660, 53_406_660,
    56_006_660, 58_806_660, 61_606_660, 64_606_660, 67_706_660, 70_806_660, 74_106_660, 77_606_660,
    81_106_660, 84_806_660, 88_606_660, 92_506_660, 96_606_660, 100_869_069, 105_169_069,
    109_669_069, 114_269_069, 119_069_069, 123_969_069, 129_069_069, 134_269_069, 139_569_069,
    145_169_069, 150_869_069, 156_669_069, 162_669_069, 168_869_069, 175_269_069, 181_769_069,
    188_469_069, 195_369_069, 202_469_069, 209_769_069, 217_169_069, 224_769_069, 232_569_069,
    240_669_069, 248_869_069, 257_269_069, 265_869_069, 274_669_069, 283_669_069, 292_969_069,
    302_369_069, 312_069_069, 321_869_069, 331_969_069, 342_369_069, 352_869_069, 363_669_069,
    374_669_069, 385_869_069, 397_369_069, 409_069_069, 420_969_069, 433_169_069, 445_569_069,
    458_269_069, 471_169_069, 484_369_069, 497_769_069, 511_469_069, 525_469_069, 539_669_069,
    554_169_069, 568_869_069, 583_869_069, 599_169_069, 614_769_069, 630_569_069, 646_769_069,
    666_666_666, 679_869_069, 696_906_969, 714_069_069, 731_669_069, 749_569_069, 767_669_069,
    786_169_069, 804_969_069, 823_969_069, 843_369_069, 863_069_069, 883_069_069, 903_369_069,
    924_069_069, 944_969_069, 966_269_069, 987_869_069, 1_009_800_000, 1_032_012_345, 1_054_612_345,
    1_077_612_345, 1_100_912_345, 1_124_512_345, 1_148_512_345, 1_172_812_345, 1_197_412_345,
    1_222_512_345, 1_247_812_345, 1_273_612_345, 1_299_612_345, 1_326_112_345, 1_352_912_345,
    1_380_112_345, 1_407_612_345, 1_435_612_345, 1_463_912_345, 1_492_512_345, 1_521_612_345,
    1_551_012_345, 1_580_812_345, 1_611_112_345, 1_641_712_345, 1_672_612_345, 1_704_012_345,
    1_735_812_345, 1_768_012_345, 1_800_612_345, 1_833_612_345, 1_867_012_345, 1_900_812_345,
    1_935_012_345, 1_969_712_345, 2_004_712_345, 2_040_254_321, 2_076_154_321, 2_112_554_321,
    2_149_254_321, 2_186_454_321, 2_224_054_321, 2_262_154_321, 2_300_654_321, 2_339_554_321,
    2_378_954_321, 2_418_754_321, 2_459_054_321, 2_499_754_321, 2_540_954_321, 2_582_554_321,
    2_624_654_321, 2_667_254_321, 2_710_254_321, 2_753_754_321, 2_797_754_321, 2_842_154_321,
    2_887_054_321, 2_932_454_321, 2_978_254_321, 3_024_642_007, 3_071_442_007, 3_118_742_007,
    3_166_542_007, 3_214_842_007, 3_263_642_007, 3_312_942_007, 3_362_742_007, 3_413_042_007,
    3_463_842_007, 3_515_142_007, 3_566_942_007, 3_619_242_007, 3_672_042_007, 3_725_442_007,
    3_819_342_007, 3_923_642_007, 4_010_101_010, 1_000_000_000, 1_000_000_000, 1_000_000_000,
    1_000_000_000, 1_000_000_000, 1_000_000_000, 1_000_000_000, 1_000_000_000, 1_000_000_000,
    1_000_000_000,
];

/// Proofs for everybody, from the compiled code.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// The most that anybody comes into the game with: a save has 32 bits for it.
    const MOST: i64 = u32::MAX as i64;

    fn any_experience() -> i64 {
        let experience = kani::any();
        kani::assume(0 <= experience && experience <= MOST);
        experience
    }

    /// Whoever comes of any number of classes: see the two proofs that follow.
    fn any_learner() -> Learner {
        let who = Learner {
            classes: kani::any(),
            sum: kani::any(),
            lowest: kani::any(),
            highest: kani::any(),
        };
        kani::assume(is_in_order(who));
        who
    }

    fn is_in_order(who: Learner) -> bool {
        let classes = who.classes as u32;
        who.classes as usize <= CLASSES
            && who.lowest <= who.highest
            && (who.classes == 0) == (who.highest == 0)
            && (who.classes == 0) == (who.lowest == 0)
            && classes * who.lowest as u32 <= who.sum as u32
            && who.sum as u32 <= classes * who.highest as u32
    }

    /// It is so for nobody's levels, and stays so with one more.
    #[kani::proof]
    fn levels_stay_in_order() {
        assert!(is_in_order(Learner::NONE));
        let before = any_learner();
        let level = kani::any();
        let after = before.with(level);
        assert!(is_in_order(after));
        assert!(after.highest >= level || before.classes as usize == CLASSES);
        assert!(level == 0 || after.lowest <= level || before.classes as usize == CLASSES);
        kani::cover!(after.lowest < before.lowest, "a lower one");
        kani::cover!(
            after.highest > before.highest && before.classes > 0,
            "a higher one"
        );
        kani::cover!(before.classes == 0 && after.classes == 1, "the first");
        kani::cover!(after == before, "a class that is not theirs");
    }

    #[kani::proof]
    fn an_average_is_between() {
        let who = any_learner();
        assert!(who.lowest <= who.average() && who.average() <= who.highest);
        kani::cover!(
            who.lowest < who.average() && who.average() < who.highest,
            "between"
        );
        kani::cover!(who.classes == 0, "without a class");
    }

    /// The most that a gain can come to: twice an `i32`.
    const LARGEST: i64 = 2 * i32::MAX as i64;

    #[kani::proof]
    fn a_gain_is_never_a_loss() {
        let (by, highest, classes) = (kani::any(), kani::any(), kani::any());
        let (counted, most) = counted(by, highest, classes);
        assert!(0 <= counted && counted <= LARGEST);
        assert!(0 <= most && most <= MOST_AT_ONCE);
        // Whoever heals learns as much as somebody of one class, and nobody more.
        assert!(counted <= for_beginners(by, highest));
        assert!(classes != 1 || counted == for_beginners(by, highest));
        kani::cover!(by < 0, "less than nothing");
        kani::cover!(counted > by as i64, "twice as much for beginners");
        kani::cover!(classes == 2 && counted > most, "two classes");
        kani::cover!(classes == 3 && counted > most, "three classes");
    }

    #[kani::proof]
    fn everybody_has_a_limit() {
        let limit = limit(any_learner());
        assert!(10 <= limit && limit <= 2 * MOST * 2);
        kani::cover!(limit == 10, "without a class");
    }

    /// Whoever is not beyond their limit does not lose by learning, and does not get beyond it. All
    /// that they are told of adds up. This is for all that the two proofs above allow.
    #[kani::proof]
    fn learning_costs_nothing() {
        let (before, by, most, limit) = (kani::any(), kani::any(), kani::any(), kani::any());
        kani::assume(0 <= before && before < limit && limit <= 4 * MOST);
        kani::assume(0 <= by && by <= LARGEST);
        kani::assume(0 <= most && most <= MOST_AT_ONCE);
        let after = kept(before, by, most, limit);
        assert!(before <= after.experience && after.experience <= limit);
        assert!(0 <= after.gained && after.gained <= most);
        // What they are told that they lost is one more than it is if they are full.
        let kept = after.experience - before;
        assert!(kept + after.wasted == by);
        kani::cover!(after.full && after.gained < by, "both limits");
        kani::cover!(!after.full && after.experience > before, "more");
    }

    #[kani::proof]
    fn nobody_has_less_than_none() {
        let (before, by) = (any_experience(), kani::any());
        let after = lost(before, by);
        assert!(0 <= after && after <= before);
        assert!(by < 0 || after == 0 || before - after == by as i64);
        kani::cover!(after == 0 && before > 0, "all of it");
        kani::cover!(0 < after && after < before, "some of it");
    }

    #[kani::proof]
    fn nobody_learns_by_dying() {
        let (before, who) = (any_experience(), any_learner());
        let after = after_death(before, who);
        assert!(0 <= after && after <= before);
        // Nobody is left with enough for a level.
        let highest = who.highest();
        let mortal = 2 <= highest && highest <= HIGHEST_MORTAL;
        assert!(!mortal || after < for_next(highest));
        kani::cover!(after == 0 && before > 0, "all is lost");
        kani::cover!(0 < after && after < before, "one point is missing");
        kani::cover!(after == before && before > 0, "nothing is lost");
    }
}
