//! One command between a program keeping three values and looking at them again.
//! `rules::handles` proves that later births differ and retired births stay gone.
//! The program can observe only identity, presence and death. Give the two
//! births of each kind distinct names and allow every change of those facts.

use super::Value;
use crate::moment::{Acting, Deaths, Holds, Moment};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Who {
    First,
    Next,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    First,
    Next,
}

type Kept = Value<Who, What, u8>;

struct Cast {
    // None once gone or before arrival, otherwise whether dead.
    first: Option<bool>,
    next: Option<bool>,
    item: bool,
    other: bool,
}

impl Cast {
    fn person(&self, who: Who) -> Option<bool> {
        match who {
            Who::First => self.first,
            Who::Next => self.next,
        }
    }
}

impl Holds<Who> for Cast {
    fn holds(&self, who: Who) -> bool {
        self.person(who).is_some()
    }
}

impl Holds<What> for Cast {
    fn holds(&self, what: What) -> bool {
        match what {
            What::First => self.item,
            What::Next => self.other,
        }
    }
}

impl Deaths<Who> for Cast {
    type Death = Who;

    fn who_died(&self, who: &Who) -> Who {
        *who
    }

    fn is_dead(&self, who: Who) -> bool {
        self.person(who).unwrap_or_default()
    }
}

enum Instead {
    Neither,
    Person,
    Item,
    LastWords,
}

fn after_a_command(instead: Instead) {
    let (gone, lost, dead, also_dead): (bool, bool, bool, bool) =
        (kani::any(), kani::any(), kani::any(), kani::any());
    kani::cover!(gone && !lost, "just the character goes");
    kani::cover!(lost && !gone, "just the item goes");
    kani::cover!(
        gone && lost && dead && also_dead,
        "the owner and the next arrival both die"
    );
    kani::cover!(!gone && !lost && dead, "the one who died still speaks");
    let mut cast = Cast {
        first: Some(dead),
        next: None,
        item: true,
        other: false,
    };
    let (who, what) = (Who::First, What::First);
    let mut moment = Moment::begins();
    let mut person = Kept::Character(Some(who)).now(&cast, &moment).kept();
    let mut item = Kept::Item(Some(what)).now(&cast, &moment).kept();
    // A room is kept by identity alone. It can also be the null room.
    let place: Option<u8> = kani::any();
    let room = Kept::Room(place).now(&cast, &moment).kept();
    let (acting, next) = moment.last(&cast, who).unwrap().begins();

    assert!(acting == who);
    if gone {
        cast.first = None;
    }
    if lost {
        cast.item = false;
    }
    cast.next = Some(also_dead);
    cast.other = true;
    let (arrival, other) = (Who::Next, What::Next);
    assert!(next.here(&cast, arrival).is_some());
    assert!(next.here(&cast, other).is_some());
    let mut death = dead.then_some(acting);
    match instead {
        Instead::Person if gone => person = Kept::Character(Some(arrival)),
        Instead::Item if lost => item = Kept::Item(Some(other)),
        Instead::LastWords if gone && dead => death = Some(arrival),
        _ => {}
    }
    let room = room.now(&cast, next);
    assert!(room.is_true() == place.is_some());
    assert!(matches!(room.kept(), Kept::Room(id) if id == place));
    kani::cover!(gone && lost && place.is_some(), "only the room remains");
    let person = person.now(&cast, next).kept();
    let item = item.now(&cast, next).kept();
    assert!(matches!(person, Kept::Character(c) if c == (!gone).then_some(who)));
    assert!(matches!(item, Kept::Item(i) if i == (!lost).then_some(what)));

    let speaks = next.acting(&cast, acting, death.as_ref());
    match speaks {
        None => assert!(gone),
        Some(Acting::Lives(one)) => assert!(!gone && !dead && one.id() == who),
        Some(Acting::Dies(one)) => assert!(!gone && dead && one.id() == who),
    }
    match next.acting(&cast, arrival, death.as_ref()) {
        None => assert!(also_dead),
        Some(Acting::Lives(one)) => assert!(!also_dead && one.id() == arrival),
        Some(Acting::Dies(_)) => panic!("a death belongs only to its owner"),
    }
}

#[kani::proof]
fn a_replacement_gets_neither_a_variable_nor_last_words() {
    after_a_command(Instead::Neither);
}

#[kani::proof]
#[kani::should_panic]
fn another_person_in_the_variable_is_noticed() {
    after_a_command(Instead::Person);
}

#[kani::proof]
#[kani::should_panic]
fn another_item_in_the_variable_is_noticed() {
    after_a_command(Instead::Item);
}

#[kani::proof]
#[kani::should_panic]
fn passing_the_death_to_the_next_one_is_noticed() {
    after_a_command(Instead::LastWords);
}
