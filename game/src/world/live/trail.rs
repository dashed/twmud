//! The way from a room to somebody or somewhere: track.c.
//!
//! [`Trail::find`] looks at the rooms around in the order in which one gets there, and
//! [`Trail::next`] says where to go from one of the rooms on the way.

use std::collections::BTreeSet;

use super::super::flags::{DoorFlags, MonsterFlags, RoomFlags};
use super::super::number::Direction;
use super::super::template::Room;
use super::{CharacterId, RoomId, World};

/// Which ways count: `HUNT_THRU_DOORS` and `HUNT_GLOBAL`. None leads into a room that kills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ways {
    /// All but those that are locked.
    pub closed_doors: bool,
    pub other_zones: bool,
}

/// How far to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub ways: Ways,
    /// After so many rooms no more are looked at, but for those next to them.
    pub rooms: i32,
}

/// What is at the end of a trail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quarry {
    /// They may move, and then the trail changes.
    Somebody(CharacterId),
    Room(RoomId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Step {
    at: RoomId,
    go: Direction,
}

/// Where a trail leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub quarry: Quarry,
    /// Where it led when it was found: `dest`. Somebody who moves may be somewhere else since. It stays
    /// so when the trail is made again, so nobody looks for whoever goes back there: see
    /// compat/README.md.
    pub end: RoomId,
}

impl Goal {
    /// Whether whoever is in this room is there.
    pub fn is_in(&self, world: &World, room: RoomId) -> bool {
        match self.quarry {
            Quarry::Somebody(who) => world.room_of(who) == Some(room),
            Quarry::Room(_) => self.end == room,
        }
    }
}

/// The way from where somebody looked for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trail {
    goal: Goal,
    range: Range,
    /// From the last to the first. The last is the end itself, and says how one got there.
    steps: Vec<Step>,
}

impl Trail {
    /// Nothing if they are here already, or if no way leads there.
    pub fn find(mut world: &World, from: RoomId, quarry: Quarry, range: Range) -> Option<Trail> {
        search(
            &mut world,
            |w| *w,
            from,
            range,
            |w, room| is_in(w, quarry, room).then_some(quarry),
        )
    }

    pub fn goal(&self) -> Goal {
        self.goal
    }

    /// Every room on it with the way to the next, from the end back to where it begins.
    pub fn steps(&self) -> impl Iterator<Item = (RoomId, Direction)> {
        self.steps.iter().map(|step| (step.at, step.go))
    }

    /// The directions one walks, in order. The end itself describes the way
    /// into it once more, so it is left out.
    pub(crate) fn directions(&self) -> impl Iterator<Item = Direction> + '_ {
        crossings(self.steps.iter().map(|step| step.go))
    }

    /// Where to go from here: `path_dir`. If the quarry has left the trail it is looked for again, from
    /// here. Nothing if they are here, if they are not found, or if this room is not on the trail.
    ///
    /// Whoever follows a trail to a room has to see for themselves that they are there: from its end
    /// it goes on as it came, if there is an exit that way, whether or not that leads anywhere.
    pub fn next(&mut self, world: &World, here: RoomId) -> Option<Direction> {
        let Goal { quarry, end } = self.goal;
        if let Quarry::Somebody(who) = quarry {
            let there = world.room_of(who)?;
            if there == here {
                return None;
            }
            if there != end && !self.passes(there) {
                self.steps = Trail::find(world, here, quarry, self.range)?.steps;
            }
        }
        let exits = &world.room(here)?.exits;
        let step = |step: &&Step| step.at == here && exits[step.go].is_some();
        self.steps.iter().find(step).map(|step| step.go)
    }

    fn passes(&self, room: RoomId) -> bool {
        self.steps.iter().any(|step| step.at == room)
    }
}

/// Some monsters leave no trail.
fn is_in(world: &World, quarry: Quarry, room: RoomId) -> bool {
    match quarry {
        Quarry::Room(there) => there == room,
        Quarry::Somebody(who) => world.room_of(who) == Some(room) && trackable(world, who),
    }
}

