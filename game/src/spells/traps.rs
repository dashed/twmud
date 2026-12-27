//! Traps on the floor and in what somebody takes. The first one across
//! a way has the only chance to go off, even when it misses.

use super::harm::{begin, for_hours};
use super::moves;
use super::saving::Saving;
use super::working::{Magic, People, reads, saves, show, show_actor};
use crate::channels::log::all_gods_read;
use crate::effects::change::Change;
use crate::effects::lasting::Joining;
use crate::fight::{self, Breath, Dying, Means, Strike};
use crate::random::Random;
use crate::scraps;
use crate::skills::{Skill, reaction};
use crate::telling::{Act, Phrase, Telling, To};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, Down, ItemId, Place, World};
use crate::world::number::Direction;
use rules::position::Position;

const MOVING: i32 = 1;
const ROOM: i32 = 4;
const SLEEP: i32 = -3;
const TELEPORT: i32 = -2;

/// The four values in trap.h. Only one with charges is hidden from view
/// and gets a chance to go off.
struct Trap {
    item: ItemId,
    effects: i32,
    kind: i32,
    level: i32,
    charges: i32,
}

impl Trap {
    fn armed(world: &World, item: ItemId) -> Option<Trap> {
        let thing = world.item(item)?;
        let [effects, kind, level, charges] = thing.values;
        (thing.kind.known() == Some(ItemKind::Trap) && charges > 0).then_some(Trap {
            item,
            effects,
            kind,
            level,
            charges,
        })
    }

    /// The roll is for the one who tried to move or take the item. On
    /// success spend one charge, however many are caught or save.
    fn springs(self, stage: &mut (impl Magic + Dying), who: CharacterId) -> bool {
        let Some(quick) = stage.world().abilities_of(who) else {
            return false;
        };
        let level = stage.world().level_of(who);
        let roll = stage.random().number(1, 100);
        let Some(left) = left_after(self.charges, self.level, level, reaction(&quick), roll) else {
            return false;
        };
        let noise = Act::new("You hear a strange noise...", who).hidden();
        stage.act(&noise, To::Room);
        stage.act(&noise, To::Actor);
        let Some(trap) = stage.world_mut().item_mut(self.item) else {
            return true;
        };
        trap.values[3] = left;
        if self.effects & ROOM != 0 {
            // The one who set it off can be the first to die.
            let mut here = People::around(stage, who);
            while let Some(other) = here.next_in_room(stage) {
                self.catches(stage, other);
            }
        } else {
            self.catches(stage, who);
        }
        true
    }

    /// No attacker, no fight or experience. Even sleep and teleport
    /// get the first save against petrification before their own save.
    fn catches(&self, stage: &mut (impl Magic + Dying), who: CharacterId) {
        let Some(points) = fight::from_trap(stage.world(), who, self.kind, self.level) else {
            return;
        };
        let points = if saves(stage, who, Saving::Petrification, 0) {
            points / 2
        } else {
            points
        };
        let with = Means::recorded(self.kind);
        scraps::falls_on(stage, who, with, points);
        let death = stage.world_mut().hurt(who, points.max(0));
        match self.kind {
            TELEPORT => moves::trap_teleports(stage, who),
            SLEEP => sleep(stage, who),
            _ => self.tells(stage, who, with, points > 0),
        }
        inform(stage, who);
        if let Some(death) = death {
            let world = stage.world();
            if world
                .character(who)
                .is_some_and(|one| one.player().is_some())
            {
                let room = world.room_of(who).and_then(|id| world.room(id));
                let place = room.map_or(&b"nowhere"[..], |room| room.name.as_bytes());
                let mut line = fight::name_of(world, who);
                line.extend(b" killed by a trap at ");
                line.extend(place);
                all_gods_read(stage, &line);
            }
            fight::dies(stage, death.unrewarded());
        }
    }

    fn tells(&self, stage: &mut impl Magic, who: CharacterId, with: Means, hurts: bool) {
        let how = match with {
            Means::Strike(Strike::Pierce) => "pierced",
            Means::Strike(Strike::Slash) => "sliced",
            Means::Strike(Strike::Pound) => "pounded",
            Means::Skill(Skill::Fireball) => "seared",
            Means::Breath(Breath::Frost) => "frozen",
            Means::Skill(Skill::AcidBlast) => "corroded",
            Means::Skill(Skill::Electrocute) => "blasted",
            _ => "blown away",
        };
        let almost = if hurts { "" } else { "almost " };
        let message = |start: &'static str| {
            let text = Phrase::from(start).then(almost).then(how).then(" by $p!");
            Act::new(text, who).with(self.item).hidden()
        };
        stage.act(&message("$n is "), To::Room);
        stage.act(&message("You are ").felt(), To::Actor);
    }
}

