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
