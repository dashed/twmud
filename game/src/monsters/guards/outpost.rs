//! The guard of the outpost in spec_mobs.c.
use crate::calendar::Daytime;
use crate::fight::{self, Blow};
use crate::find::{People, Wanted, person};
use crate::leaving::{self, Leaver};
use crate::movement::come_into;
use crate::newcomers;
use crate::random::Random;
use crate::sight::can_see;
use crate::skills::Played;
use crate::sounds::is_deaf;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Gone};
use crate::world::number::{MonsterNumber, RoomNumber};

use super::{Procedure, Scene, Watch};

const SOLDIER: MonsterNumber = MonsterNumber(21138);
const LIEUTENANT: MonsterNumber = MonsterNumber(21139);

/// Both kinds of soldier disappear by day, even in a fight. By
/// night they attack the best of the visitors, even in their sleep.
pub(in super::super) fn soldier(
    scene: &mut (impl Scene + Played + Daytime),
) -> Result<Procedure, Gone> {
    let who = scene.player();
    if (5..22).contains(&scene.hour()) {
        scene.act(
            &Act::new("$n slowly fades out of existence.", who),
            To::Room,
        );
        if leaving::leaves(scene, Leaver::Monster(who)).is_err() {
            // A body that cannot leave still has the rest of its turn.
            return scene.world().still_there(who).map(Procedure::GoesOn);
        }
        return scene.world().still_there(who).map(Procedure::Everything);
    }
    let enemy = super::intruder(scene, who, Watch::Outpost);
    if scene.is_peaceful_around(who) {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    }
    if let Some(whom) = enemy {
        if !is_deaf(scene.world(), who) {
            let cry = Act::new("$N attacks you with an unholy scream!", whom).towards(who);
            scene.act(&cry, To::Actor);
        }
        return scene
            .strikes(who, whom, Blow::Plain)
            .map(Procedure::Everything);
    }
    fights(scene, who)
}

/// At the twenty-second hour only a soldier the captain can see
/// anywhere in the world stands in the way of the call.
pub(in super::super) fn captain(
    scene: &mut (impl Scene + Played + Daytime),
) -> Result<Procedure, Gone> {
    let who = scene.player();
    if !scene.world().is_awake(who) {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    }
    if scene.hour() == 22 && person(scene, who, Wanted::read(b"gds"), People::World).is_none() {
        calls(scene, who);
        return scene.world().still_there(who).map(Procedure::Everything);
    }
    fights(scene, who)
}

/// The second roll is made only where no soldier came.
fn answers(random: &mut impl Random) -> Option<MonsterNumber> {
    if random.number(0, 2) == 0 {
        Some(SOLDIER)
    } else if random.number(0, 7) == 0 {
        Some(LIEUTENANT)
    } else {
        None
    }
}

fn calls(scene: &mut impl Scene, who: CharacterId) {
    for words in [
        "$n cries 'Awaken my soldiers! Our time is nigh!'",
        "You suddenly feel very, very afraid.",
    ] {
        scene.act(&Act::new(words, who), To::Room);
    }
    // START_ROOM through the room before END_ROOM. Making each
    // ghost takes its own draws before the next room has its chance.
    for number in 21276..21333 {
        let Some(kind) = answers(scene.random()) else {
            continue;
        };
        let Some(room) = scene.world().find_room_or_void(RoomNumber(number)) else {
            continue;
        };
        if let Some(ghost) = newcomers::monster_or_log(scene, kind)
            && come_into(scene, ghost, room).is_err()
        {
            let removed = leaving::leaves(scene, Leaver::Monster(ghost));
            debug_assert!(removed.is_ok(), "a new ghost may leave");
        }
    }
    let Some(zone) = scene.world().zone_of(who) else {
        return;
    };
    let mut next = scene.world().characters().next().map(|(who, _)| who);
    while let Some(other) = next {
        next = scene.world().character_before(other);
        if scene.world().zone_of(other) == Some(zone) {
            let words = "You hear a strange cry that fills your soul with fear!";
            scene.act(&Act::new(words, other), To::Actor);
        }
    }
}

/// The soldiers and the captain go for the master of a monster
/// if they can see them. They call the guard even in silence.
fn fights(scene: &mut (impl Scene + Played), who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    let Some(foe) = world.opponent(who) else {
        return world.still_there(who).map(Procedure::GoesOn);
    };
    let Some(enemy) = world.character(foe) else {
        return world.still_there(who).map(Procedure::GoesOn);
    };
    if !enemy.is_player()
        && let Some(master) = world.leader(foe)
        && can_see(scene, who, master)
    {
        fight::stop(scene, who);
        scene.strikes(who, master, Blow::Plain)?;
    }
    super::fights_or_rises(scene, who)?;
    if let Some(enemy) = scene.world().opponent(who) {
        super::come(scene, who, enemy, [SOLDIER, LIEUTENANT]);
    }
    scene.world().still_there(who).map(Procedure::Everything)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    struct Rolls {
        first: i32,
        next: i32,
        taken: u8,
    }
    impl Random for Rolls {
        fn number(&mut self, from: i32, to: i32) -> i32 {
            self.taken += 1;
            assert!(from == 0);
            match self.taken {
                1 => {
                    assert!(to == 2);
                    self.first
                }
                2 => {
                    assert!(to == 7);
                    self.next
                }
                _ => panic!("only two chances"),
            }
        }
        fn number_range(&mut self, _: i32, _: i32) -> i32 {
            panic!("the wrong generator")
        }
    }

    /// Of the 24 possible pairs of draws, eight would give a
    /// soldier, two a lieutenant and fourteen neither.
    #[kani::proof]
    fn one_ghost_at_most_per_room() {
        let first: i32 = kani::any();
        let next: i32 = kani::any();
        kani::assume((0..=2).contains(&first) && (0..=7).contains(&next));
        let mut rolls = Rolls {
            first,
            next,
            taken: 0,
        };
        let answer = answers(&mut rolls);
        assert!(rolls.taken == if first == 0 { 1 } else { 2 });
        let expected = match (first, next) {
            (0, _) => Some(MonsterNumber(21138)),
            (_, 0) => Some(MonsterNumber(21139)),
            _ => None,
        };
        assert!(answer == expected);
        kani::cover!(
            answer == Some(SOLDIER) && next == 0,
            "a soldier needs no second roll"
        );
        kani::cover!(answer == Some(LIEUTENANT) && first == 2, "a lieutenant");
        kani::cover!(answer.is_none() && next == 7, "the room stays empty");
    }
}
