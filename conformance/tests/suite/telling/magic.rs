//! Light and darkness that meet when somebody comes into a room: who loses which flag, which items
//! give nothing more, and what their owners read. The rule is `game::effects::cuts::meet`, and
//! `World::enter` is the only way into a room.

use conformance::places::{CONTINUAL_DARK, CONTINUAL_LIGHT, FLAGS};
use conformance::telling::Way;
use game::sight::View;

use super::*;
use crate::shapes::waits;

const BOTH: i64 = CONTINUAL_LIGHT | CONTINUAL_DARK;
/// APPLY_SPELL2: flags of the other word, where the same bits mean something else.
const OTHER_FLAGS: i64 = 48;
/// WEAR_FINGER_R and WEAR_NECK_1.
const PLACES: [usize; 2] = [1, 3];

fn ring(place: Place, effects: Vec<(i64, i64)>) -> Thing {
    Thing {
        place,
        effects,
        ..thing("ring", "a ring")
    }
}

/// Somebody comes in both, which has to do the same.
fn comes(server: &mut Server, ours: &mut Ours, way: Way, who: usize, room: usize) -> Vec<Event> {
    let (theirs, our) = (server.come(way, who, room), ours.come(way, who, room));
    assert_eq!(our, theirs, "{way:?} of {who} into {room}");
    assert_eq!(ours.magic(), server.magic(), "{way:?} of {who} into {room}");
    our
}

/// How somebody has a flag.
#[derive(Clone, Copy, Debug)]
enum Has {
    Nothing,
    /// Something has set it, and nothing gives it.
    Set(i64),
    Worn(i64),
    /// It is set, and what they carry would give both.
    Carries(i64),
}

/// One, two and three people, each with light, darkness, both or nothing, whatever it comes from:
/// that is every order in which they can have come.
#[test]
fn light_and_darkness_end_each_other() {
    let mut server = Server::new(program());
    let mut all = vec![Has::Nothing];
    for flags in [CONTINUAL_LIGHT, CONTINUAL_DARK, BOTH] {
        all.extend([Has::Set(flags), Has::Worn(flags), Has::Carries(flags)]);
    }
    let mut rooms: Vec<Vec<Has>> = all.iter().map(|has| vec![*has]).collect();
    let mut faded = 0;
    for people in 1..=3 {
        for has in &rooms {
            assert_eq!(has.len(), people);
            let mut characters = Vec::new();
            let mut items = Vec::new();
            for (n, has) in has.iter().enumerate() {
                let set = match *has {
                    Has::Set(flags) | Has::Carries(flags) => flags,
                    _ => 0,
                };
                characters.push(Character {
                    affected: set,
                    room: Some(usize::from(n == 0)),
                    ..somebody(NAMES[n])
                });
                match *has {
                    Has::Worn(flags) => {
                        items.push(ring(Place::Worn(n, PLACES[0]), vec![(FLAGS, flags)]));
                    }
                    Has::Carries(_) => {
                        items.push(ring(Place::Carried(n), vec![(FLAGS, BOTH)]));
                    }
                    _ => {}
                }
            }
            let mut scene = scene(characters);
            scene.land.rooms.push(Room::default());
            scene.land.items = items;
            server.lay_out(&scene);
            faded += comes(&mut server, &mut Ours::new(&scene), Way::Alone, 0, 0).len();
        }
        let more = |has: &Vec<Has>| {
            let has = has.clone();
            all.iter().map(move |one| [&has[..], &[*one]].concat())
        };
        rooms = rooms.iter().flat_map(more).collect();
    }
    assert_eq!(faded, 780, "items that have faded");
}

/// Word for word, so that a mistake which both have would show.
#[test]
fn whoever_wears_it_reads_it() {
    let mut server = Server::new(program());
    let mut scene = scene(vec![somebody("Alia"), somebody("Borin"), somebody("Cora")]);
    scene.land.characters[0].room = Some(1);
    scene.land.rooms.push(Room {
        flags: DARK,
        night: true,
        ..Room::default()
    });
    let gives = |flags| vec![(17, 3), (FLAGS, flags), (18, 2)];
    scene.land.items = vec![
        ring(Place::Worn(0, PLACES[0]), gives(CONTINUAL_DARK)),
        ring(Place::Worn(1, PLACES[0]), gives(CONTINUAL_LIGHT)),
    ];
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    let events = comes(&mut server, &mut ours, Way::Walk, 0, 0);
    let text = Text::from("Some magic fades away from a ring.\n\r");
    assert_eq!(events, [1, 0].map(|who| Event::Read(who, text.clone())));
    let (flags, items) = ours.magic();
    assert_eq!(flags, [0; 3]);
    assert_eq!(items, vec![vec![(17, 3), (18, 2)]; 2]);
    // It is over for good.
    assert_eq!(comes(&mut server, &mut ours, Way::Walk, 1, 1), []);
    assert_eq!(comes(&mut server, &mut ours, Way::Walk, 0, 1), []);
}

