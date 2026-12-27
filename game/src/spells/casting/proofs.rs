//! What Kani proves for every value: `conformance/prove.sh`.

use super::{Art, Cast, End, Page, Price};
use crate::random::Random;
use crate::skills::Skill;

/// Any number that can be drawn.
struct Any;

impl Random for Any {
    fn number(&mut self, low: i32, high: i32) -> i32 {
        kani::any_where(|number| (low..=high).contains(number))
    }

    fn number_range(&mut self, low: i32, high: i32) -> i32 {
        self.number(low, high)
    }
}

/// However a cast goes and ends, nobody pays more than the spell costs, a song and a god cost
/// nothing, and whoever pays with a page pays no mana and learns nothing.
#[kani::proof]
fn nobody_pays_more_than_the_price() {
    let art: Art = kani::any();
    let is_god: bool = kani::any();
    let (had_the_page, has_the_page): (bool, bool) = kani::any();
    let spell = Skill::ALL[kani::any_where::<usize, _>(|place| *place < Skill::ALL.len())];
    let cast = Cast { art, spell, is_god };
    let focused = cast.concentrate(kani::any(), had_the_page, &mut Any);
    let is_lost = focused.is_err();
    let price = match focused {
        Ok(focused) => focused.end(kani::any::<End>(), has_the_page),
        Err(price) => price,
    };
    let full = i32::from(spell.terms().mana);
    let Price {
        mana,
        page,
        teaches,
    } = price;
    assert!((0..=full).contains(&mana));
    assert!(!is_lost || (!is_god && mana <= full / 2));
    assert!(page.is_none() || (mana == 0 && teaches.is_none() && has_the_page));
    assert!(!is_god || mana == 0);
    assert!(art == Art::Magic || (mana == 0 && page.is_none() && teaches.is_none()));
    assert!(page.is_none_or(|page| page == spell) && teaches.is_none_or(|one| one == spell));
    kani::cover!(is_lost && mana > 0);
    kani::cover!(!is_lost && mana == full && full > 0);
    kani::cover!(page.is_some());
    kani::cover!(art == Art::Song && is_lost);
}

/// A mortal casting 'bless' without a page. Either class permits the spell,
/// but a level left on its own does not. Assume a living target in the room.
#[kani::proof]
#[kani::unwind(16)]
fn a_cleric_casts_bless_at_thirteen() {
    use super::{Caster, Refusal, Wish};
    use crate::class::{Class, ClassSet, Classes, Levels};
    use crate::skills::{Known, Learner};
    use rules::abilities::{CutAbilities, Limit};
    use rules::effects::numbers::Numbers;
    use rules::position::Position;

    let set = ClassSet(kani::any());
    let (cleric, paladin): (u8, u8) = kani::any();
    let mut levels = Levels::one(Class::Cleric, cleric);
    levels.0[Class::Paladin as usize] = paladin;
    let numbers = Numbers {
        intelligence: 10,
        ..Numbers::default()
    };
    let learner = Learner {
        classes: Classes { set, levels },
        abilities: CutAbilities::of(&numbers, Limit::Mortal { race: 0 }),
        alignment: 0,
        is_woman: false,
        race: 0,
    };
    let caster = Caster {
        is_god: false,
        learner,
        has_skills: true,
        position: Position::Standing,
        mana: kani::any(),
        is_charmed: false,
        is_a_gods: false,
        is_humanoid: true,
        hands_are_full: false,
        pages: Vec::new(),
        silence: None,
        in_peace: kani::any(),
    };
    let knows = set.has(Class::Cleric) && cleric >= 13 || set.has(Class::Paladin) && paladin >= 14;
    let cast =
        Wish::new(Art::Magic, &caster, b"'bless'", &mut Any).and_then(|wish| wish.say(&caster));
    if !knows {
        assert!(cast == Err(Refusal::NotLearned));
        kani::cover!(cleric == 13 && paladin == 0);
        return;
    }
    if caster.mana < 2 {
        assert!(cast == Err(Refusal::NoMana));
        kani::cover!(caster.mana == 1);
        return;
    }
    let cast = cast.unwrap();
    assert!(cast.spell == Skill::Bless && cast.wait() == Some(12));
    let chance = cast.spell.chance(Known(95), &learner);
    assert!(chance == 95);
    let (price, expected) = match cast.concentrate(chance, false, &mut Any) {
        Ok(focused) => (focused.end(End::Done, false), 2),
        Err(price) => (price, 1),
    };
    assert!(price.mana == expected && price.teaches == Some(Skill::Bless) && price.page.is_none());
    kani::cover!(cleric == 13 && paladin == 0 && expected == 2 && caster.mana == 2);
    kani::cover!(cleric == 0 && paladin == 14 && expected == 1);
}

/// A page is read once more each time until it is blank, and one with 1,000 or more forever.
#[kani::proof]
fn a_page_is_used_up_or_lasts() {
    let page = Page(kani::any());
    match page.read() {
        Some(left) => assert!(left.0 > 0 && (left.0 == page.0) == (page.0 >= 1000)),
        None => assert!(page.0 <= 1),
    }
    kani::cover!(page.read().is_none());
    kani::cover!(page.read() == Some(page));
    kani::cover!(page.read() == Some(Page(1)));
}
