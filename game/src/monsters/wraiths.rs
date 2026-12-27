//! The hunters of the hero ring and the One Ring in spec_mobs.c.

use crate::calendar::Clock;
use crate::fame;
use crate::fight::Blow;
use crate::find::{self, Things, Wanted};
use crate::hero_ring;
use crate::hunt;
use crate::movement::come_into;
use crate::posture::{self, Posture};
use crate::sounds::is_deaf;
use crate::telling::{Act, Other, Stage, Telling, To};
use crate::world::flags::{MonsterFlags, RoomFlags};
use crate::world::live::trail::{Range, Ways};
use crate::world::live::{Asked, CharacterId, Gone, ItemId, Place, RoomId, Search, World};
use crate::world::number::RoomNumber;
use crate::zones::Sweeps;
use rules::position::Position;

use super::Procedure;
use super::abilities::{self, table};
use super::procedures::Compiled;

/// Where it waits while it seeks nothing.
const HOME: RoomNumber = RoomNumber(3214);

const OVERWHELMS: &str = "Something powerful overwhelms you...\n\rYou surrender the $p to $n.";
const SURRENDERS: &str = "$N quickly surrenders the $p to $n.";

/// It has a turn, or a round of its fight. Whoever fights is no more on their feet for C++ than whoever sits:
/// so it fights as a warrior only in the first round, if nobody has struck it yet.
pub(super) fn turn(scene: &mut impl abilities::Scene, who: CharacterId) -> Result<Procedure, Gone> {
    let world = scene.world();
    if !is_on_its_feet(world, who) || world.opponent(who).is_none() {
        return in_peace(scene, who);
    }
    if let Some(warrior) = table::of(Compiled::GenericWarrior) {
        abilities::turn(scene, who, warrior)?;
    }
    Ok(Procedure::GoesOn(scene.world().still_there(who)?))
}

fn is_on_its_feet(world: &World, who: CharacterId) -> bool {
    let is = world.character(who);
    is.is_some_and(|is| is.life().position().number() >= Position::Standing as i8)
}

/// Its turn when it does not fight: it gets up, also if it is stunned, or goes on with its search. From its
/// wounds it does not get up.
pub fn in_peace(
    scene: &mut (impl Stage + Sweeps + Clock),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if !is_on_its_feet(world, who) {
        let is = world.character(who);
        if is.is_some_and(|is| is.life().hit_points() > 0) {
            posture::takes(scene, who, Posture::Wake);
            posture::takes(scene, who, Posture::Stand);
        }
        return Ok(Procedure::Everything(here));
    }
    let does = hunts(scene, who);
    let here = scene.world().still_there(who)?;
    Ok(match does {
        true => Procedure::Everything(here),
        false => Procedure::GoesOn(here),
    })
}

/// It stands there in peace, and goes on with its search. Whether that is all that it does.
fn hunts(scene: &mut (impl Stage + Sweeps + Clock), who: CharacterId) -> bool {
    let world = scene.world();
    if hero_ring::count(world) < 1 {
        scene.world_mut().searches(who, None);
        return goes_home(scene, who);
    }
    let Some(search) = world.search_of(who) else {
        return begins(scene, who);
    };
    let Some(ring) = hero_ring::nth(scene, who, search.nth) else {
        scene.world_mut().searches(who, None);
        return goes_home(scene, who);
    };
    let holder = world.holder(ring);
    if holder.is_some_and(|holder| fame::is_the_first_hero(world, holder, scene.now())) {
        scene.world_mut().searches(who, None);
        return false;
    }
    let is_at = world.room_around(ring);
    if is_at != world.room_of(who) {
        return is_at.is_some_and(|room| goes_to(scene, who, room));
    }
    match holder {
        Some(own) if own == who => {
            destroys(scene, who, ring);
            false
        }
        Some(holder) => {
            asks(scene, who, holder, ring, search);
            true
        }
        None => {
            picks_up(scene, who, ring);
            true
        }
    }
}

/// It chooses the first ring that the hero does not have, and goes there. If that is where it is, it does
/// nothing more yet.
fn begins(scene: &mut (impl Stage + Sweeps + Clock), who: CharacterId) -> bool {
    let (world, now) = (scene.world(), scene.now());
    let is_the_heros = |ring| {
        let holder = world.holder(ring);
        holder.is_some_and(|holder| fame::is_the_first_hero(world, holder, now))
    };
    let chosen = (1..=hero_ring::count(world))
        .map_while(|nth| Some((nth, hero_ring::nth(scene, who, nth)?)))
        .find(|(_, ring)| !is_the_heros(*ring));
    let Some((nth, ring)) = chosen else {
        scene.world_mut().searches(who, None);
        return false;
    };
    let is_at = world.room_around(ring);
    let asked = Asked::Never;
    let world = scene.world_mut();
    world.searches(who, Some(Search { nth, asked }));
    is_at.is_some_and(|room| goes_to(scene, who, room))
}

