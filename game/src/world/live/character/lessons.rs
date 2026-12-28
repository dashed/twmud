//! What the dungeon masters ask for, and what they give for it. In spec_dm.c
//! each kind keeps its list, while each teacher remembers a single choice.

use super::search::Duty;
use super::{CharacterId, Condition, Conditions, World};
use crate::class::{Class, ClassSet};
use crate::random::Random;
use crate::skills::Skill;
use crate::world::code::ItemKind;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{ItemId, Place};
use crate::world::making;
use crate::world::number::{ItemNumber, MonsterNumber};
use rules::effects::numbers::Numbers;

const PRICE: u32 = 900_000;
const MOST: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(crate) enum Lesson {
    HitPoints,
    Mana,
    Strength,
    Intelligence,
    Wisdom,
    Dexterity,
    Constitution,
    Hunger,
    Thirst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offering {
    pub number: ItemNumber,
    pub modifier: i32,
}

/// What the first one of this kind has found.
pub(crate) enum Warning {
    Empty,
    TooMany,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    Gone,
    WrongItem,
    Experience,
    Gold,
}

pub(crate) enum Note {
    OverSixHundred,
    NoClass,
    UnknownItem,
}

impl Lesson {
    /// Arnold can teach hit points in a world that gives him the special
    /// flag. In the shipped world he has no assignment when he appears.
    pub(crate) fn of(MonsterNumber(number): MonsterNumber) -> Option<Self> {
        Some(match number {
            20 => Self::HitPoints,
            21 => Self::Mana,
            22 => Self::Strength,
            23 => Self::Intelligence,
            24 => Self::Wisdom,
            25 => Self::Dexterity,
            26 => Self::Constitution,
            27 => Self::Hunger,
            28 => Self::Thirst,
            _ => return None,
        })
    }

    /// The affect and its minimum in dm_table. For food or drink it
    /// must be this very spell in a staff or a wand.
    pub(crate) fn asks(self) -> (i16, i32) {
        match self {
            Self::HitPoints => (13, 20),
            Self::Mana => (12, 20),
            Self::Strength => (1, 2),
            Self::Intelligence => (3, 1),
            Self::Wisdom => (4, 1),
            Self::Dexterity => (2, 1),
            Self::Constitution => (5, 1),
            Self::Hunger | Self::Thirst => (0, Skill::HeroesFeast.number().into()),
        }
    }

    fn price(self, right: bool, experience: i64, gold: u32) -> Result<i64, Refusal> {
        let costs = match self {
            Self::HitPoints => 4_000_000,
            Self::Mana => 5_000_000,
            Self::Hunger | Self::Thirst => 9_000_000,
            _ => 25_000_000,
        };
        if !right {
            return Err(Refusal::WrongItem);
        }
        if experience < costs {
            return Err(Refusal::Experience);
        }
        if gold < PRICE {
            return Err(Refusal::Gold);
        }
        Ok(experience - costs)
    }

    /// For every kind above the limit, even one that does not count,
    /// make_object with NORAND draws the tick before the copy goes away.
    /// Two matching effects on one item give two entries.
    fn offers(self, world: &World, random: &mut impl Random) -> (Vec<Offering>, Option<Warning>) {
        let (affect, minimum) = self.asks();
        let mut list = Vec::new();
        let kinds = world.item_kinds();
        for (index, kind) in kinds.iter().enumerate() {
            let number = kind.number;
            if kinds.place(number) != Some(index)
                || world.item_count(number).is_none_or(|n| n.limit <= 10)
            {
                continue;
            }
            let _ = making::beat(random);
            let mut add = |modifier| {
                if list.len() == MOST {
                    return false;
                }
                list.push(Offering { number, modifier });
                true
            };
            if affect == 0 {
                if matches!(kind.kind.known(), Some(ItemKind::Staff | ItemKind::Wand))
                    && kind.values[3] == minimum
                    && !add(0)
                {
                    return (list, Some(Warning::TooMany));
                }
            } else {
                for effect in &kind.effects {
                    if effect.on == affect
                        && effect.by >= i64::from(minimum)
                        && !add(effect.by as i32)
                    {
                        return (list, Some(Warning::TooMany));
                    }
                }
            }
        }
        let warning = list.is_empty().then_some(Warning::Empty);
        (list, warning)
    }

    /// Multiclass players use the least multiplier of all their classes.
    /// The table holds twice each multiplier.
    fn factor(self, classes: ClassSet) -> Option<i32> {
        let row = match self {
            Self::HitPoints => [2, 2, 5, 3, 4, 2, 2, 4, 4, 2, 2],
            Self::Mana => [5, 5, 2, 2, 3, 4, 5, 3, 5, 2, 2],
            _ => [2; Class::ALL.len()],
        };
        let mut least = None;
        for class in Class::ALL {
            if classes.has(class) {
                let value = row[class as usize];
                least = Some(least.map_or(value, |had: i32| had.min(value)));
            }
        }
        least
    }

    /// The purchase changes the numbers as they stand with all equipment
    /// and magic. A customer still pays if as high as this can take them.
    fn improves(self, now: &mut Numbers, classes: ClassSet, modifier: Option<i32>) -> Option<Note> {
        let mut note = None;
        let mut scale = |amount: i32| {
            let Some(factor) = self.factor(classes) else {
                note = Some(Note::NoClass);
                return amount;
            };
            let Some(by) = modifier else {
                note = Some(Note::UnknownItem);
                return amount;
            };
            let gain = amount.wrapping_mul(factor).wrapping_mul(by) / (2 * self.asks().1);
            gain.max(1)
        };
        let to_eighteen = |value: &mut i8, by: i32| {
            *value = i32::from(*value).saturating_add(by).min(18) as i8;
        };
        match self {
            Self::HitPoints => {
                let had = now.most_hit_points;
                let amount = match had {
                    ..200 => 13,
                    200..300 => 10,
                    300..400 => 8,
                    400..500 => 7,
                    500..600 => 6,
                    _ => return Some(Note::OverSixHundred),
                };
                now.most_hit_points = had.wrapping_add(scale(amount));
            }
            Self::Mana => {
                let had = now.more_mana;
                let amount = match had {
                    ..=0 => 5,
                    1..=50 => 4,
                    51..=100 => 3,
                    101..=150 => 2,
                    _ => 1,
                };
                now.more_mana = had.wrapping_add(scale(amount) as i16);
            }
            Self::Strength if now.strength.points >= 18 => {
                now.strength.percent = i32::from(now.strength.percent)
                    .saturating_add(scale(10))
                    .min(100) as i16;
            }
            Self::Strength => to_eighteen(&mut now.strength.points, scale(1)),
            Self::Intelligence => to_eighteen(&mut now.intelligence, scale(1)),
            Self::Wisdom => to_eighteen(&mut now.wisdom, scale(1)),
            Self::Dexterity => to_eighteen(&mut now.dexterity, scale(1)),
            Self::Constitution => to_eighteen(&mut now.constitution, scale(1)),
            Self::Hunger | Self::Thirst => (),
        }
        note
    }
}

impl World {
    pub(crate) fn offerings(&self, lesson: Lesson) -> &[Offering] {
        self.lessons.get(&lesson).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn wants(&self, teacher: CharacterId) -> Option<ItemNumber> {
        match self.character(teacher)?.duty {
            Duty::Lesson(wanted) => wanted,
            _ => None,
        }
    }

    fn wants_now(&mut self, teacher: CharacterId, wanted: Option<ItemNumber>) {
        if let Some(is) = self.characters.get_mut(teacher) {
            is.duty = Duty::Lesson(wanted);
        }
    }

    pub(crate) fn another_request(
        &mut self,
        teacher: CharacterId,
        lesson: Lesson,
        random: &mut impl Random,
    ) {
        let list = self.offerings(lesson);
        if list.is_empty() {
            return self.wants_now(teacher, None);
        }
        let pick = random.number(0, list.len() as i32 - 1);
        let wanted = list.get(pick as usize).map(|item| item.number);
        self.wants_now(teacher, wanted);
    }

    /// Index zero doubles as no choice yet, as in act_ptr. A list with
    /// no items stays empty and costs no further draws.
    pub(crate) fn first_request(
        &mut self,
        teacher: CharacterId,
        lesson: Lesson,
        random: &mut impl Random,
    ) -> Option<Warning> {
        let mut warning = None;
        if !self.lessons.contains_key(&lesson) {
            let (items, notice) = lesson.offers(self, random);
            self.lessons.insert(lesson, items);
            warning = notice;
        }
        if self.request_of(teacher).is_none() {
            self.another_request(teacher, lesson, random);
        }
        warning
    }

    pub(crate) fn request_of(&self, teacher: CharacterId) -> Option<ItemNumber> {
        let number = self.wants(teacher)?;
        (self.item_kinds().place(number)? != 0).then_some(number)
    }

    /// A master accepts any one of the list. Even an unaffordable offer
    /// changes what they ask for. When two effects match, the last counts.
    /// The caller lets the room see the offering and then removes it.
    pub(crate) fn paid_lesson(
        &mut self,
        teacher: CharacterId,
        who: CharacterId,
        item: ItemId,
    ) -> Result<Option<Note>, Refusal> {
        use Refusal::Gone;
        let kind = self.numbered_monster(teacher).ok_or(Gone)?;
        let lesson = Lesson::of(kind).ok_or(Gone)?;
        if self.place(item) != Some(Place::Carried(who))
            || self.room_of(teacher) != self.room_of(who)
        {
            return Err(Gone);
        }
        let entry = self.item(item).ok_or(Gone)?.entry();
        let number = self.item_kinds().indexed_number(entry);
        let modifier = self
            .offerings(lesson)
            .iter()
            .rev()
            .find(|one| Some(one.number) == number)
            .map(|one| one.modifier);
        if modifier.is_some() {
            self.wants_now(teacher, number);
        }
        let right = match self.wants(teacher) {
            Some(wanted) => number == Some(wanted),
            // Both the empty list and an item without any kind have index -1.
            None => self.item_kinds().place(entry).is_none(),
        };
        let pupil = self.character(who).ok_or(Gone)?;
        if pupil.player().is_none() {
            return Err(Gone);
        }
        let left = lesson.price(
            right,
            pupil.life().experience(),
            self.money(who).ok_or(Gone)?.in_hand(),
        )?;
        let mut now = self.numbers_of(who).ok_or(Gone)?;
        let classes = self.classes_of(who).ok_or(Gone)?.set;
        let note = lesson.improves(&mut now, classes, modifier);
        self.pay(Purse::Hand(who), Purse::Outside(Outside::Spent), PRICE)
            .map_err(|_| Refusal::Gold)?;
        self.is_robbed_of_experience(who, left);
        if let Some(person) = self.characters.get_mut(who) {
            let seen = person.conditions;
            let drunk = seen.of(Condition::Drunk);
            match lesson {
                Lesson::Hunger => {
                    person.conditions = Conditions::new(drunk, -1, seen.of(Condition::Quenched))
                }
                Lesson::Thirst => {
                    person.conditions = Conditions::new(drunk, seen.of(Condition::Full), -1)
                }
                _ => self.is_seen_as(who, now),
            }
        }
        if let Some(is) = self.characters.get_mut(teacher) {
            is.duty = Duty::Free;
        }
        Ok(note)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(12)]
    fn both_prices_for_a_lesson() {
        let lesson: Lesson = kani::any();
        let experience: i64 = kani::any();
        let gold: u32 = kani::any();
        let right: bool = kani::any();
        let cost = match lesson {
            Lesson::HitPoints => 4,
            Lesson::Mana => 5,
            Lesson::Hunger | Lesson::Thirst => 9,
            _ => 25,
        } * 1_000_000_i64;
        let price = lesson.price(right, experience, gold);
        match price {
            Ok(left) => {
                assert!(right && gold >= 900_000 && left >= 0);
                assert_eq!(experience - left, cost);
            }
            Err(Refusal::WrongItem) => assert!(!right),
            Err(Refusal::Experience) => assert!(right && experience < cost),
            Err(Refusal::Gold) => assert!(right && experience >= cost && gold < 900_000),
            Err(Refusal::Gone) => assert!(false),
        }
        kani::cover!(price == Ok(0) && gold == 900_000, "exactly enough");
        kani::cover!(
            price == Err(Refusal::Experience) && experience == cost - 1 && gold == 0,
            "experience first"
        );
        kani::cover!(
            price == Err(Refusal::Gold) && gold == 899_999,
            "one coin short"
        );
        kani::cover!(
            price == Err(Refusal::WrongItem) && experience >= cost && gold >= 900_000,
            "not on the list"
        );
        // Compare the minimum with the sets of classes at each rate.
        use Class::*;
        let set = ClassSet(kani::any());
        let has = |a, b| set.has(a) || set.has(b);
        let some = (set.0 & 0x07ff) != 0;
        let expected = match lesson {
            Lesson::Mana if has(Warrior, Thief) || has(Monk, Bard) => 2,
            Lesson::Mana if has(Paladin, Ranger) => 3,
            Lesson::Mana if set.has(Druid) => 4,
            Lesson::Mana => 5,
            Lesson::HitPoints if has(Mage, Cleric) || has(Druid, Psionicist) || has(Monk, Bard) => {
                2
            }
            Lesson::HitPoints if set.has(Thief) => 3,
            Lesson::HitPoints if has(Paladin, Ranger) || set.has(Shifter) => 4,
            Lesson::HitPoints => 5,
            _ => 2,
        };
        let factor = lesson.factor(set);
        assert_eq!(factor, some.then_some(expected));
        kani::cover!(factor.is_none(), "no class");
        kani::cover!(
            lesson == Lesson::Mana && set.has(Mage) && set.has(Thief) && factor == Some(2),
            "a mage and a thief"
        );
        kani::cover!(
            lesson == Lesson::Mana && factor == Some(5),
            "the greatest factor"
        );

        // The grandfathered rule for hit points is seldom used.
        // At the minimum modifier these classes have a factor of one.
        let classes = ClassSet((1 << Mage as u8) | (1 << Thief as u8));
        let hp: i32 = kani::any();
        let mana: i16 = kani::any();
        let mut now = Numbers {
            most_hit_points: hp,
            more_mana: mana,
            ..Numbers::default()
        };
        let note = Lesson::HitPoints.improves(&mut now, classes, Some(20));
        let gain = 1
            + 3 * i32::from(hp < 200)
            + 2 * i32::from(hp < 300)
            + i32::from(hp < 400)
            + i32::from(hp < 500)
            + i32::from(hp < 600)
            + i32::from(hp < 800)
            + i32::from(hp < 1000)
            + i32::from(hp < 1200)
            + i32::from(hp < 1500);
        if hp < 600 {
            assert!(note.is_none());
            assert_eq!(now.most_hit_points, hp + gain);
        } else {
            assert!(matches!(note, Some(Note::OverSixHundred)));
            assert_eq!(now.most_hit_points, hp);
        }
        kani::cover!(
            hp == 599 && now.most_hit_points == 605,
            "last purchase below six hundred"
        );
        kani::cover!(hp == 600 && now.most_hit_points == 600, "at six hundred");
        let note = Lesson::Mana.improves(&mut now, classes, Some(20));
        let gain = 1
            + i16::from(mana < 1)
            + i16::from(mana < 51)
            + i16::from(mana < 101)
            + i16::from(mana < 151);
        assert!(note.is_none());
        assert_eq!(now.more_mana, mana.wrapping_add(gain));
        kani::cover!(mana == 50 && now.more_mana == 54, "last gain of four");
    }
}
