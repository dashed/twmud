//! Psionic skills that name somebody anywhere in the world.

use super::feats::{BY_ONE_DRAW, usual};
use super::{Able, Drawn, Mana, Played, UserScene};
use crate::channels::log::all_gods_read;
use crate::commands::{Group, whole};
use crate::find::{self, People, Wanted};
use crate::gateways::gates;
use crate::gods::through;
use crate::movement::may_travel;
use crate::pulse::ROUND;
use crate::spells::working::is_god;
use crate::telling::{Act, Telling, To};
use crate::world::flags::RoomFlags;
use crate::world::live::{CharacterId, RoomId};
use crate::world::trust::LORD;

fn target(stage: &impl Played, name: &[u8]) -> Option<CharacterId> {
    find::person(stage, stage.player(), Wanted::read(name), People::World)
}

/// Seeing a room from afar requires no right to travel there. An immortal cannot be the target.
pub(super) fn scry(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let Some(to) = target(stage, whole(able.argument())) else {
        return stage.tell(me, "You can't sense that person anywhere.\n\r");
    };
    let Some(room) = stage.world().room_of(to).filter(|_| !is_god(stage, to)) else {
        return stage.tell(me, "Your mind is not strong enough.\n\r");
    };
    let drawn = able.before_cost(stage, &usual(0), |stage, drawn| {
        if drawn == Drawn::Badly {
            stage.tell(me, "You cannot open a window at this time.\n\r");
        }
        drawn
    });
    if drawn == Drawn::Well {
        stage.tell(me, "You close your eyes and envision your target...\n\r");
        stage.looks_into(room);
    }
    stage.waits(2 * ROUND);
}

/// A god who may transfer others can reach places where ordinary travel is forbidden.
/// The brotherhood and the rank of lord are still checked separately.
fn destination(stage: &impl Played, to: CharacterId) -> Option<RoomId> {
    let me = stage.player();
    let world = stage.world();
    let there = world.room_of(to)?;
    let flags = world.room(there)?.flags;
    let allowed = (may_travel(stage, me, to) || through::has(world, me, Group::Transfer))
        && !flags.has(RoomFlags::BRUJAH_RM)
        && (!flags.has(RoomFlags::GOD_RM) || world.rank(me).trust >= LORD);
    allowed.then_some(there)
}

pub(super) fn gateway(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let name = whole(able.argument());
    let Some(to) = target(stage, name) else {
        return stage.tell(
            me,
            "You cannot open a gateway to someone that does not exist.\n\r",
        );
    };
    let Some(here) = stage.world().room_of(me) else {
        return;
    };
    if stage.world().room_of(to) == Some(here) {
        let act = Act::new("That would be a waste of energy, $N is right here.", me);
        return stage.act(&act.towards(to), To::Actor);
    }
    let skill = able.skill();
    let Some(there) = destination(stage, to) else {
        stage.tell(
            me,
            "An unseen force prevents you from opening a gateway.\n\r",
        );
        return stage.takes_mana(Mana::Half.of(skill.terms()));
    };
    if able.draw(stage, &BY_ONE_DRAW) == Drawn::Badly {
        let text = "You lose your concentration and fail to open a dimensional gateway.";
        stage.act(&Act::new(text, me), To::Actor);
        let seen = "$n loses $s concentration and fails to open a dimensional gateway.";
        stage.act(&Act::new(seen, me).hidden(), To::Room);
        return stage.takes_mana(Mana::Half.of(skill.terms()));
    }
    let Some(ends) = gates::open(stage, here, there, skill) else {
        all_gods_read(stage, "screwup in gateway.");
        return stage.tell(
            me,
            "Gateways are currently experiencing technical difficulty.\n\r",
        );
    };
    let own = "You close your eyes and concentrate intensely...";
    let seen = "$n closes $s eyes and concentrates intensely...";
    stage.act(&Act::new(own, me), To::Actor);
    stage.act(&Act::new(seen, me).hidden(), To::Room);
    for gate in ends {
        let text = "$CBIn a blinding flash of light a dimensional gateway appears!$CN";
        stage.act(&Act::new(text, gate), To::Room);
    }
    stage.waits(ROUND);
}
