//! Guards at guilds and gates, blocker in block.c. A command asks about the post in this room.
//! Each monster has its own procedure when fighting, wherever it is.

use super::procedures::Compiled;
use crate::channels::log::all_gods_read;
use crate::class::{Class, ClassSet};
use crate::commands::CommandNumber;
use crate::sight::can_see;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, Kind};
use crate::world::number::{Direction, MonsterNumber, RoomNumber};

#[cfg(kani)]
mod proofs;

#[derive(Clone, Copy, Debug)]
enum Guards {
    Guild(Class),
    Tower,
    Alkian,
    Abyss,
    Hades,
}

/// A room, the direction that a monster bars there, and whom it lets past.
#[derive(Clone, Copy, Debug)]
pub struct Post {
    pub room: RoomNumber,
    pub way: Direction,
    pub monster: MonsterNumber,
    guards: Guards,
}

const fn post(kind: i32, room: i64, way: Direction, guards: Guards) -> Post {
    Post {
        monster: MonsterNumber(kind),
        room: RoomNumber(room),
        way,
        guards,
    }
}

/// A post has an effect only when somebody there has the procedure. Sisyphus has a post but
/// the procedure of a warrior. A githezai guard has the procedure but no post.
pub const POSTS: &[Post] = {
    use Class::*;
    use Direction::*;
    use Guards::*;
    &[
        post(1499, 1499, West, Tower),
        post(3024, 3017, North, Guild(Mage)),
        post(3025, 3004, North, Guild(Cleric)),
        post(3026, 3027, East, Guild(Thief)),
        post(3027, 3021, North, Guild(Warrior)),
        post(3028, 2617, Up, Guild(Paladin)),
        post(3029, 2619, North, Guild(Ranger)),
        post(3030, 2621, Up, Guild(Druid)),
        post(3031, 2623, Up, Guild(Psionicist)),
        post(3032, 2650, East, Guild(Bard)),
        post(13757, 13758, East, Hades),
        post(18206, 18189, Up, Guild(Paladin)),
        post(18207, 18191, South, Guild(Ranger)),
        post(18208, 18193, South, Guild(Druid)),
        post(18209, 18195, Down, Guild(Psionicist)),
        post(18210, 18266, West, Guild(Mage)),
        post(18211, 18276, East, Guild(Cleric)),
        post(18212, 18272, North, Guild(Thief)),
        post(18213, 18256, South, Guild(Warrior)),
        post(25017, 25003, Down, Abyss),
        post(25139, 1686, Down, Guild(Mage)),
        post(25140, 5254, South, Guild(Warrior)),
        post(25141, 5073, Down, Guild(Thief)),
        post(25142, 7921, Up, Guild(Cleric)),
        post(25143, 25124, Down, Guild(Paladin)),
        post(25144, 6158, Down, Guild(Ranger)),
        post(25145, 16768, Down, Guild(Druid)),
        post(25146, 29651, Down, Guild(Psionicist)),
        post(32200, 1011, Up, Alkian),
    ]
};

/// The bard's guard fights as a warrior. The hound at the entrance to Hades has no special turn.
pub(super) fn fights_as(kind: MonsterNumber) -> Compiled {
    use Class::*;
    use Compiled::*;
    match POSTS.iter().find(|p| p.monster == kind).map(|p| p.guards) {
        Some(Guards::Guild(Mage)) => GenericMage,
        Some(Guards::Guild(Cleric)) => GenericCleric,
        Some(Guards::Guild(Class::Thief)) => GenericThief,
        Some(Guards::Guild(Paladin)) => GenericPaladin,
        Some(Guards::Guild(Ranger)) => GenericRanger,
        Some(Guards::Guild(Druid)) => GenericDruid,
        Some(Guards::Guild(Psionicist)) => GenericPsi,
        Some(Guards::Hades) | None => Blocker,
        Some(_) => GenericWarrior,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    StepsForward,
    ByTheArm,
    InTheWay,
    ThrownOut,
    Snarls,
}

impl Guards {
    fn refuses(self, classes: ClassSet, level: u8) -> Option<Refusal> {
        use Class::*;
        use Refusal::*;
        match self {
            Guards::Guild(class) if classes.has(class) => None,
            Guards::Guild(Warrior | Ranger) => Some(ByTheArm),
            Guards::Guild(Thief | Bard | Psionicist) => Some(InTheWay),
            Guards::Guild(_) => Some(StepsForward),
            Guards::Tower => (level > 9).then_some(ThrownOut),
            Guards::Alkian => (level < 75).then_some(ThrownOut),
            Guards::Abyss | Guards::Hades => Some(Snarls),
        }
    }
}

impl Refusal {
    fn words(self) -> [&'static str; 3] {
        let bar = "You step forward and bar $N's passage.";
        match self {
            Refusal::StepsForward => [
                "$n steps forward and refuses to let you pass.",
                "$n steps forward and refuses to let $N pass.",
                bar,
            ],
            Refusal::ByTheArm => [
                "$n grabs you by the arm and refuses to let you pass.",
                "$n grabs $N by the arm and refuses to let $M pass.",
                bar,
            ],
            Refusal::InTheWay => [
                "$n steps forward and blocks your way.",
                "$n steps forward and blocks $N's way.",
                bar,
            ],
            Refusal::ThrownOut => [
                "$n grabs you and easily tosses you onto the street.",
                "$n grabs $N roughly and throws $M onto the street.",
                "You grab $N and throw him onto the street.",
            ],
            Refusal::Snarls => [
                "$n snarls angrily and bars your passage.",
                "$n snarls angrily and bars $N's passage.",
                "You snarl angrily and bar $N's passage.",
            ],
        }
    }
}

/// Whichever guard hears the command, it is the first of the right kind in the room that may bar the way.
pub fn command(scene: &mut impl Stage, who: CharacterId, number: CommandNumber) -> bool {
    let world = scene.world();
    let Some(is) = world.character(who).filter(|is| is.is_player()) else {
        return false;
    };
    let Some(room) = world.room_of(who) else {
        return false;
    };
    let here = world.room(room).map(|room| room.number());
    let Some(post) = POSTS.iter().find(|post| Some(post.room) == here) else {
        return false;
    };
    if number != CommandNumber::from(post.way) {
        return false;
    }
    let right = |guard: &CharacterId| {
        world
            .character(*guard)
            .is_some_and(|is| is.kind() == Kind::Monster(post.monster))
    };
    let present = world.people(room).find(right);
    let Some(guard) = present else {
        all_gods_read(scene, "blocker called in wrong room\n\r");
        return false;
    };
    if !world.is_awake(guard)
        || world.opponent(guard).is_some()
        || !can_see(scene, guard, who)
        || is.is_immortal()
        || guard == who
    {
        return false;
    }
    let classes = world
        .classes_of(who)
        .map(|classes| classes.set)
        .unwrap_or_default();
    let Some(how) = post.guards.refuses(classes, is.life().level()) else {
        return false;
    };
    for (text, to) in how
        .words()
        .into_iter()
        .zip([To::Other, To::Room, To::Actor])
    {
        scene.act(&Act::new(text, guard).towards(who).hidden(), to);
    }
    if how == Refusal::ThrownOut {
        crate::riding::knocked_down(scene.world_mut(), who);
    }
    true
}