/// A program may have moved somebody, given them a flag or taken them out of the game.
pub(crate) fn trackable(world: &World, who: CharacterId) -> bool {
    world
        .character(who)
        .is_some_and(|is| !is.traits().flags.has(MonsterFlags::NOTRACK))
}

/// A room, and how one got there: from which of those before, and by which way.
struct Reached {
    at: RoomId,
    from: Option<(usize, Direction)>,
}

/// `path_build`: the first room in which it is, and the steps that lead there from here.
/// Whoever looks for a name may set a program off in each room. Ask for the
/// world again after every call, since even the exits may be different.
pub(crate) fn search<G>(
    game: &mut G,
    view: impl Fn(&G) -> &World,
    here: RoomId,
    range: Range,
    mut finds: impl FnMut(&mut G, RoomId) -> Option<Quarry>,
) -> Option<Trail> {
    if finds(game, here).is_some() {
        return None;
    }
    let mut reached = vec![Reached {
        at: here,
        from: None,
    }];
    let mut seen = BTreeSet::from([here]);
    let (mut looked_at, mut count) = (0, 0);
    while looked_at < reached.len() {
        for go in Direction::ALL {
            let world = view(game);
            let start = world.room(here)?;
            let room = world.room(reached[looked_at].at)?;
            let Some(to) = way(world, start, range.ways, room, go) else {
                continue;
            };
            if seen.contains(&to) {
                continue;
            }
            if let Some(quarry) = finds(game, to) {
                return Some(Trail {
                    goal: Goal { quarry, end: to },
                    range,
                    steps: back(&reached, to, (looked_at, go)),
                });
            }
            count += 1;
            if count < range.rooms {
                seen.insert(to);
                reached.push(Reached {
                    at: to,
                    from: Some((looked_at, go)),
                });
            }
        }
        looked_at += 1;
    }
    None
}

/// The room behind this exit, if it may be on a trail that begins in `start`.
fn way(world: &World, start: &Room, ways: Ways, room: &Room, go: Direction) -> Option<RoomId> {
    let exit = room.exits[go].as_ref()?;
    let to = world.find_room(exit.to)?;
    let there = world.room(to)?;
    let shut = if ways.closed_doors {
        DoorFlags::LOCKED
    } else {
        DoorFlags::CLOSED
    };
    let counts = !there.flags.has(RoomFlags::DEATH)
        && (ways.other_zones || there.zone == start.zone)
        && !exit.flags.has(shut);
    counts.then_some(to)
}

/// From the end to where the search began.
fn back(reached: &[Reached], end: RoomId, last: (usize, Direction)) -> Vec<Step> {
    let mut steps = vec![Step {
        at: end,
        go: last.1,
    }];
    let mut came = Some(last);
    while let Some((from, go)) = came {
        let room = &reached[from];
        steps.push(Step { at: room.at, go });
        came = room.from;
    }
    steps
}

/// The first entry in the backwards list is the destination. It
/// repeats the arrival, so it contributes no crossing of its own.
fn crossings(
    backwards: impl DoubleEndedIterator<Item = Direction> + ExactSizeIterator,
) -> impl Iterator<Item = Direction> {
    backwards.skip(1).rev()
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Every choice of up to four directions, with the last way in twice,
    /// as `back` keeps it for the hunts that can follow a room.
    #[kani::proof]
    #[kani::unwind(7)]
    fn a_route_has_one_direction_for_each_crossing() {
        let mut steps = [Direction::North; 5];
        let length: usize = kani::any();
        kani::assume((2..=steps.len()).contains(&length));
        for step in &mut steps[1..length] {
            let at: usize = kani::any();
            kani::assume(at < Direction::ALL.len());
            *step = Direction::ALL[at];
        }
        steps[0] = steps[1];
        kani::cover!(length == 2, "one crossing");
        kani::cover!(length == 5 && steps[1] != steps[4], "a bend in the road");
        let mut route = crossings(steps[..length].iter().copied());
        for n in 0..length - 1 {
            assert_eq!(route.next(), Some(steps[length - 1 - n]));
        }
        assert_eq!(route.next(), None);
    }
}