fn goes_home(scene: &mut (impl Stage + Sweeps), who: CharacterId) -> bool {
    let home = scene.world().find_room_or_void(HOME);
    home.is_some_and(|home| goes_to(scene, who, home))
}

/// Whether it has left. It goes nowhere where gods are among themselves.
fn goes_to(scene: &mut (impl Stage + Sweeps), who: CharacterId, room: RoomId) -> bool {
    let world = scene.world();
    let is_kept = |flags: RoomFlags| {
        let room = world.room(room);
        room.is_none_or(|room| room.flags.has(flags))
    };
    if world.room_of(who) == Some(room)
        || is_kept(RoomFlags::GOD_RM)
        || is_kept(RoomFlags::IMMORT_RM)
    {
        return false;
    }
    scene.act(&Act::new("$n dematerializes.", who), To::Room);
    if come_into(scene, who, room).is_ok() {
        scene.act(&Act::new("$n materializes in the room.", who), To::Room);
    }
    true
}

/// The ring is where it is, and nobody has it.
fn picks_up(scene: &mut impl Stage, who: CharacterId, ring: ItemId) {
    let act = |text| Act::new(text, who).with(ring);
    let from = match scene.world().place(ring) {
        Some(Place::Inside(from)) => Some(from),
        _ => None,
    };
    // In something it is seen there, and on the floor in the hands of the wraith.
    if let Some(from) = from {
        let act = act("$n gets the $p from the $P.").other(Other::Item(from));
        scene.act(&act, To::Room);
    }
    seizes(scene, who, ring);
    if from.is_none() {
        scene.act(&act("$n gets the $p."), To::Room);
    }
}

fn seizes(scene: &mut impl Stage, who: CharacterId, ring: ItemId) {
    let taken = scene.world_mut().put(ring, Place::Carried(who));
    debug_assert!(taken.is_ok(), "both are there, and nobody is in a ring");
}

/// It asks whoever has the ring for it, a player twice, and then takes it.
fn asks(
    scene: &mut impl Stage,
    who: CharacterId,
    holder: CharacterId,
    ring: ItemId,
    search: Search,
) {
    let world = scene.world();
    let Some(is) = world.character(holder) else {
        return;
    };
    let is_monster = is.traits().flags.has(MonsterFlags::ISNPC);
    let is_silent = is_deaf(world, who);
    use To::{Other as Theirs, Room};
    let (reads, asked) = match search.asked {
        Asked::Never => {
            wake_holder(scene, who, holder);
            let ask = "$n says '$N, give me the $p'.";
            let reads = match is_silent {
                false => vec![(Theirs, ask), (Room, ask)],
                true => vec![
                    (Theirs, "$n pokes you in the ribs."),
                    (Room, "$n pokes $N in the ribs."),
                ],
            };
            (reads, Some(Asked::Once))
        }
        Asked::Once if is_monster => (vec![(Room, SURRENDERS)], None),
        Asked::Once => {
            let ask = "$n says '$N, give me the $p *NOW*'.";
            let reads = match is_silent {
                false => vec![(Theirs, ask), (Room, ask)],
                true => vec![
                    (Room, "$n pokes $N in the ribs very painfully."),
                    (Theirs, "$n pokes you in the ribs very painfully."),
                ],
            };
            (reads, Some(Asked::Twice))
        }
        Asked::Twice => (vec![(Theirs, OVERWHELMS), (Room, SURRENDERS)], None),
    };
    for (to, text) in reads {
        // The pokes have a target but no item for watching programs.
        let act = Act::new(text, who).towards(holder);
        let act = if is_silent && asked.is_some() {
            act
        } else {
            act.with(ring)
        };
        scene.act(&act, to);
    }
    match asked {
        Some(asked) => {
            let search = Search { asked, ..search };
            scene.world_mut().searches(who, Some(search));
        }
        None => seizes(scene, who, ring),
    }
}

fn wake_holder(scene: &mut impl Stage, who: CharacterId, holder: CharacterId) {
    if let Some(is) = scene.world().character(holder) {
        let name = is.about().short_description.clone();
        // semguard: -commands-through-interpret -- both wraiths call do_wake directly
        posture::wake(scene, who, name.as_bytes());
    }
}

fn destroys(scene: &mut impl Stage, who: CharacterId, ring: ItemId) {
    let world = scene.world_mut();
    world.remove_item(ring);
    world.searches(who, None);
    scene.act(
        &Act::new("$n grimaces happily.", who).towards(who),
        To::Room,
    );
}

