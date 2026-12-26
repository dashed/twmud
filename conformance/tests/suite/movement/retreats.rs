//! Whoever retreats from a fight: `game::attacking::retreat` and `do_retreat` in skills.c, each with all of
//! the walk that comes of it.

use conformance::movement::flag::*;
use conformance::movement::{
    Character, Event, Land, Leads, Server, Then, Typed, Walked, Way, retreated,
};
use ephyra::Source;
use game::world::number::Direction;
use rules::position::Position;

use super::{CITY, ON_ARRIVAL, is_part, program, some_land, some_of};
use crate::{cover, reaches};

#[derive(Clone, Debug)]
struct Retreat {
    land: Land,
    who: usize,
    draws: i64,
    /// What is typed behind the word, with the space before it.
    behind: String,
    /// What a program does as somebody arrives: which one, to whom, and whether it ends them.
    then: Option<(usize, usize, bool)>,
}

/// The same in Rust, too.
fn both(server: &mut Server, land: &Land, retreat: &Retreat) -> Walked {
    let Retreat {
        who, draws, behind, ..
    } = retreat;
    let typed = Typed {
        draws: *draws,
        behind,
    };
    let theirs = server.retreat(land, *who, typed);
    let theirs = theirs.unwrap_or_else(|how| panic!("the server ended with {how}: {land:#?}"));
    let ours = retreated(land, *who, typed);
    let [ours, theirs] = [ours, theirs].map(one_reader_after_the_other);
    assert_eq!(ours, theirs, "{who} types {behind:?} in {land:#?}");
    theirs
}

/// When a fight ends for several at once, the driver gives each of them all that they read, and only then
/// the next one. Each reads on a connection of their own, so nobody can see who read first.
fn one_reader_after_the_other(mut walked: Walked) -> Walked {
    let is_told = |event: &Event| matches!(event, Event::Tell(..));
    let tellings = walked
        .events
        .chunk_by_mut(|one, next| is_told(one) && is_told(next));
    for told in tellings {
        told.sort_by_key(|event| match event {
            Event::Tell(who, _) => Some(*who),
            _ => None,
        });
    }
    walked
}

/// Two opponents strike. If the way is open, a greeting takes one into the house while the
/// other stays in the street. Only the one in the street should stop fighting the newcomer.
fn from_the_street(g: &mut Source) -> Retreat {
    let mut land = super::street_and_house();
    land.characters = vec![Character::new(0); 3];
    land.characters[0].level = 3;
    land.characters[0].retreats = 100;
    land.fights = vec![(0, 1), (1, 0), (2, 0)];
    if g.bool() {
        let mut rider = Character::new(0);
        rider.fate.rides = true;
        land.characters.push(rider);
        land.mount.push((3, 0));
    }
    // Only the north exit exists. Odd numbers put the opponent in the house (room 1).
    let behind = if g.bool_with(0.3) { " south" } else { " north" };
    Retreat {
        land,
        who: 0,
        draws: g.int(1..=100),
        behind: behind.to_owned(),
        then: Some((2 * g.int(0..=1) + 1, g.int(1..=2), false)),
    }
}

fn some_retreat(g: &mut Source) -> Retreat {
    if g.bool_with(0.12) {
        return from_the_street(g);
    }
    let (mut land, who, way) = some_land(g);
    let room = land.characters[who].room;
    if land.characters.len() == 1 {
        land.characters.push(Character::new(room));
    }
    let standing = Position::Standing as i64;
    let retreats = *g.weighted(&[(14, 60), (3, 100), (1, 1), (1, 0)]);
    let berserk = some_of(g, &[AFF_BERSERK], 0.05);
    let one = &mut land.characters[who];
    (one.retreats, one.position) = (retreats, standing);
    one.affected |= berserk;
    if g.bool_with(0.9) {
        // A warrior, who learns it.
        one.classes = 0;
    }
    let rooms = land.rooms.len();
    let exit = &mut land.rooms[room].exits[way];
    match g.int(0..=19) {
        0 => *exit = None,
        1..=8 => {
            let to = g.int(0..=rooms - 1);
            *exit = Some(Way {
                to: Leads::To(to),
                flags: 0,
                key: -1,
                keyword: None,
            });
            (land.rooms[to].flags, land.rooms[to].sector) = (0, CITY);
        }
        _ => {}
    }

    // Somebody rides whoever fights.
    if g.bool_with(0.15) {
        land.mount.retain(|pair| pair.0 != who && pair.1 != who);
        land.mount.push((land.characters.len(), who));
        let mut rider = Character::new(room);
        rider.fate.rides = g.bool_with(0.8);
        land.characters.push(rider);
    }

    // Whoever is on somebody does not strike at them.
    let with = |pair: &&(usize, usize)| pair.0 == who || pair.1 == who;
    let with = land.mount.iter().filter(with);
    let with: Vec<_> = with.flat_map(|pair| [pair.0, pair.1]).collect();
    let mut others: Vec<_> = (0..land.characters.len()).collect();
    others.retain(|one| *one != who && !with.contains(one));
    if others.is_empty() {
        others.push(land.characters.len());
        land.characters.push(Character::new(room));
    }
    others.retain(|_| g.bool_with(0.7));
    for other in &others {
        let berserk = some_of(g, &[AFF_BERSERK], 0.15);
        let other = &mut land.characters[*other];
        (other.room, other.position) = (room, standing);
        other.affected |= berserk;
    }
    // Whom they have come from another room to strike at is on no mount in that one.
    let place = |who: &usize| land.characters[*who].room;
    let mut mount = std::mem::take(&mut land.mount);
    mount.retain(|(rider, mount)| place(rider) == place(mount));
    land.mount = mount;

    let whom = others.first().copied().filter(|_| g.bool_with(0.95));
    land.fights = whom.into_iter().map(|whom| (who, whom)).collect();
    let strikes = others.iter().filter(|_| g.bool_with(0.8));
    land.fights.extend(strikes.map(|other| (*other, who)));
    let is_struck_by = whom.filter(|whom| land.fights.contains(&(*whom, who)));
    land.holds = is_struck_by
        .into_iter()
        .filter(|_| g.bool_with(0.06))
        .collect();
    for one in &mut land.characters {
        *one = one.clone().possible();
    }

    let name = Direction::ALL[way].name();
    let behind = match g.int(0..=19) {
        0 => String::new(),
        1 => "  ".to_owned(),
        2 => " nowhere".to_owned(),
        3 => format!(" {name} now"),
        4 => format!("   {}", name.to_uppercase()),
        _ => format!(" {}", &name[..g.int(1..=name.len())]),
    };
    // Often it takes one of those who strike at them.
    let strikes = land.fights.iter().filter(|(_, whom)| *whom == who);
    let strikes: Vec<_> = strikes.map(|(one, _)| *one).collect();
    let taken = match strikes.is_empty() || g.bool_with(0.4) {
        true => g.int(0..=1_000),
        false => *g.pick(&strikes),
    };
    let then = (g.int(0..=1_000), taken, g.bool());
    Retreat {
        land,
        who,
        draws: g.int(1..=101),
        behind,
        then: g.bool_with(0.5).then_some(then),
    }
}

