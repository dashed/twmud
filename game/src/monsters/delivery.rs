//! The oil beast and the delivery elf of the bakery in Midgaard.
//! Their actual rounds are in delivery_beast and delivery_elf in
//! spec_mobs.c. The older list of commands there is switched off.

use rules::position::Position;

use crate::calendar::Daytime;
use crate::carrying;
use crate::find::{Asked, Wanted};
use crate::giving;
use crate::hunt;
use crate::movement::come_into;
use crate::newcomers::{self, Finish};
use crate::posture::{self, Posture};
use crate::random::Random;
use crate::speech::{self, Speaking};
use crate::spells::working::Magic;
use crate::telling::Stage;
use crate::world::live::{CharacterId, Delivery, Gone, Place};
use crate::world::number::{ItemNumber, RoomNumber};

use super::Procedure;

const HOME: RoomNumber = RoomNumber(1414);
const BAKERY: RoomNumber = RoomNumber(3009);
const DUMP: RoomNumber = RoomNumber(3030);
const GATE: RoomNumber = RoomNumber(1499);

/// The beast works even asleep. In a fight it still tries to sleep.
pub(super) fn beast(
    scene: &mut (impl Daytime + carrying::Scene),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let here = scene.world().still_there(who)?;
    match scene.hour() {
        6 => {
            carrying::drop_items(scene, who, Asked::read(b"all.loaf"));
            scene.world().still_there(who)?;
            carrying::drop_items(scene, who, Asked::read(b"all.biscuit"));
            return scene.world().still_there(who).map(Procedure::Everything);
        }
        0..=1 => {
            let what = if scene.random().number(0, 1) != 0 {
                3012
            } else {
                3013
            };
            let _ = newcomers::item_or_log(
                scene,
                ItemNumber(what),
                Place::Carried(who),
                Finish::Varied,
            );
        }
        _ if scene
            .world()
            .character(who)
            .ok_or(Gone)?
            .life()
            .position()
            .number()
            > Position::Sleeping as i8 =>
        {
            posture::takes(scene, who, Posture::Sleep);
            return scene.world().still_there(who).map(Procedure::Everything);
        }
        _ => {}
    }
    Ok(Procedure::GoesOn(here))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Nothing,
    Return,
    Wake,
    Gather,
    Give,
    Drop,
    Again,
    Sleep,
    Travel(RoomNumber),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Plan {
    next: Delivery,
    work: Work,
    all: bool,
}

/// Setting out leaves the rest of the turn to mobile_activity.
/// So do reaching the tower and turning round for another delivery.
fn plan(job: Delivery, here: RoomNumber, hour: u8) -> Plan {
    use Delivery::*;
    let (next, work, all) = match job {
        New if here == RoomNumber::VOID => (New, Work::Nothing, true),
        New if here == HOME => (Resting, Work::Nothing, true),
        New => (Resting, Work::Return, true),
        Resting if hour == 7 || hour == 8 => (Gathering, Work::Wake, true),
        Resting => (Resting, Work::Nothing, false),
        Gathering => (ToBaker, Work::Gather, true),
        ToBaker if here == BAKERY => (ToDump, Work::Give, true),
        ToDump if here == DUMP => (ToGate, Work::Drop, true),
        ToGate if here == GATE => (ToHome, Work::Nothing, false),
        ToHome if here == HOME && hour > 21 => (Resting, Work::Sleep, true),
        ToHome if here == HOME => (Gathering, Work::Again, false),
        ToBaker => (job, Work::Travel(BAKERY), false),
        ToDump => (job, Work::Travel(DUMP), false),
        ToGate => (job, Work::Travel(GATE), false),
        ToHome => (job, Work::Travel(HOME), false),
    };
    Plan { next, work, all }
}

fn up(scene: &mut impl Stage, who: CharacterId) {
    posture::takes(scene, who, Posture::Wake);
    posture::takes(scene, who, Posture::Stand);
}

pub(super) fn elf(
    scene: &mut (impl Daytime + Magic + Speaking + carrying::Scene + giving::Scene),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    if world.opponent(who).is_some() || world.hunt_of(who).is_some() {
        return world.still_there(who).map(Procedure::GoesOn);
    }
    let job = world.delivery_of(who).ok_or(Gone)?;
    let room = world
        .room_of(who)
        .and_then(|id| world.room(id))
        .ok_or(Gone)?;
    let Plan { next, work, all } = plan(job, room.number(), scene.hour());
    match work {
        Work::Nothing => {}
        Work::Return => {
            if world.character(who).ok_or(Gone)?.life().position().known()
                == Some(Position::Sleeping)
            {
                up(scene, who);
            }
            scene.says(who, "Woah! How did i get here!");
            scene.world().still_there(who)?;
            speech::emote(scene, who, b"waves his arm, and vanishes!");
            if let Some(home) = scene.world().find_room_or_void(HOME) {
                let _ = come_into(scene, who, home);
            }
            scene.world().still_there(who)?;
            speech::emote(scene, who, b"arrives with a Bamf!");
            speech::emote(scene, who, b"yawns");
            posture::takes(scene, who, Posture::Sleep);
        }
        Work::Wake => up(scene, who),
        Work::Gather => {
            carrying::get_from_the_floor(scene, who, Asked::read(b"all.loaf"));
            scene.world().still_there(who)?;
            carrying::get_from_the_floor(scene, who, Asked::read(b"all.biscuit"));
        }
        Work::Give => {
            let baker = Wanted::read(b"baker");
            giving::give_things(scene, who, Asked::of_a_name(b"6*biscuit"), baker);
            scene.world().still_there(who)?;
            giving::give_things(scene, who, Asked::of_a_name(b"6*loaf"), baker);
            scene.world().still_there(who)?;
            scene.says(who, "That'll be 33 coins, please.");
        }
        Work::Drop => {
            // As for a player, the ordinary command caps 10* at nine.
            carrying::drop_items(scene, who, Asked::read(b"10*biscuit"));
            scene.world().still_there(who)?;
            carrying::drop_items(scene, who, Asked::read(b"10*loaf"));
        }
        Work::Again => scene.says(who, "An elf's work is never done."),
        Work::Sleep => {
            scene.says(who, "Done at last!");
            scene.world().still_there(who)?;
            posture::takes(scene, who, Posture::Sleep);
        }
        Work::Travel(to) => hunt::track_to_room(scene.world_mut(), who, to, 100),
    }
    let here = scene.world().still_there(who)?;
    if next != job {
        scene.world_mut().next_delivery(who, next);
    }
    Ok(if all {
        Procedure::Everything(here)
    } else {
        Procedure::GoesOn(here)
    })
}

#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(9)]
    fn deliveries_are_in_order() {
        use Delivery::*;
        let room = RoomNumber(kani::any());
        let hour: u8 = kani::any();
        kani::assume(hour < 24);
        for job in [New, Resting, Gathering, ToBaker, ToDump, ToGate, ToHome] {
            let Plan { next, work, all } = plan(job, room, hour);
            match work {
                Work::Travel(to) => {
                    assert!(!all && room != to && job == next);
                    match job {
                        ToBaker => assert!(to == BAKERY),
                        ToDump => assert!(to == DUMP),
                        ToGate => assert!(to == GATE),
                        ToHome => assert!(to == HOME),
                        _ => unreachable!(),
                    }
                }
                Work::Give => assert!(all && job == ToBaker && room == BAKERY && next == ToDump),
                Work::Drop => assert!(all && job == ToDump && room == DUMP && next == ToGate),
                Work::Wake => {
                    assert!(all && job == Resting && hour > 6 && hour < 9 && next == Gathering)
                }
                Work::Gather => assert!(all && job == Gathering && next == ToBaker),
                Work::Again => assert!(
                    !all && job == ToHome && room == HOME && hour <= 21 && next == Gathering
                ),
                Work::Sleep => {
                    assert!(all && job == ToHome && room == HOME && hour >= 22 && next == Resting)
                }
                Work::Return => assert!(
                    all && job == New
                        && room != HOME
                        && room != RoomNumber::VOID
                        && next == Resting
                ),
                Work::Nothing => match job {
                    New => assert!(
                        all && ((room == HOME && next == Resting)
                            || (room == RoomNumber::VOID && next == New))
                    ),
                    Resting => assert!(!all && next == Resting && (hour <= 6 || hour >= 9)),
                    ToGate => assert!(!all && next == ToHome && room == GATE),
                    _ => unreachable!(),
                },
            }
            kani::cover!(work == Work::Give, "unload at the bakery");
            kani::cover!(work == Work::Drop, "the rest goes to the dump");
            kani::cover!(work == Work::Again && hour == 21, "a second round");
            kani::cover!(work == Work::Sleep && hour == 22, "done for the night");
            kani::cover!(work == Work::Wake && hour == 8, "last hour to wake");
            kani::cover!(next == New, "banished");
        }
    }
}
