//! The copy of a player's corpse, for a server that crashes. When it starts again, all that was in the
//! corpse comes back, or nothing: whatever somebody has of it already does not come twice.

use conformance::combat::number::{ACT_ISNPC, ITEM_ARMOR, ITEM_CONTAINER};
use conformance::combat::{Seen, Server, What};
use conformance::scratch;
use ephyra::Source;

use super::program;
use crate::{cover, reaches};

/// What becomes of a corpse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Lies,
    /// Somebody takes something out of it: of all that was in it, or in the bag in it, this.
    Loses(usize),
    /// Its time is over, and all falls to the ground.
    Dissolves,
    /// It is gone, with all that is in it.
    Ends,
}

/// A player who dies with so many things. The rent of each is another one.
#[derive(Clone, Copy, Debug)]
struct Death {
    things: usize,
    /// The first of these is a bag, and all others are in it.
    has_bag: bool,
    fate: Fate,
    /// It comes before the next death.
    at_once: bool,
}

fn fate(g: &mut Source, things: usize) -> Fate {
    match g.int(0..=4) {
        0 | 1 => Fate::Lies,
        2 if things > 0 => Fate::Loses(g.int(0..things)),
        3 => Fate::Dissolves,
        _ => Fate::Ends,
    }
}

fn death(g: &mut Source) -> Death {
    let things = g.int(0..=4_usize);
    Death {
        things,
        has_bag: g.bool(),
        fate: fate(g, things),
        at_once: g.bool(),
    }
}

/// One or two die, and the server starts again. The other fate is that of the corpse which came back.
fn crash(g: &mut Source) -> (Vec<Death>, Fate) {
    let deaths = g.int(1..=2);
    let deaths: Vec<Death> = (0..deaths).map(|_| death(g)).collect();
    let things = deaths[deaths.len() - 1].things;
    (deaths, fate(g, things))
}

/// Somebody who takes things, in a room of their own. The dead come after them.
const TAKER: usize = 0;
const ROOM: usize = 1;

/// An item, and all that is in it, by name.
#[derive(Debug, PartialEq, Eq)]
struct Within {
    short: String,
    of: String,
    rent: i64,
    items: Vec<Within>,
}

fn within(seen: &Seen, what: What) -> Within {
    let thing = seen.thing(what);
    let items = thing.items.iter().map(|item| within(seen, *item));
    let mut items: Vec<Within> = items.collect();
    items.sort_by(|one, other| one.short.cmp(&other.short));
    Within {
        short: thing.short.clone(),
        of: thing.of.clone(),
        rent: thing.rent,
        items,
    }
}

fn meets(server: &mut Server, fate: Fate, corpse: What, things: &[What]) {
    match fate {
        Fate::Lies => return,
        Fate::Loses(which) => server.does(format_args!("take {} {TAKER}", things[which])),
        Fate::Dissolves => server.does(format_args!("dissolve {corpse}")),
        Fate::Ends => server.does(format_args!("end {corpse}")),
    };
}

/// The server crashes and starts again: which corpses come back, all in the room of the death. The
/// people and things of before are still there, which nothing here looks at.
fn restart(server: &mut Server) -> Vec<(What, Within)> {
    let known = server.does("see").seen.items.len();
    let seen = server.does("restart").seen;
    let new = |room: usize| {
        let items = seen.rooms[room].items.iter();
        items.copied().filter(move |item| *item >= known)
    };
    assert_eq!(new(0).count(), 0);
    new(ROOM).map(|item| (item, within(&seen, item))).collect()
}

const WHOLE: &str = "a corpse comes back with all that was in it";
const EMPTY: &str = "an empty corpse comes back";
const TAKEN: &str = "somebody has taken something out of it";
const FROM_A_BAG: &str = "somebody has taken something out of a bag in it";
const DISSOLVED: &str = "it has dissolved";
const ENDED: &str = "it is gone";
const OTHER_ONE: &str = "something becomes of the corpse of another one";
const AFTER: &str = "somebody has taken something out of what came back";
const TWICE: &str = "it comes back after a second crash";

