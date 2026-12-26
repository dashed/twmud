//! Somebody runs: `game::movement::run` and `do_run` in act.move.c, each with all of the way that comes of it.

use conformance::movement::flag::*;
use conformance::movement::{Character, Event, Land, Leads, Server, Then, Walked, Way, ran};
use ephyra::Source;
use game::world::number::Direction;
use rules::position::Position;

use super::{CITY, is_part, program, some_land, some_of, some_room};
use crate::{cover, reaches};

#[derive(Clone, Debug)]
struct Run {
    land: Land,
    who: usize,
    way: usize,
    /// What is typed behind the word, with the space before it.
    behind: String,
    /// Whoever is stopped by a trap or the like is somewhere else then, or has died of it.
    then: Option<usize>,
}

/// The same in Rust, too.
fn both(server: &mut Server, land: &Land, run: &Run) -> Walked {
    let Run { who, behind, .. } = run;
    let theirs = server.run(land, *who, behind);
    let theirs = theirs.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"));
    let ours = ran(land, *who, behind);
    assert_eq!(ours, theirs, "{who} types {behind:?} in {land:#?}");
    theirs
}

fn straight(to: usize) -> Option<Way> {
    Some(Way {
        to: Leads::To(to),
        flags: 0,
        key: -1,
        keyword: None,
    })
}

/// A short run, with a closed door at the far end. Sometimes there is a trap on the first step.
/// When triggered again it takes the runner into the house or kills them.
fn to_a_door(g: &mut Source) -> Run {
    let mut land = super::street_and_house();
    let mut runner = Character::new(0);
    runner.fate.trap = g.bool();
    let then = runner.fate.trap.then(|| g.int(1..=2));
    land.characters.push(runner);
    let way = super::NORTH;
    land.rooms[1].exits[way] = Some(Way {
        flags: EX_ISDOOR | EX_CLOSED,
        ..Way::new(Leads::To(0))
    });
    Run {
        land,
        who: 0,
        way,
        behind: " north".to_owned(),
        then,
    }
}

/// Rooms in a row, and somebody who runs through them. The row ends somewhere, at a door for instance, or
/// it is a ring.
fn some_run(g: &mut Source) -> Run {
    if g.bool_with(0.14) {
        return to_a_door(g);
    }
    let (mut land, who, way) = some_land(g);
    let from = land.characters[who].room;
    let rooms = g.int(land.rooms.len().max(3)..=6);
    while land.rooms.len() < rooms {
        let room = some_room(g, rooms);
        land.rooms.push(room);
    }
    let back = Direction::ALL[way].opposite() as usize;
    let row: Vec<_> = (0..g.int(2..=rooms))
        .map(|step| (from + step) % rooms)
        .collect();
    for pair in row.windows(2) {
        let [one, next] = [pair[0], pair[1]];
        land.rooms[one].exits[way] = straight(next);
        land.rooms[next].exits[back] = straight(one);
        land.rooms[next].zone = match g.bool_with(0.95) {
            true => land.rooms[one].zone,
            false => (land.rooms[one].zone + 1) % 3,
        };
        if g.bool_with(0.8) {
            land.rooms[next].flags = some_of(g, &[DEATH], 0.03);
            land.rooms[next].sector = CITY;
        }
    }
    let last = row[row.len() - 1];
    match g.int(0..=19) {
        0..=2 => land.rooms[last].exits[way] = straight(from),
        3..=9 => land.rooms[last].exits[way] = None,
        10 => land.rooms[row[1]].exits[back] = None,
        11 => land.rooms[from].exits[way] = straight(from),
        12 => land.rooms[from].exits[way] = None,
        _ => {}
    }

    let one = &mut land.characters[who];
    one.position = Position::Standing as i64;
    one.moves = *g.pick(&[
        1000, 1000, 100, 60, 40, 34, 30, 28, 27, 26, 25, 24, 22, 21, 20,
    ]);
    if g.bool_with(0.9) {
        one.affected &= !AFF_CHARM;
    }
    if g.bool_with(0.7) {
        one.body &= !ACT_LIQUID;
    }
    for one in &mut land.characters {
        *one = one.clone().possible();
    }
    // Now and then they are under the charm of somebody who is there.
    let is_there = |other: &usize| *other != who && land.characters[*other].room == from;
    let leader = (0..land.characters.len()).rfind(is_there);
    if let Some(leader) = leader.filter(|_| g.bool_with(0.08)) {
        land.characters[who].affected |= AFF_CHARM;
        land.follow = vec![(who, leader)];
    }
    // Whom something stops on the way, it stops in one step of ten or so.
    land.characters[who].fate.trap = g.bool_with(0.05);

    let name = Direction::ALL[way].name();
    let behind = match g.int(0..=19) {
        0 => String::new(),
        1 => " nowhere".to_owned(),
        2 => format!(" {name} now"),
        3 => format!("   {}", name.to_uppercase()),
        _ => format!(" {}", &name[..g.int(1..=name.len())]),
    };
    let then = g.bool_with(0.8).then(|| g.int(0..=rooms));
    Run {
        land,
        who,
        way,
        behind,
        then,
    }
}

