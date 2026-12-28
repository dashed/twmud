//! Who sees whom, a thing, and the room around them: `CAN_SEE` and `CAN_SEE_OBJ` in utility.c and
//! `sees_room` in gmcp.c, which are `sees`, `sees_item` and `sees_room` in Rust.
//!
//! Both are asked about the same two people in two rooms, of whom nothing is known but what the server
//! looks at. Whether somebody gives light to a room is an answer here. That the `World` says the same of
//! its people and rooms, `movement::everybody_sees_whom_they_see_in_the_server` compares.

use game::class::{Class, ClassSet, Classes, Levels};
use game::sight::{Looks, Rank, sees, sees_item, sees_room};
use game::world::code::Coded;
use game::world::live::Light;
use game::world::trust::Trust;
use rules::position::Position;

/// `struct eyes` in sight.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Eyes {
    body: u64,
    affected: u64,
    room: i64,
    commands: i32,
    chosen: i32,
    sees_unseen: i32,
    classes: u16,
    trust: i8,
    unseen_below: i8,
    position: i8,
    is_night: bool,
    is_somewhere: bool,
    is_lit: bool,
    level: u8,
    levels: [u8; 11],
}

unsafe extern "C" {
    fn cpp_sees(own: &Eyes, others: &Eyes) -> i32;
    fn cpp_sees_item(own: &Eyes, item: u64) -> i32;
    fn cpp_sees_room(own: &Eyes) -> i32;
}

// structs.h
const ACT_ISNPC: u64 = 1 << 3;
const ACT_IMMORTAL: u64 = 1 << 11;
const ACT_POLYSELF: u64 = 1 << 14;
const AFF_BLIND: u64 = 0x0000_0001;
const AFF_INVISIBLE: u64 = 0x0000_0002;
const AFF_DETECT_INVISIBLE: u64 = 0x0000_0008;
const AFF_INFRAVISION: u64 = 0x0000_8000;
const AFF_HIDE: u64 = 0x0010_0000;
const AFF_TRUE_SIGHT: u64 = 0x0200_0000;
const AFF_GREAT_SIGHT: u64 = 0x4000_0000;
const PLR_MASK: i32 = 1 << 13;
const GCMD_HIGH: i32 = 1 << 30;
const DARK: i64 = 1 << 0;
const ITEM_INVISIBLE: u64 = 1 << 5;

impl Eyes {
    /// Anybody. What makes a god, no monster has, and no shape: only a player has a rank.
    fn anybody() -> Eyes {
        let is: Eyes = kani::any();
        kani::assume(is.body & ACT_ISNPC == 0 || is.trust == 0 && is.commands == 0);
        is
    }

    fn looks(&self) -> Looks {
        let is = |flag| self.affected & flag != 0;
        let classes = Classes {
            set: ClassSet(self.classes),
            levels: Levels(self.levels),
        };
        let is_purely = |class| classes.is_pure() && classes.set.has(class);
        let is_monster = self.body & ACT_ISNPC != 0 && self.body & ACT_POLYSELF == 0;
        Looks {
            rank: Rank {
                trust: Trust::from_number(self.trust),
                sees_everybody: self.commands & GCMD_HIGH != 0,
                unseen_below: self.unseen_below.into(),
                sees_unseen: self.sees_unseen,
                masked: self.chosen & PLR_MASK != 0,
                pure_thief: is_purely(Class::Thief),
                pure_psionicist: is_purely(Class::Psionicist),
                ..Rank::default()
            },
            immortal: self.trust != 0 || is_monster && self.body & ACT_IMMORTAL != 0,
            blind: is(AFF_BLIND),
            great_sight: is(AFF_GREAT_SIGHT),
            true_sight: is(AFF_TRUE_SIGHT),
            infravision: is(AFF_INFRAVISION),
            hidden: is(AFF_HIDE),
            invisible: is(AFF_INVISIBLE),
            detects_invisible: is(AFF_DETECT_INVISIBLE),
            level: self.level.into(),
        }
    }

    fn light(&self) -> Option<Light> {
        self.is_somewhere.then_some(Light {
            always_dark: self.room & DARK != 0,
            night: self.is_night,
            lit: self.is_lit,
        })
    }
}

type Sees = fn(&Looks, Option<Light>, &Looks, Option<Light>) -> bool;

fn people_are_seen_the_same(sees: Sees) {
    let (own, others) = (Eyes::anybody(), Eyes::anybody());
    let there = unsafe { cpp_sees(&own, &others) } != 0;
    let (viewer, other) = (own.looks(), others.looks());
    let here = sees(&viewer, own.light(), &other, others.light());
    assert!(here == there);
    kani::cover!(there && other.hidden && !viewer.immortal, "found");
    kani::cover!(there && other.invisible && !viewer.immortal, "detected");
    kani::cover!(!there && viewer.immortal, "above a god");
    kani::cover!(!there && !viewer.blind && !own.is_somewhere, "in no room");
}

fn things_are_seen_the_same(sees: fn(&Looks, Option<Light>, bool) -> bool) {
    let own = Eyes::anybody();
    // The server reads the light of no room, and nobody asks it from there.
    kani::assume(own.is_somewhere);
    let item = kani::any();
    let there = unsafe { cpp_sees_item(&own, item) } != 0;
    let invisible = item & ITEM_INVISIBLE != 0;
    let here = sees(&own.looks(), own.light(), invisible);
    assert!(here == there);
    kani::cover!(there && invisible, "an invisible thing");
    kani::cover!(!there && !invisible, "a thing in the dark");
}

#[kani::proof]
#[kani::unwind(13)]
fn everybody_sees_the_same_people() {
    people_are_seen_the_same(sees);
}

#[kani::proof]
#[kani::unwind(13)]
fn everybody_sees_the_same_things() {
    things_are_seen_the_same(sees_item);
}

fn rooms_are_seen_the_same(rule: impl Fn(&Looks, Coded<Position>, Light) -> bool) {
    let own = Eyes::anybody();
    let there = unsafe { cpp_sees_room(&own) } != 0;
    let position = Coded::from_number(own.position);
    let here = own
        .light()
        .is_some_and(|light| rule(&own.looks(), position, light));
    assert!(here == (there && own.is_somewhere));
    kani::cover!(here && own.position == 10, "above the named positions");
    kani::cover!(
        own.is_somewhere && !there && own.position < 0,
        "below the named positions"
    );
    kani::cover!(there && own.is_night && !own.is_lit, "in the dark");
}

#[kani::proof]
#[kani::unwind(13)]
fn everybody_sees_the_same_rooms() {
    rooms_are_seen_the_same(sees_room);
}

/// Whoever is stunned looks around.
#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn a_room_seen_by_the_stunned_here_is_noticed() {
    rooms_are_seen_the_same(|viewer, position, light| {
        let position = if position == Position::Stunned.into() {
            Position::Standing.into()
        } else {
            position
        };
        sees_room(viewer, position, light)
    });
}

/// Whoever stands in the light sees nobody in the dark.
#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn one_light_for_both_here_is_noticed() {
    people_are_seen_the_same(|viewer, light, other, others| {
        sees(viewer, light, other, others.and(light))
    });
}

/// By day a room that is always dark shows its things, and nobody who is there.
#[kani::proof]
#[kani::unwind(13)]
#[kani::should_panic]
fn things_as_dark_as_people_here_are_noticed() {
    things_are_seen_the_same(|viewer, light, invisible| {
        sees_item(
            viewer,
            light.filter(|light| light.shows_people()),
            invisible,
        )
    });
}