#[test]
fn nothing_comes_back_twice() {
    let outcomes = [
        WHOLE, EMPTY, TAKEN, FROM_A_BAG, DISSOLVED, ENDED, OTHER_ONE, AFTER, TWICE,
    ];
    let mut server = Server::new(program());
    let folder = scratch("corpse");
    server.set(format_args!("folder {}", folder.display()));
    reaches(&outcomes, 400, crash, |(deaths, fate_after)| {
        let _ = std::fs::remove_file(folder.join("corpsedata.dat"));
        for request in ["new", "room 0 0", "room 0 0", "character 0"] {
            server.set(request);
        }
        server.set(format_args!("be {TAKER} body {ACT_ISNPC}"));
        let mut corpses: Vec<(What, Vec<What>)> = Vec::new();
        for (number, death) in deaths.iter().enumerate() {
            let who = number + 1;
            server.set(format_args!("character {ROOM}"));
            let first = server.does("see").seen.items.len();
            let things: Vec<What> = (first..first + death.things).collect();
            for (place, thing) in things.iter().enumerate() {
                let is_bag = death.has_bag && place == 0;
                let kind = if is_bag { ITEM_CONTAINER } else { ITEM_ARMOR };
                let rent = 10 * thing + 5;
                server.set(format_args!("item {kind} 100 0 0 0 0 {rent} 1"));
                if death.has_bag && place > 0 {
                    server.set(format_args!("put {thing} {first}"));
                } else {
                    server.set(format_args!("carry {thing} {who}"));
                }
            }
            let died = server.does(format_args!("die {who}"));
            let saved = died.parts("corpse_saved");
            assert_eq!(saved.len(), 1, "{died:?}");
            let corpse = saved[0][0] as What;
            corpses.push((corpse, things));
            if death.at_once {
                let (corpse, things) = &corpses[number];
                meets(&mut server, death.fate, *corpse, things);
            }
        }
        let last = deaths.len() - 1;
        // As it was when the copy was made.
        let seen = server.does("see").seen;
        let lies = deaths[last].fate == Fate::Lies;
        let copied = lies.then(|| within(&seen, corpses[last].0));
        for (death, (corpse, things)) in deaths.iter().zip(&corpses) {
            if !death.at_once {
                meets(&mut server, death.fate, *corpse, things);
            }
        }

        let came = restart(&mut server);
        let expected = Vec::from_iter(&copied);
        assert_eq!(
            came.iter().map(|came| &came.1).collect::<Vec<_>>(),
            expected
        );
        // After the next crash the same comes again, or nothing.
        if let Some((corpse, _)) = came.first() {
            let seen = server.does("see").seen;
            let things = &seen.thing(*corpse).items;
            let inside = things.iter().flat_map(|thing| &seen.thing(*thing).items);
            let things: Vec<What> = things.iter().chain(inside).copied().collect();
            meets(&mut server, fate_after, *corpse, &things);
        }
        let again = restart(&mut server);
        let expected = Vec::from_iter(copied.as_ref().filter(|_| fate_after == Fate::Lies));
        assert_eq!(
            again.iter().map(|came| &came.1).collect::<Vec<_>>(),
            expected
        );

        let fate = deaths[last].fate;
        let from_a_bag = matches!(fate, Fate::Loses(which) if which > 0) && deaths[last].has_bag;
        cover(fate == Fate::Lies && deaths[last].things > 0, WHOLE);
        cover(fate == Fate::Lies && deaths[last].things == 0, EMPTY);
        cover(matches!(fate, Fate::Loses(_)), TAKEN);
        cover(from_a_bag, FROM_A_BAG);
        cover(fate == Fate::Dissolves, DISSOLVED);
        cover(fate == Fate::Ends, ENDED);
        cover(
            fate == Fate::Lies && matches!(fate_after, Fate::Loses(_)),
            AFTER,
        );
        cover(fate == Fate::Lies && fate_after == Fate::Lies, TWICE);
        let is_late = |death: &Death| death.fate != Fate::Lies && !death.at_once;
        cover(
            fate == Fate::Lies && last > 0 && is_late(&deaths[0]),
            OTHER_ONE,
        );
    });
    std::fs::remove_dir_all(folder).unwrap();
}