/// What is read, and then what else happens.
const OUTCOMES: [&str; 20] = [
    "You are CHARMED",
    "You lack the training",
    "lost the ability",
    "You're not fighting",
    "like a coward",
    "all tied up",
    " to retreat",
    " is blocked by ",
    "but which way",
    "you cannot go that way",
    "make a strategic retreat",
    "makes a strategic retreat",
    "You come to your senses",
    "they go",
    "they do not go, though the way is open",
    "their rider leads them",
    "two who struck at them stop",
    "whoever strikes at them is somewhere else and goes on",
    "a program ends somebody",
    "a program moves somebody",
];

/// The same is asked, drawn, read and done, in the same order. In the end the same people fight, wait and
/// are there. So it is if a program takes somebody away as they arrive.
#[test]
fn somebody_retreats_as_in_the_server() {
    let mut server = Server::new(program());
    reaches(&OUTCOMES, 4_000, some_retreat, |retreat| {
        let walked = both(&mut server, &retreat.land, &retreat);
        note(&retreat, &walked);
        let programs = walked.events.iter().enumerate();
        let programs = programs.filter(|(_, event)| is_part(event, &ON_ARRIVAL));
        let programs: Vec<_> = programs.map(|(place, _)| place).collect();
        let there = walked.after.characters.iter().enumerate();
        let there = there.filter(|(_, is)| is.is_some());
        let there: Vec<_> = there.map(|(who, _)| who).collect();
        let Some((which, whom, ends)) = retreat.then.filter(|_| !programs.is_empty()) else {
            return;
        };
        let whom = match there.contains(&whom) {
            true => whom,
            false => there[whom % there.len()],
        };
        let what = match ends {
            true => Then::Gone(whom),
            false => Then::Go(whom, which % retreat.land.rooms.len()),
        };
        let mut land = retreat.land.clone();
        land.then = vec![(programs[which % programs.len()], what)];
        let walked = both(&mut server, &land, &retreat);
        cover(ends, OUTCOMES[18]);
        cover(!ends, OUTCOMES[19]);
        cover(goes_on(&retreat, &walked), OUTCOMES[17]);
    });
}

fn note(retreat: &Retreat, walked: &Walked) {
    let Retreat { land, who, .. } = retreat;
    let reads = |what: &str| {
        let mut events = walked.events.iter();
        events.any(|event| matches!(event, Event::Tell(_, text) if text.contains(what)))
    };
    let (texts, others) = OUTCOMES.split_at(13);
    for text in texts {
        cover(reads(text), *text);
    }
    let room = |one: usize| land.characters[one].room;
    let stays = walked.after.people[room(*who)].contains(who);
    let tries = reads("make a strategic retreat");
    cover(tries && !stays, others[0]);
    cover(tries && stays, others[1]);
    let is_ridden = land.mount.iter().any(|(_, mount)| mount == who);
    cover(tries && !stays && is_ridden, others[2]);
    let strikes = land.fights.iter().filter(|(_, whom)| whom == who);
    let stopped = strikes.filter(|(one, _)| !still_strikes(retreat, walked, *one));
    cover(stopped.count() > 1, others[3]);
}

/// Whether this one strikes at them when it is over.
fn still_strikes(retreat: &Retreat, walked: &Walked, one: usize) -> bool {
    let now = walked.after.characters[one].as_ref();
    now.is_some_and(|now| now.fights == Some(retreat.who))
}

/// They went, and somebody whom a program took elsewhere just then still strikes at them.
fn goes_on(retreat: &Retreat, walked: &Walked) -> bool {
    let Retreat { land, who, .. } = retreat;
    let left = land.characters[*who].room;
    let strikes = land.fights.iter().filter(|(_, whom)| whom == who);
    let mut strikes = strikes.map(|(one, _)| *one);
    let people = &walked.after.people;
    !people[left].contains(who)
        && strikes.any(|one| !people[left].contains(&one) && still_strikes(retreat, walked, one))
}
