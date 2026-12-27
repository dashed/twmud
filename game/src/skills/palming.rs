//! What a thief takes, and who notices it.

use super::Skill;
use super::feats::BY_THE_STEPS;
use super::user::Played;
use super::using::{Able, Drawn, Scene};
use crate::carrying::{self, Handling};
use crate::class::Class;
use crate::commands::whole;
use crate::find::{Things, Wanted, item};
use crate::random::Random;
use crate::sight::is_immortal;
use crate::telling::{Act, Telling};
use crate::world::live::{CharacterId, ItemId};

/// What everybody in the room has to see through. The level as a thief counts for the hand,
/// the highest level for a god.
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Hand {
    known: u8,
    dexterity: u8,
    thief: u8,
    level: u8,
    immortal: bool,
}

impl Hand {
    fn noticed(&self, roll: i32, level: u8, wisdom: u8, immortal: bool) -> bool {
        let known = i32::from(self.known);
        let deft = known + (i32::from(self.dexterity) - 10) * 5 + i32::from(self.thief);
        let alert = i32::from(level) * 2 + (i32::from(wisdom) - 10) * 3;
        (self.immortal || immortal) && level >= self.level || roll > known.min(deft - alert)
    }
}

/// `do_palm` takes the item by the same rules as `get`. A pile stays a pile and no program of the
/// item runs. There is one roll for the whole room, only once the thief has it.
pub(super) fn palm(stage: &mut (impl Played + Handling), able: Able<'_>) {
    let me = stage.player();
    let name = whole(able.argument());
    if name.is_empty() {
        return stage.tell(me, "Yes, but palm what?\n\r");
    }
    let Some(thing) = item(stage, me, Wanted::read(name), Things::OnTheFloor) else {
        return stage.tell(me, "You do not see that item here.\n\r");
    };
    let taken = able.draw_first(stage, &BY_THE_STEPS, |stage| {
        carrying::take(stage, me, thing).then_some(Drawn::Well)
    });
    if taken == Some(Drawn::Well) {
        seen(stage, me, thing);
    }
}

fn seen(stage: &mut impl Played, me: CharacterId, thing: ItemId) {
    let roll = stage.random().number(1, 101);
    let world = stage.world();
    let (Some(room), Some(actor), Some(object)) =
        (world.room_of(me), world.character(me), world.item(thing))
    else {
        return;
    };
    let Some(quick) = world.abilities_of(me) else {
        return;
    };
    let hand = Hand {
        known: stage.known(Skill::Palm).0,
        dexterity: quick.dexterity(),
        thief: world
            .classes_of(me)
            .unwrap_or_default()
            .levels
            .of(Class::Thief),
        level: actor.life().level(),
        immortal: is_immortal(actor, &world.rank(me)),
    };
    let sees = |other: &CharacterId| {
        let (Some(who), Some(wise)) = (world.character(*other), world.abilities_of(*other)) else {
            return false;
        };
        let god = is_immortal(who, &world.rank(*other));
        *other != me && hand.noticed(roll, who.life().level(), wise.wisdom(), god)
    };
    let readers: Vec<_> = world.people(room).filter(sees).collect();
    let own = [
        b"You grab ".as_slice(),
        object.short_description.as_bytes(),
        b" from the ground as secretly as possible.\n\r",
    ]
    .concat();
    stage.tell(me, &own);
    let act = Act::new(
        "You notice $n trying to secretly grab $p from the ground.\n\r",
        me,
    )
    .with(thing);
    for reader in readers {
        stage.act_for(&act, reader);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No observer changes the odds of the next. A mortal has to beat both the guard
    /// and the cap of their own skill to go unnoticed.
    #[kani::proof]
    fn who_notices_a_hand() {
        let hand: Hand = kani::any();
        let roll: i32 = kani::any();
        kani::assume((1..=101).contains(&roll));
        let level: u8 = kani::any();
        let wisdom: u8 = kani::any();
        let immortal: bool = kani::any();
        let divine = (immortal || hand.immortal) && hand.level <= level;
        let trained = roll <= i32::from(hand.known);
        let quick = i32::from(hand.known) + i32::from(hand.thief) + 5 * i32::from(hand.dexterity);
        let watchful = 20 + 2 * i32::from(level) + 3 * i32::from(wisdom);
        let unnoticed = roll + watchful <= quick;
        kani::cover!(
            divine && hand.level == level && trained && unnoticed,
            "a god sees an equal"
        );
        kani::cover!(
            !divine && trained && roll + watchful == quick,
            "just quick enough"
        );
        kani::cover!(!divine && !trained && unnoticed, "only the cap counts");
        kani::cover!(!divine && trained && !unnoticed, "only the observer counts");
        assert!(hand.noticed(roll, level, wisdom, immortal) == (divine || !trained || !unnoticed));
    }
}
