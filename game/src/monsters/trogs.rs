//! The troglodytes call on their god. The shaman is a cleric the rest of the time.

use crate::find::{People, Wanted, person};
use crate::movement::come_into;
use crate::newcomers;
use crate::random::Random;
use crate::sight::can_see;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Kind};
use crate::world::number::MonsterNumber;

use super::abilities::Scene;

pub(super) const GOLGAR: i32 = 21124;

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Guest {
    player: bool,
    visible: bool,
    level: u8,
}

fn needs_help(mut guests: impl Iterator<Item = Guest>) -> bool {
    guests.any(|other| other.player && other.level > 20 && other.visible)
}

/// The intruder may be somebody else than the one the shaman fights.
/// When the god is there, even a silent turn takes the place of a spell.
pub(super) fn calls(scene: &mut impl Scene, who: CharacterId) -> bool {
    if scene.world().opponent(who).is_none() || scene.random().number(0, 3) != 0 {
        return false;
    }
    let world = scene.world();
    let Some(room) = world.room_of(who) else {
        return false;
    };
    let guests = world.people(room).filter_map(|other| {
        let is = world.character(other)?;
        Some(Guest {
            player: is.kind() == Kind::Player,
            visible: can_see(scene, who, other),
            level: is.life().level(),
        })
    });
    if !needs_help(guests) {
        return false;
    }
    if person(scene, who, Wanted::read(b"golgar"), People::Here).is_some() {
        if scene.random().number(0, 2) == 0 {
            let words = "$n shouts 'Now you will die!'";
            scene.act(&Act::new(words, who), To::Room);
        }
        return true;
    }
    let words = "$n screams 'Golgar, I summon thee to aid thy servants!'";
    scene.act(&Act::new(words, who), To::Room);
    if scene.random().number(0, 8) == 0 {
        scene.act(
            &Act::new("There is a blinding flash of light!", who),
            To::Room,
        );
        if let Some(god) = newcomers::monster_or_log(scene, MonsterNumber(GOLGAR)) {
            let came = come_into(scene, god, room);
            debug_assert!(came.is_ok(), "the shaman is in the room");
        }
    }
    true
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_single_visible_player_above_twenty_suffices() {
        let guests: [Guest; 3] = kani::any();
        let wanted = needs_help(guests.into_iter());
        let mut best = 0;
        for g in guests {
            if g.visible && g.player {
                best = best.max(g.level);
            }
        }
        assert_eq!(wanted, best >= 21);
        kani::cover!(
            wanted
                && best == 21
                && guests[2].player
                && guests[2].visible
                && !guests[0].player
                && !guests[1].visible
        );
        kani::cover!(
            !wanted
                && best == 20
                && guests[1].level > 20
                && !guests[1].visible
                && guests[2].level > 20
                && !guests[2].player
        );
    }
}
