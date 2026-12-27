//! Lattimore in the outpost. He recognises gifts even while
//! asleep. The turn and the gift share one memory per orc.

use crate::calendar::Daytime;
use crate::commands::{self, CommandNumber, GIVE};
use crate::effects::change::Flags;
use crate::find::{self, People, Things, Wanted};
use crate::hunt;
use crate::movement::come_into;
use crate::newcomers::{self, Finish};
use crate::player::saving::{self, Saving};
use crate::random::Random;
use crate::sight::can_see;
use crate::spells::working::Magic;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::AffectFlags;
use crate::world::live::lattimore::Mode;
use crate::world::live::{CharacterId, Gone, Kind, Place, RoomId, Unbound, World};
use crate::world::number::{Direction, ItemNumber, RoomNumber};
use crate::world::text::Text;

use super::Procedure;
use Mode::*;

const BARRACKS: RoomNumber = RoomNumber(21277);
const KITCHEN: RoomNumber = RoomNumber(21310);
const STOREROOM: RoomNumber = RoomNumber(21319);
const TABLE: RoomNumber = RoomNumber(21322);
const EARTHQUAKE: RoomNumber = RoomNumber(21334);
const TRAP: RoomNumber = RoomNumber(21335);
const ROD: ItemNumber = ItemNumber(21114);
const KEY: ItemNumber = ItemNumber(21150);

const WALKING: &str = "A small orc is walking purposefully down the hall.\n\r";
const RUNNING: &str = "An orc is traveling down the corridor at high speed.\n\r";
const BREAKING: &str = "A small orc is trying to break into a locker.\n\r";
const ASLEEP: &str = "An orc sleeps restlessly on a bunk.\n\r";
const COWERING: &str = "A small orc is cowering underneath a bunk\n\r";

fn say(scene: &mut impl Stage, who: CharacterId, line: &'static str) {
    scene.act(&Act::new(line, who), To::Room);
}

fn appears(world: &mut World, who: CharacterId, text: &str) {
    if let Some(body) = world.about_mut(who) {
        body.long_description = Some(Text::from(text));
    }
}

fn becomes(world: &mut World, who: CharacterId, mode: Mode, text: &str) {
    if let Some(memory) = world.orc_memory(who) {
        memory.mode = mode;
        appears(world, who, text);
    }
}

fn response(score: Option<i32>, gift: bool) -> Option<(Mode, bool)> {
    match score {
        Some(..=-1) => Some((Run, true)),
        Some(20..) => Some((Reward, gift)),
        _ => None,
    }
}

/// A key other than the rod changes no score but still makes
/// Lattimore think again of the last visitor.
fn reacts(
    scene: &mut impl Stage,
    orc: CharacterId,
    from: CharacterId,
    change: Option<i32>,
    gift: bool,
) {
    let name = scene
        .world()
        .character(from)
        .filter(|person| matches!(person.kind(), Kind::Player) && can_see(scene, orc, from))
        .map(|person| person.about().short_description.clone());
    let world = scene.world_mut();
    let Some(memory) = world.orc_memory(orc) else {
        return;
    };
    match (change, name) {
        (Some(amount), Some(name)) => memory.remembers(name, amount, gift),
        (Some(_), None) if gift => return,
        _ => {}
    }
    if let Some((mode, runs)) = response(memory.selected().map(|(_, score)| *score), gift) {
        memory.mode = mode;
        if runs {
            appears(world, orc, RUNNING);
        }
    }
}

/// SPEC_CMD. Only a visible item in the pack and the orc himself
/// as the whole remaining argument let the procedure take a gift.
pub fn command(
    scene: &mut impl Saving,
    orc: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if command != GIVE {
        return false;
    }
    let (what, to) = commands::first_that_counts(argument);
    let to = commands::whole(to);
    if what.is_empty() || to.is_empty() {
        return false;
    }
    let Some(item) = find::item(scene, who, Wanted::read(&what), Things::Carried) else {
        return false;
    };
    if find::person(scene, who, Wanted::read(to), People::Here) != Some(orc)
        || scene.world_mut().orc_memory(orc).is_none()
    {
        return false;
    }
    let gives = |line| Act::new(line, who).with(item).towards(orc).hidden();
    scene.act(&gives("You give $p to $N."), To::Actor);
    scene.act(&gives("$n gives $p to $N."), To::Room);
    let takes = |line| Act::new(line, orc).with(item).hidden();
    let Some(thing) = scene.world().item(item) else {
        return true;
    };
    let change = match thing.kind.known() {
        Some(ItemKind::Food) if thing.values[3] != 0 => {
            scene.act(
                &takes("$n sniffs $p, then discards it with disgust."),
                To::Room,
            );
            if let Some(here) = scene.world().room_of(who) {
                let _ = scene.world_mut().put(item, Place::Room(here));
                saving::save(scene, who, false);
            }
            Some(-5)
        }
        Some(ItemKind::Food) => {
            scene.act(&takes("$n takes $p and hungrily wolfs it down."), To::Room);
            scene.world_mut().remove_item(item);
            Some(4)
        }
        Some(ItemKind::Key) if thing.number() == ROD => {
            scene.act(
                &takes("$n takes $p and jumps up and down in joy."),
                To::Room,
            );
            if !crate::wearing::puts_in_hand(scene, who, item) {
                scene.world_mut().leaves_the_rod_unclaimed(who, item);
            }
            Some(20)
        }
        Some(ItemKind::Key) => None,
        _ => {
            scene.act(&takes("$n looks at $p curiously."), To::Room);
            Some(1)
        }
    };
    reacts(scene, orc, who, change, true);
    true
}