/// Ringwraith, one of the nine. In a fight it is a warrior.
pub(super) fn one_ring(
    scene: &mut (impl abilities::Scene + hunt::Walks),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let world = scene.world();
    let here = world.still_there(who)?;
    if world.opponent(who).is_some()
        && let Some(warrior) = table::of(Compiled::GenericWarrior)
    {
        return abilities::turn(scene, who, warrior);
    }
    if !world.is_awake(who) {
        return Ok(Procedure::GoesOn(here));
    }
    if !world.has_counted_rings() {
        counts(scene, who);
    }
    let parts = scene.parts();
    let Some(search) = parts.world.seeks_one_ring(who, parts.random) else {
        return Ok(Procedure::GoesOn(here));
    };
    let name = format!("{}.one ring.", search.nth);
    let Some(ring) = find::item(scene, who, Wanted::read(name.as_bytes()), Things::World) else {
        counts(scene, who);
        scene.world_mut().searches(who, None);
        return Ok(Procedure::GoesOn(here));
    };
    let world = scene.world();
    let there = world.room_around(ring);
    if there != world.room_of(who) {
        return goes_after(scene, who, there);
    }
    match world.holder(ring) {
        Some(holder) if holder == who => {
            if world.place(ring) != Some(Place::Carried(who)) {
                crate::channels::log::all_gods_read(scene, "this object is not carried by anyone");
            }
            destroys(scene, who, ring);
            Ok(Procedure::GoesOn(here))
        }
        Some(holder) => demands(scene, who, holder, search),
        None => {
            let inside = matches!(world.place(ring), Some(Place::Inside(_)));
            seizes(scene, who, ring);
            let text = if inside {
                "$n gets the One Ring."
            } else {
                "$n gets the Ring."
            };
            scene.act(&Act::new(text, who), To::Room);
            Ok(Procedure::Everything(here))
        }
    }
}

/// More names count here than when actually looking for it. With an
/// extra word it counts, but the dot at the end of the search excludes it.
fn counts(scene: &mut impl Stage, who: CharacterId) {
    let rings = scene
        .world()
        .items()
        .filter(|(id, _)| find::means_item(scene, who, b"one ring", *id));
    let visible = rings.take(999).count();
    scene.world_mut().counts_rings(visible);
}

fn goes_after(
    scene: &mut impl hunt::Walks,
    who: CharacterId,
    there: Option<RoomId>,
) -> Result<Procedure, Gone> {
    let range = Range {
        ways: Ways {
            closed_doors: false,
            other_zones: true,
        },
        rooms: 5000,
    };
    if let Some(here) = hunt::sets_out(scene, who, there, range)? {
        return Ok(Procedure::Everything(here));
    }
    let world = scene.world_mut();
    world.searches(who, None);
    world.still_there(who).map(Procedure::GoesOn)
}

fn demands(
    scene: &mut impl abilities::Scene,
    who: CharacterId,
    holder: CharacterId,
    search: Search,
) -> Result<Procedure, Gone> {
    let here = scene.world().still_there(who)?;
    let silent = is_deaf(scene.world(), who);
    let speak = |scene: &mut _, text: &'static str| {
        let act = Act::new(text, who).towards(holder);
        for to in [To::Other, To::Room] {
            Telling::act(scene, &act, to);
        }
    };
    let asked = match search.asked {
        Asked::Never => {
            wake_holder(scene, who, holder);
            let text = if silent {
                "$n pokes you in the ribs."
            } else {
                "$n says '$N, give me The Ring'."
            };
            speak(scene, text);
            Asked::Once
        }
        Asked::Once => {
            let text = if silent {
                "$n pokes you in the ribs very painfully."
            } else {
                "$n says '$N, give me The Ring *NOW*'."
            };
            speak(scene, text);
            Asked::Twice
        }
        Asked::Twice => {
            if scene.is_peaceful_around(who) {
                scene.tell(who, "Damn, he's in a safe spot.\n\r");
                if !silent {
                    speak(scene, "$n says 'You can't stay here forever, $N'.");
                }
            } else {
                if !silent {
                    speak(scene, "$n says 'I guess I'll just have to get it myself'.");
                }
                // It can take the rest of its turn even after this blow.
                return scene
                    .strikes(who, holder, Blow::Plain)
                    .map(Procedure::GoesOn);
            }
            return Ok(Procedure::GoesOn(here));
        }
    };
    scene
        .world_mut()
        .searches(who, Some(Search { asked, ..search }));
    Ok(Procedure::Everything(here))
}