/// What is read, and then what else happens.
const OUTCOMES: [&str; 20] = [
    "The proper format",
    "isn't a valid direction",
    "You feel too tired to run at this moment",
    "at the thought of running away from",
    "Do you like to run into things",
    "seems futile",
    "You take off, running",
    " suddenly takes off, running",
    "you can not run in this direction any further",
    "You feel too tired to run any further",
    "exhausted from their run",
    "panting heavily from their run",
    "they get through three rooms or more",
    "they run in a ring until they are tired",
    "something stops them on the way",
    "their mount runs",
    "whoever follows them stays behind",
    "a door stops them",
    "they are taken somewhere else",
    "they die on the way",
];

/// The same is asked, read and done in the same order, and the same people are at the same places in the
/// end, with as many movement points. So it is if what stops somebody takes them somewhere else, or kills
/// them.
#[test]
fn somebody_runs_as_in_the_server() {
    let mut server = Server::new(program());
    reaches(&OUTCOMES, 4_000, some_run, |run| {
        let walked = both(&mut server, &run.land, &run);
        note(&run, &walked);
        // What says that nothing has happened leaves them where they are.
        let fate = &run.land.characters[run.who].fate;
        let stops = [
            ("special", fate.special),
            ("trap", fate.trap),
            ("death", true),
        ];
        let stops = stops.map(|(part, does)| if does { part } else { "" });
        let stops = |event: &Event| is_part(event, &stops) && about(event) == Some(run.who);
        let last = walked.events.iter().rposition(stops);
        let (Some(last), Some(to)) = (last, run.then) else {
            return;
        };
        let mut land = run.land.clone();
        let is_killed = to >= land.rooms.len();
        let what = match is_killed {
            true => Then::Gone(run.who),
            false => Then::Go(run.who, to),
        };
        land.then = vec![(last, what)];
        both(&mut server, &land, &run);
        cover(!is_killed, OUTCOMES[18]);
        cover(is_killed, OUTCOMES[19]);
    });
}

fn about(event: &Event) -> Option<usize> {
    match event {
        Event::Part(_, who, _) => Some(*who),
        _ => None,
    }
}

fn reads(walked: &Walked, what: &str) -> bool {
    let mut events = walked.events.iter();
    events.any(|event| matches!(event, Event::Tell(_, text) if text.contains(what)))
}

fn note(run: &Run, walked: &Walked) {
    let Run { land, who, way, .. } = run;
    let (texts, others) = OUTCOMES.split_at(12);
    for text in texts {
        cover(reads(walked, text), *text);
    }
    let from = land.characters[*who].room;
    let looks = |event: &&Event| is_part(event, &["look"]) && about(event) == Some(*who);
    let steps = walked.events.iter().filter(looks).count();
    let is_tired = reads(walked, "You feel too tired to run any further");
    let ends = walked.events.iter().rposition(|event| {
        is_part(event, &["trap", "death"]) && about(event).is_some_and(|one| one == *who)
    });
    let last = walked
        .after
        .people
        .iter()
        .position(|room| room.contains(who));
    let door = last.and_then(|room| land.rooms[room].exits[*way].as_ref());
    let runs = reads(walked, "You take off, running");
    cover(steps >= 3, others[0]);
    cover(steps > land.rooms.len() && is_tired, others[1]);
    cover(ends.is_some() && land.characters[*who].fate.trap, others[2]);
    let mounted = land.mount.iter().any(|(rider, _)| rider == who);
    cover(mounted && steps > 0, others[3]);
    let stays = |one: &usize| walked.after.people[from].contains(one);
    let mut follow = land.follow.iter().filter(|(_, leader)| leader == who);
    let follows = follow.any(|(one, _)| land.characters[*one].room == from && stays(one));
    cover(steps > 0 && last != Some(from) && follows, others[4]);
    let closed = door.is_some_and(|door| door.flags & EX_CLOSED != 0);
    cover(runs && steps > 0 && closed && !is_tired, others[5]);
}