fn home(scene: &mut impl Magic, who: CharacterId) {
    if let Some(to) = scene.world().find_room_or_void(BARRACKS) {
        let _ = come_into(scene, who, to);
    }
}

fn seeks(scene: &mut impl Magic, who: CharacterId, goal: RoomNumber, other: Option<RoomNumber>) {
    hunt::track_to_room(scene.world_mut(), who, goal, 100);
    if scene.world().hunt_of(who).is_none() {
        say(scene, who, "$n says 'Man, am I lost!'");
        if let Some(fallback) = other {
            hunt::track_to_room(scene.world_mut(), who, fallback, 100);
        }
        if scene.world().hunt_of(who).is_none() {
            home(scene, who);
        }
    }
}

/// He checks how many things a visitor can carry, leaving an
/// extra place. He never weighs the key.
fn carries(count: usize, limit: usize) -> bool {
    count < limit.saturating_sub(1)
}

fn rewarded(scene: &mut impl Magic, who: CharacterId, room: RoomId) -> Result<bool, Gone> {
    let Some((name, _)) = scene
        .world_mut()
        .orc_memory(who)
        .ok_or(Gone)?
        .selected()
        .cloned()
    else {
        return Ok(false);
    };
    let people: Vec<_> = scene.world().people(room).collect();
    for to in people {
        if !scene.world().character(to).is_some_and(|is| {
            matches!(is.kind(), Kind::Player) && is.about().short_description == name
        }) || !can_see(scene, who, to)
        {
            continue;
        }
        say(scene, who, "$n crawls under the large table.");
        let world = scene.world();
        let gives = world
            .most_things(to)
            .is_some_and(|limit| carries(world.carried_count(to), limit));
        let place = if gives {
            Place::Carried(to)
        } else {
            Place::Room(room)
        };
        let Ok(key) = newcomers::item_or_log(scene, KEY, place, Finish::Varied) else {
            return Ok(false);
        };
        let line = if gives {
            scene.act(
                &Act::new("$N emerges with $p, and gives it to you.", to)
                    .towards(who)
                    .with(key),
                To::Actor,
            );
            "$n emerges with $p, and gives it to $N."
        } else {
            "$n emerges with $p, and drops it for $N."
        };
        scene.act(&Act::new(line, who).towards(to).with(key), To::Room);
    }
    scene.world_mut().orc_memory(who).ok_or(Gone)?.discharged();
    Ok(true)
}

fn barrel(scene: &mut impl hunt::Walks, who: CharacterId) -> Result<(), Gone> {
    let flying = Flags::affected(AffectFlags::FLYING);
    let already_up = scene
        .world()
        .flags_of(who)
        .ok_or(Gone)?
        .affected
        .has(AffectFlags::FLYING);
    if !already_up {
        say(
            scene,
            who,
            "$n grins evilly, and quickly stands on a barrel.",
        );
        scene
            .world_mut()
            .effects_mut(who)
            .ok_or(Gone)?
            .set(Unbound::split(flying).0);
        appears(
            scene.world_mut(),
            who,
            "There is an orc stading on a barrel here.\n\r",
        );
    }
    if scene
        .world_mut()
        .orc_memory(who)
        .ok_or(Gone)?
        .on_barrel(already_up)
    {
        hunt::go(scene, who, Direction::East)?;
        scene
            .world_mut()
            .effects_mut(who)
            .ok_or(Gone)?
            .clear(flying);
        becomes(scene.world_mut(), who, GoHome, WALKING);
    }
    Ok(())
}

fn starts(hour: u8) -> (Mode, &'static str) {
    match hour {
        5..=10 => (Sleeping, ASLEEP),
        11..=15 | 18..=21 => (Lockers, BREAKING),
        16..=17 => (FoodRun, WALKING),
        _ => (Hiding, COWERING),
    }
}