/// Whoever brings light into the dark still shines when the others read, and not any more when they
/// read themselves.
#[test]
fn the_last_light_goes_before_its_owner_reads() {
    let mut server = Server::new(program());
    let mut scene = scene(vec![somebody("Alia"), somebody("Borin")]);
    scene.land.characters[0].room = Some(1);
    scene.land.rooms.push(Room::default());
    scene.land.rooms[0] = Room {
        flags: DARK,
        night: true,
        ..Room::default()
    };
    scene.land.items = vec![
        ring(Place::Worn(0, PLACES[0]), vec![(FLAGS, CONTINUAL_LIGHT)]),
        ring(Place::Worn(1, PLACES[0]), vec![(FLAGS, CONTINUAL_DARK)]),
    ];
    server.lay_out(&scene);
    let events = comes(&mut server, &mut Ours::new(&scene), Way::Walk, 0, 0);
    let reads = |who, what| {
        let text = format!("Some magic fades away from {what}.\n\r");
        Event::Read(who, Text::from(text.as_str()))
    };
    assert_eq!(events, [reads(1, "a ring"), reads(0, "something")]);
}

// ---- Generated -----------------------------------------------------------------------------

/// The first one wears the only light, and has a dark room to go to, where the second one stands
/// with more darkness.
fn the_last_light(scene: &mut Scene) {
    let land = &mut scene.land;
    land.rooms[0] = Room {
        flags: DARK,
        night: true,
        ..Room::default()
    };
    for who in &mut land.characters {
        who.affected &= !CONTINUAL_LIGHT;
    }
    land.characters[0] = Character {
        room: Some(1),
        ..somebody(NAMES[0])
    };
    land.characters[1].room = Some(0);
    land.characters[1].affected |= CONTINUAL_DARK;
    land.items
        .retain(|item| !matches!(item.place, Place::Worn(..)));
    let light = vec![(FLAGS, CONTINUAL_LIGHT)];
    land.items.push(ring(Place::Worn(0, PLACES[0]), light));
    if !scene.connections.contains(&Some(0)) {
        scene.connections.push(Some(0));
    }
    scene.writing.retain(|who| *who != 0);
}

/// The last one is a god, who can summon others. Says whether it is a scene of [`the_last_light`].
fn some_people(g: &mut Source) -> (Scene, bool) {
    let mut scene = some_scene(g);
    let land = &mut scene.land;
    for room in &mut land.rooms {
        // No horse goes inside.
        room.flags &= DARK;
    }
    let rooms = land.rooms.len();
    land.characters.truncate(NAMES.len() - 1);
    land.characters.push(Character {
        trust: 10,
        room: Some(g.int(0..=rooms - 1)),
        ..somebody(NAMES[NAMES.len() - 1])
    });
    let count = land.characters.len();
    scene
        .connections
        .retain(|who| who.is_none_or(|who| who < count));
    scene.watching.retain(|who| *who < count);
    let waits: Vec<_> = (0..count).map(|n| waits(&land.characters, n)).collect();
    for (n, who) in land.characters.iter_mut().enumerate() {
        // Whoever has another shape has everything there.
        if waits[n] {
            continue;
        }
        // Those who are nowhere come later.
        who.affected |= some_of(g, &[CONTINUAL_LIGHT, CONTINUAL_DARK], 0.2);
        for place in PLACES {
            if g.bool_with(0.35) {
                let one = |g: &mut Source| {
                    let flags = *g.pick(&[CONTINUAL_LIGHT, CONTINUAL_DARK, BOTH, AFF_INFRAVISION]);
                    let more = if g.bool_with(0.3) {
                        AFF_DETECT_INVISIBLE
                    } else {
                        0
                    };
                    let on = *g.pick(&[FLAGS, FLAGS, FLAGS, FLAGS, OTHER_FLAGS, FLAGS + 256]);
                    if g.bool_with(0.2) {
                        (18, 1)
                    } else {
                        (on, flags | more)
                    }
                };
                let effects = (0..g.int(1..=5)).map(|_| one(g)).collect();
                let place = match g.bool_with(0.8) && who.room.is_some() {
                    true => Place::Worn(n, place),
                    false => Place::Carried(n),
                };
                land.items.push(Thing {
                    invisible: g.bool_with(0.3),
                    ..ring(place, effects)
                });
            }
        }
    }
    let is_last_light = rooms > 1 && g.bool_with(0.2);
    if is_last_light {
        the_last_light(&mut scene);
    }
    let land = &scene.land;
    // Somebody rides whoever stands beside them, and stands when they get off.
    let stands = |n: &usize| {
        let is = &land.characters[*n];
        is.room.filter(|_| is.position == STANDING)
    };
    let pairs = (0..count).flat_map(|rider| (0..count).map(move |mount| (rider, mount)));
    let beside = |(rider, mount): &(usize, usize)| rider != mount && stands(rider) == stands(mount);
    let pairs: Vec<_> = pairs
        .filter(|pair| stands(&pair.0).is_some() && beside(pair))
        .collect();
    if !pairs.is_empty() && g.bool_with(0.7) {
        let (rider, mount) = *g.pick(&pairs);
        scene.land.characters[rider].mount = Some(mount);
    }
    (scene, is_last_light)
}