/// What has to be found when looking around.
pub(crate) fn armed(world: &World, item: ItemId) -> bool {
    Trap::armed(world, item).is_some()
}

/// The eight is north in TrapDir. The six bits follow the directions in order.
fn on_way(effects: i32, direction: Direction) -> bool {
    effects & MOVING != 0 && effects & (8 << direction.number()) != 0
}

/// A rider pays from the mount and it is the mount that comes here.
pub fn across(stage: &mut (impl Magic + Dying), who: CharacterId, direction: Direction) -> bool {
    let world = stage.world();
    let Some(room) = world.room_of(who) else {
        return false;
    };
    let trap = world
        .items_in(Place::Room(room))
        .filter_map(|item| Trap::armed(world, item))
        .find(|trap| on_way(trap.effects, direction));
    trap.is_some_and(|trap| trap.springs(stage, who))
}

/// CheckForAnyTrap asks about the item itself, whatever its effect flags.
pub fn taking(stage: &mut (impl Magic + Dying), who: CharacterId, item: ItemId) -> bool {
    Trap::armed(stage.world(), item).is_some_and(|trap| trap.springs(stage, who))
}

/// None on a miss. Equality is a miss too. Compare in full even for
/// levels at either end of the range of a value in a saved item.
fn left_after(charges: i32, trap: i32, level: u8, quick: i8, roll: i32) -> Option<i32> {
    let faster = i64::from(trap) - i64::from(level) - 5 * i64::from(quick);
    if charges > 0 && i64::from(roll) < 95 + faster {
        Some(charges - 1)
    } else {
        None
    }
}

fn sleep(stage: &mut impl Magic, who: CharacterId) {
    if saves(stage, who, Saving::Spell, 0) {
        return reads(stage, who, "You feel sleepy,but you recover\n\r");
    }
    let change = Change {
        on: 0,
        by: 0,
        flags: AffectFlags::SLEEP.0.cast_signed(),
    };
    begin(
        stage,
        who,
        for_hours(Skill::Sleep, 12, change),
        Some(Joining::default()),
    );
    let sleeping = Coded::from(Position::Sleeping).number();
    let one = stage.world().character(who);
    if one.is_some_and(|one| one.life().position().number() > sleeping) {
        show_actor(stage, "You feel very sleepy ..... zzzzzz", who);
        show(stage, "$n goes to sleep.", who, true);
        stage.world_mut().goes_down(who, Down::Sleeping);
    }
}

fn inform(stage: &mut impl Magic, who: CharacterId) {
    let one = stage.world().character(who);
    let (others, own) = match one.and_then(|one| one.life().position().known()) {
        Some(Position::MortallyWounded) => ("$n is mortally wounded.", "You are mortally wounded."),
        Some(Position::Incapacitated) => ("$n is incapacitated.", "You are incapacitated."),
        Some(Position::Stunned) => ("$n is stunned.", "You're stunned."),
        Some(Position::Dead) => ("$n is dead! R.I.P.", "You are dead!  Sorry..."),
        _ => return,
    };
    show(stage, others, who, true);
    stage.act(&Act::new(own, who).felt(), To::Actor);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// One charge on exactly the successful rolls, including a trap
    /// with a single charge left or with a level beyond any player's.
    #[kani::proof]
    fn one_charge_when_it_springs() {
        let charges: i32 = kani::any();
        let trap: i32 = kani::any();
        let level: u8 = kani::any();
        let quick: i8 = kani::any();
        let roll: i32 = kani::any_where(|roll| (1..=100).contains(roll));
        let needed = i64::from(roll) + i64::from(level) + 5 * i64::from(quick) - 95;
        let left = left_after(charges, trap, level, quick, roll);
        if charges <= 0 || i64::from(trap) <= needed {
            assert!(left.is_none());
        } else {
            assert_eq!(left, Some(charges - 1));
        }
        kani::cover!(
            charges == 1 && left == Some(0) && roll == 100,
            "last charge even at 100"
        );
        kani::cover!(charges > 0 && i64::from(trap) == needed, "the exact miss");
        kani::cover!(charges == 0 && i64::from(trap) > needed, "a spent trap");
    }

    #[kani::proof]
    fn only_a_marked_way() {
        let effects: i32 = kani::any();
        let index: usize = kani::any_where(|i| *i < 6);
        let bit = [8, 16, 32, 64, 128, 256][index];
        let catches = on_way(effects, Direction::ALL[index]);
        assert_eq!(catches, effects & (bit | 1) == (bit | 1));
        kani::cover!(effects == 257 && catches, "down");
        kani::cover!(effects == 510 && !catches, "no movement");
    }
}