pub(super) fn turn(
    scene: &mut (impl Magic + Daytime + hunt::Walks),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if world.hunt_of(who).is_some() {
        return Ok(Procedure::GoesOn(here));
    }
    let follows = world.leader(who).is_some();
    let memory = scene.world_mut().orc_memory(who).ok_or(Gone)?;
    if follows {
        memory.mode = Initial;
        return Ok(Procedure::GoesOn(here));
    }
    let mode = memory.mode;
    if !scene.world().is_awake(who) {
        return Ok(Procedure::GoesOn(here));
    }
    if let Some(enemy) = scene.world().opponent(who) {
        reacts(scene, who, enemy, Some(-5), false);
        return Ok(Procedure::GoesOn(here));
    }
    let hour = scene.hour();
    let id = scene.world().room_of(who).ok_or(Gone)?;
    let room = scene.world().room(id).ok_or(Gone)?.number();
    let all = match mode {
        Initial => {
            let (next, description) = starts(hour);
            becomes(scene.world_mut(), who, next, description);
            if next != FoodRun && room != BARRACKS {
                home(scene, who);
            }
            false
        }
        Lockers if hour == 17 => {
            becomes(scene.world_mut(), who, FoodRun, WALKING);
            false
        }
        Lockers if hour > 21 => {
            say(scene, who, "$n cocks his head, as if listening.");
            say(
                scene,
                who,
                "$n looks frightened, and dives under the nearest bunk.",
            );
            becomes(scene.world_mut(), who, Hiding, COWERING);
            true
        }
        Lockers => false,
        Hiding => {
            if (6..22).contains(&hour) {
                becomes(scene.world_mut(), who, Sleeping, ASLEEP);
            }
            false
        }
        Sleeping | GoHome
            if (mode == Sleeping && hour > 11) || (mode == GoHome && room == BARRACKS) =>
        {
            if mode == Sleeping {
                say(scene, who, "$n awakens, rises and stretches with a yawn.");
            }
            say(
                scene,
                who,
                "$n pulls out a crowbar and tries to open another locker.",
            );
            becomes(scene.world_mut(), who, Lockers, BREAKING);
            true
        }
        Sleeping => true,
        GoHome => {
            seeks(scene, who, BARRACKS, None);
            true
        }
        FoodRun => {
            if room == KITCHEN {
                say(
                    scene,
                    who,
                    "$n gets utensils off the counter, and ladels himself some stew.",
                );
                becomes(
                    scene.world_mut(),
                    who,
                    Eating,
                    "An orc is feeding it's face with rat stew.\n\r",
                );
            } else {
                seeks(scene, who, KITCHEN, Some(BARRACKS));
            }
            true
        }
        Eating => {
            if hour > 18 {
                say(scene, who, "$n rubs his stomach and smiles happily.");
                becomes(scene.world_mut(), who, GoHome, WALKING);
            } else if scene.random().number(0, 2) == 0 {
                say(
                    scene,
                    who,
                    "$n gets some bread from the oven to go with his stew.",
                );
                say(scene, who, "$n dips the bread in the stew and eats it.");
            }
            true
        }
        Run if room == EARTHQUAKE => false,
        Run => {
            match room {
                TRAP => barrel(scene, who)?,
                STOREROOM => {}
                _ => seeks(scene, who, STOREROOM, Some(KITCHEN)),
            }
            true
        }
        Reward if room == TABLE => rewarded(scene, who, id)?,
        Reward => {
            seeks(scene, who, TABLE, Some(BARRACKS));
            true
        }
    };
    let here = scene.world().still_there(who)?;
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
    fn his_day_and_his_visitors() {
        let hour: u8 = kani::any();
        kani::assume(hour < 24);
        let mode = starts(hour).0;
        assert!((mode == Hiding) == (hour < 5 || hour > 21));
        assert!((mode == Sleeping) == (hour >= 5 && hour < 11));
        assert!((mode == Lockers) == ((hour >= 11 && hour < 16) || (hour > 17 && hour < 22)));
        assert!((mode == FoodRun) == (hour == 16 || hour == 17));

        let gift: bool = kani::any();
        let score: i32 = kani::any();
        assert!(response(None, gift).is_none());
        let next = response(Some(score), gift);
        if score < 0 {
            assert!(next == Some((Run, true)));
        } else if score > 19 {
            assert!(next == Some((Reward, gift)));
        } else {
            assert!(next.is_none());
        }

        let carried: usize = kani::any();
        let limit: usize = kani::any();
        let in_hand = carries(carried, limit);
        assert!(in_hand == (carried as u128 + 1 < limit as u128));
        kani::cover!(hour == 5 && score == 0, "time for sleep");
        kani::cover!(hour == 18 && score == 19, "back at the lockers");
        kani::cover!(hour == 16 && score == -1, "runs from a visitor");
        kani::cover!(
            gift && score == 20 && carried == 4 && limit == 5 && !in_hand,
            "key left on the floor"
        );
        kani::cover!(!gift && score == 20 && in_hand, "a promise while fighting");
    }
}