const WAYS: [Way; 4] = [Way::Alone, Way::Walk, Way::Goto, Way::Summon];

/// The way if the server lets them come so, and otherwise the plain one.
fn possible(ours: &Ours, way: Way, who: usize, room: usize) -> Way {
    let (id, last) = (ours.land.characters[who], ours.land.characters.len() - 1);
    let world = ours.world();
    let is = world.character(id).unwrap();
    let monster = ours.land.land.characters[who].body & ACT_ISNPC != 0;
    let from = world.room_of(id);
    let can = match way {
        Way::Alone => true,
        // A mount goes with its rider.
        Way::Walk => from.is_some() && world.rider(id).is_none(),
        Way::Goto => from.is_some() && !monster,
        Way::Summon => {
            let there = world.room_of(ours.land.characters[last]);
            let immortal = sight::is_immortal(is, &ours.rank(id));
            from.is_some() && !monster && !immortal && there == Some(ours.land.rooms[room])
        }
    };
    if can { way } else { Way::Alone }
}

#[test]
fn everybody_reads_what_fades() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let (scene, is_last_light) = some_people(g);
        let (people, rooms) = (scene.land.characters.len(), scene.land.rooms.len());
        let god = scene.land.characters[people - 1].room.unwrap();
        let acts = |who: &usize| !waits(&scene.land.characters, *who);
        let acts: Vec<_> = (0..people).filter(acts).collect();
        let mut comes = |_| {
            let way = *g.pick(&WAYS);
            let room = match way {
                Way::Summon => god,
                _ => g.int(0..=rooms - 1),
            };
            (way, *g.pick(&acts), room)
        };
        let mut steps: Vec<_> = (0..6).map(&mut comes).collect();
        // They ride at first, while there is something left to fade.
        let mut characters = scene.land.characters.iter();
        if let Some(rider) = characters.position(|who| who.mount.is_some()) {
            (steps[0].0, steps[0].1) = (Way::Walk, rider);
        }
        if is_last_light {
            steps[0] = (Way::Walk, 0, 0);
        }
        (scene, steps)
    };
    let outcomes = [
        "by Alone",
        "by Walk",
        "by Goto",
        "by Summon",
        "a mount brings it",
        "their own fades",
        "that of another fades",
        "it is not seen",
        "their light is gone",
        "nobody reads it",
        "a program sees it",
        "it still gives something",
        "more than one of an item",
    ];
    reaches(&outcomes, 1500, scenes, |(scene, steps)| {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        for (way, who, room) in steps {
            let way = possible(&ours, way, who, room);
            let mount = ours.world().mount(ours.land.characters[who]);
            let (flags, before) = ours.magic();
            let events = comes(&mut server, &mut ours, way, who, room);
            let after = ours.magic().1;
            let changed: Vec<_> = (0..before.len())
                .filter(|n| before[*n] != after[*n])
                .collect();
            cover(!changed.is_empty(), format!("by {way:?}"));
            cover(!changed.is_empty() && events.is_empty(), "nobody reads it");
            let gives = |n: &usize| after[*n].iter().any(|(on, _)| *on == FLAGS);
            cover(changed.iter().any(gives), "it still gives something");
            let less = |n: &usize| before[*n].len() - after[*n].len() > 1;
            cover(changed.iter().any(less), "more than one of an item");
            for event in &events {
                let (reader, text) = match event {
                    Event::Read(who, text) => (*who, text.as_bytes()),
                    Event::Saw(who, seen) => (*who, seen.text.as_bytes()),
                    Event::Log(_) | Event::Wakes(_) => unreachable!("nobody says so"),
                };
                let is_mount = way == Way::Walk && mount == Some(ours.land.characters[reader]);
                cover(is_mount, "a mount brings it");
                cover(reader == who, "their own fades");
                cover(reader != who && !is_mount, "that of another fades");
                cover(
                    text.starts_with(b"Some magic fades away from something."),
                    "it is not seen",
                );
                cover(matches!(event, Event::Saw(..)), "a program sees it");
                let brought_light = flags[who] & BOTH == CONTINUAL_LIGHT;
                let sees = flags[who] & AFF_BLIND == 0;
                let is_hidden = |n: &usize| {
                    let item = &scene.land.items[*n];
                    item.invisible && matches!(item.place, Place::Worn(one, _) if one == who)
                };
                let shows = !changed.iter().any(is_hidden);
                cover(
                    reader == who
                        && brought_light
                        && sees
                        && shows
                        && text.starts_with(b"Some magic fades away from something."),
                    "their light is gone",
                );
            }
        }
    });
}
