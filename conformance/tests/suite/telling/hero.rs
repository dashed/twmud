//! The emperor who hands out the ring of the hero, what the ring does, and the wraith who fetches it:
//! `game::hero_ring` and `game::monsters::wraiths` beside `mob_hero_ring`, `obj_hero_ring` and `herohunter`
//! of the server.

use conformance::hero::{Powers, Visit, Whereabouts};
use conformance::land::Room as Ground;
use conformance::movement::flag::{GOD_RM, IMMORT_RM};
use conformance::places::Place::{Carried, Inside, Room, Worn};
use conformance::playable::plain_character;
use conformance::save::Save;
use conformance::scratch_for_process;
use conformance::shops::Goods;
use conformance::world::NOW;
use game::effects::numbers::Numbers;
use game::fame::is_the_first_hero;
use game::world::live::ItemId;

use super::fame::lay_out;
use super::*;
use crate::shapes::takes_shape;

const RING: i32 = 3206;
/// Another thing with that name, and one that is neither.
const COPY: i32 = 5;
const STONE: i32 = 6;
const HOLD: usize = 17;
const NODROP: i64 = 1 << 7;
const PRICE: i64 = 10_000_000;

const GET: u16 = 10;
const GIVE: u16 = 72;
const BOW: u16 = 98;
const STEAL: u16 = 156;
const USE: u16 = 172;

const PLAYERS: [&str; 3] = ["ann", "ben", "cid"];
const BEN: usize = 1;
const EMPEROR: usize = 3;
const SHAPE: usize = 4;

/// More mana than anybody here can have.
const MORE: i16 = 1_000;

#[derive(Clone, Debug)]
struct Case {
    saves: Vec<Save>,
    scene: Scene,
    visits: Vec<Visit>,
}

fn some_save(g: &mut Source, name: &str) -> Save {
    let mut save = plain_character(name);
    (save.logon, save.god_info[0]) = (NOW.0 as _, 0);
    save.points.hero = *g.pick(&[-50, 0, 20, 30, 40]);
    save
}

fn some_player(g: &mut Source, name: &str) -> Character {
    let hit_points = *g.pick(&[1, 50, 100, 130]);
    Character {
        words: name.into(),
        flags: some_of(g, &[PLR_COLOR], 0.3),
        affected: some_of(g, &[AFF_BLIND, AFF_INVISIBLE], 0.05),
        trust: *g.pick(&[0, 0, 0, 0, 9]),
        sex: g.int(0..=2),
        hit_points: Some(hit_points),
        most_hit_points: 100,
        own: Some(Own {
            numbers: Numbers {
                most_hit_points: 100,
                more_mana: 20,
                more_movement: 30,
                ..Numbers::default()
            },
            mana: *g.pick(&[-3, 0, 60, MORE]),
            movement: *g.pick(&[0, 10, 1_000]),
            experience: *g.pick(&[0, PRICE - 1, PRICE, PRICE + 1, 6_000_000_000]),
            since: NOW.0,
            ..Own::default()
        }),
        ..somebody(name)
    }
}

/// A ring of the hero, something with its name, or something else that is of a kind or of none.
fn some_thing(g: &mut Source, place: Place) -> Thing {
    let (of, words) = *g.weighted(&[
        (6, (Some(RING), "ring hero")),
        (2, (Some(COPY), "ring hero copy")),
        (2, (Some(STONE), "ring stone")),
        (1, (None, "ring hero corpse")),
    ]);
    Thing {
        place,
        of,
        flags: some_of(g, &[NODROP], 0.15),
        invisible: g.bool_with(0.1),
        ..thing(words, &format!("the {words}"))
    }
}

fn some_visit(g: &mut Source, who: &[usize]) -> Visit {
    let who = *g.pick(who);
    if g.bool_with(0.4) {
        return Visit {
            emperor: Some(EMPEROR),
            who,
            command: *g.weighted(&[(9, BOW), (1, GET)]),
            argument: String::new(),
        };
    }
    let command = *g.weighted(&[(4, GET), (4, GIVE), (2, STEAL), (4, USE), (1, BOW)]);
    let names = [
        "ring", "ring", "ring", "hero", "2.ring", "3.ring", "0.ring", "x.ring", "the ring", "all",
        "all.ring", "allring", "stone", "copy", "corpse", "",
    ];
    let mut argument = format!(" {}", g.pick(&names));
    if g.bool_with(if command < GIVE { 0.05 } else { 0.9 }) {
        argument += " ";
        argument += g.pick(&[
            "ann", "ben", "cid", "emperor", "to ann", "me", "nobody", "2.ann",
        ]);
    }
    Visit {
        emperor: None,
        who,
        command,
        argument,
    }
}

fn some_case(g: &mut Source) -> Case {
    let mut characters: Vec<_> = PLAYERS.iter().map(|name| some_player(g, name)).collect();
    let monster = |name: &str| Character {
        body: ACT_ISNPC,
        words: name.into(),
        hit_points: Some(5),
        most_hit_points: 5,
        ..somebody(name)
    };
    characters.extend([monster("emperor"), monster("wolf")]);
    let is_shape = g.bool_with(0.3);
    if is_shape {
        takes_shape(&mut characters, BEN, SHAPE, None);
    }
    let who: Vec<_> = (0..characters.len())
        .filter(|who| *who != EMPEROR && !waits(&characters, *who))
        .collect();
    let mut scene = scene(characters);
    let play = who.iter().filter(|who| is_shape || **who != SHAPE);
    scene.connections = play.map(|who| Some(*who)).collect();
    let mut items = Vec::new();
    for person in &who {
        if g.bool_with(0.7) {
            items.push(some_thing(g, Worn(*person, HOLD)));
        }
    }
    for n in items.len()..items.len() + g.int(1..=8) {
        let place = match g.int(0..8) {
            0..3 => Room(0),
            3 if n > 0 => Inside(g.int(0..n)),
            _ => Carried(*g.pick(&who)),
        };
        items.push(some_thing(g, place));
    }
    scene.land.items = items;
    scene.land.ask_monsters();
    let names = [&PLAYERS[..], &["zoe"]].concat();
    let is_known = |_: &&&str| g.bool_with(0.6);
    let known: Vec<_> = names.iter().filter(is_known).copied().collect();
    Case {
        saves: known.iter().map(|name| some_save(g, name)).collect(),
        visits: (0..12).map(|_| some_visit(g, &who)).collect(),
        scene,
    }
}

fn goods() -> Goods {
    let kinds = [
        (1, "stone"),
        (COPY, "copy"),
        (STONE, "stone"),
        (RING, "ring"),
    ];
    let kind = |(number, name): (i32, &str)| {
        format!(
            "#{number}\n{name} hero~\nHero's {name}~\nThe {name} lies here.~\n~\n11 67 16386\n\
             {number} 0 0 0\n2 0 -1\n1 -1 1\n"
        )
    };
    Goods {
        items: kinds.into_iter().map(kind).collect(),
        shops: String::new(),
    }
}

/// Of whoever waits in a shape, the server knows in the own body what they were before.
fn compared(case: &Case, mut powers: Powers) -> Powers {
    for (who, powers) in powers.iter_mut().enumerate() {
        if waits(&case.scene.land.characters, who) {
            *powers = [0; 4];
        }
    }
    powers
}

const SEEN: [(&str, &str); 7] = [
    ("a ring for the hero", "bestows upon you the"),
    ("the emperor looks for a hero", "I am looking for the hero"),
    ("nobody gets it", "disintegrates when you try"),
    ("it cannot be given", "but it vanishes!"),
    ("it cannot be stolen", "cannot seem to steal"),
    ("too little experience", "nothing happens..."),
    ("all their strength", "a rush of power"),
];

/// Everybody reads the same, everything is in the same place, and everybody is as strong as in the server.
#[test]
fn the_ring_of_the_hero_goes_where_it_does_in_the_server() {
    let mut server = Server::new(program());
    let [lib, dir] = ["heroes", "rings"].map(scratch_for_process);
    let goods = goods();
    let seen = SEEN.map(|(outcome, _)| outcome);
    let others = [
        "the first hero has one",
        "gone, and the rest goes on",
        "more than they can have",
        "for a god",
        "in another shape",
        "nothing for the ring",
    ];
    reaches(&[&seen[..], &others].concat(), 2_000, some_case, |case| {
        let case = &case;
        let people = &case.scene.land.characters;
        lay_out(&lib, &case.saves);
        server.lay_out(&case.scene);
        server.knows_everybody_in(&lib);
        server.stocks(&goods, &dir);
        server.knows_kinds(&case.scene);
        server.chances(1);
        let mut ours = Ours::with_goods(&case.scene, &goods);
        ours.knows_everybody(&case.saves);
        ours.chances(1);
        for visit in &case.visits {
            let who = ours.land.characters[visit.who];
            let is_first = is_the_first_hero(&ours.land.world, who, NOW);
            let (theirs, took) = server.asks_for_the_ring(visit);
            let (our, we_took) = ours.asks_for_the_ring(visit);
            assert_eq!((&our, we_took), (&theirs, took), "{visit:?}");
            assert_eq!(ours.stores(), server.stores(), "{visit:?}");
            let [has, theirs] = [ours.powers(), server.powers()].map(|all| compared(case, all));
            assert_eq!(has, theirs, "{visit:?}");
            assert_eq!(ours.land.world.check(), Vec::<String>::new());
            let read = our.iter().filter_map(|event| match event {
                Event::Read(_, text) => Some(String::from_utf8_lossy(text.as_bytes())),
                _ => None,
            });
            let read = read.collect::<String>();
            for (outcome, words) in SEEN {
                cover(read.contains(words), outcome);
            }
            let who = &people[visit.who];
            let refused = visit.command == BOW && read.contains("I am looking for");
            cover(is_first && refused, "the first hero has one");
            let is_whole = read.contains("a rush of power");
            let has_more = has[visit.who][1] == i64::from(MORE);
            cover(is_whole && has_more, "more than they can have");
            cover(took && who.trust > 0, "for a god");
            cover(took && who.shape_of.is_some(), "in another shape");
            let is_ring = visit.emperor.is_none() && visit.command != BOW;
            cover(is_ring && !took, "nothing for the ring");
            cover(
                is_ring && !took && read.contains("disintegrates"),
                "gone, and the rest goes on",
            );
        }
    });
}

/// Where the wraith waits, the room after it, and one more.
const HOME: i64 = 3214;
const ROOMS: usize = 3;
const WRAITH: usize = 4;

/// Of a room.
const SILENCE: i64 = 1 << 10;
const AFF_SILENCE: i64 = 1 << 21;
const MORTALLY_WOUNDED: i64 = 1;
const STUNNED: i64 = 3;
const SITTING: i64 = 6;

/// The wraith has a turn, or somebody does something to a ring in between, or there are other heroes.
#[derive(Clone, Debug)]
enum Step {
    Turn,
    Typed(Visit),
    Known(Vec<Save>),
}

fn some_saves(g: &mut Source) -> Vec<Save> {
    let is_known = |_: &&&str| g.bool_with(0.6);
    let known: Vec<_> = PLAYERS.iter().filter(is_known).copied().collect();
    known.iter().map(|name| some_save(g, name)).collect()
}

#[derive(Clone, Debug)]
struct Hunting {
    saves: Vec<Save>,
    scene: Scene,
    steps: Vec<Step>,
}

impl Hunting {
    fn begins<'a>(
        &'a self,
        server: &mut Server,
        lib: &std::path::Path,
        dir: &std::path::Path,
        goods: &Goods,
    ) -> Ours<'a> {
        lay_out(lib, &self.saves);
        server.lay_out(&self.scene);
        server.knows_everybody_in(lib);
        server.stocks(goods, dir);
        server.knows_kinds(&self.scene);
        server.chances(1);
        let mut ours = Ours::with_goods(&self.scene, goods);
        ours.knows_everybody(&self.saves);
        ours.chances(1);
        ours
    }
}

fn some_hunting(g: &mut Source) -> Hunting {
    let mut characters: Vec<_> = PLAYERS.iter().map(|name| some_player(g, name)).collect();
    let monster = |name: &str, words: &str| Character {
        body: ACT_ISNPC,
        words: words.into(),
        hit_points: Some(5),
        most_hit_points: 5,
        ..somebody(name)
    };
    characters.push(monster("a wolf", "wolf"));
    characters.push(Character {
        affected: some_of(g, &[AFF_SILENCE], 0.1),
        ..monster("the wraith of Sanctuary", "wraith hero hunter")
    });
    for who in &mut characters {
        who.room = Some(g.int(0..ROOMS));
        who.position = *g.weighted(&[(6, STANDING), (1, SITTING), (2, SLEEPING)]);
    }
    let is = [
        (14, (5, STANDING)),
        (2, (5, SITTING)),
        (2, (5, SLEEPING)),
        (2, (5, STUNNED)),
        (1, (0, STUNNED)),
        (1, (-7, MORTALLY_WOUNDED)),
    ];
    let (hit_points, position) = *g.weighted(&is);
    let wraith = &mut characters[WRAITH];
    (wraith.hit_points, wraith.position) = (Some(hit_points), position);
    // Whoever is in another shape has their own body wait there.
    if g.bool_with(0.15) {
        characters[BEN].room = None;
    }
    let mut scene = scene(characters);
    // The wraith is not somebody who reads.
    scene.connections = (0..WRAITH).map(Some).collect();
    scene.land.rooms_before = HOME - 1;
    scene.land.rooms = (0..ROOMS)
        .map(|_| Ground {
            flags: some_of(g, &[GOD_RM, IMMORT_RM, SILENCE], 0.08),
            ..Ground::default()
        })
        .collect();
    let mut items = Vec::new();
    for n in 0..g.int(0..=5) {
        let place = match g.int(0..8) {
            0..2 => Room(g.int(0..ROOMS)),
            2 | 3 if n > 0 => Inside(g.int(0..n)),
            4 => Carried(WRAITH),
            5 if g.bool_with(0.5) => Worn(n % WRAITH, HOLD),
            _ => Carried(g.int(0..WRAITH)),
        };
        items.push(some_thing(g, place));
    }
    let holds = |thing: &Thing| matches!(thing.place, Worn(..));
    if items.iter().filter(|thing| holds(thing)).count() > 1 {
        items.retain(|thing| !holds(thing) && !matches!(thing.place, Inside(..)));
    }
    scene.land.items = items;
    scene.land.ask_monsters();
    let some_step = |g: &mut Source| match g.int(0..20) {
        0 => Step::Known(some_saves(g)),
        1..4 => Step::Typed(some_visit(g, &[0, 1, 2])),
        _ => Step::Turn,
    };
    Hunting {
        saves: some_saves(g),
        steps: (0..14).map(|_| some_step(g)).collect(),
        scene,
    }
}

const HUNTED: [(&str, &str); 11] = [
    ("it leaves", " dematerializes."),
    ("it comes", " materializes in the room."),
    ("it asks", "give me the the ring hero'."),
    ("it asks once more", "give me the the ring hero *NOW*'."),
    ("it pokes", "pokes you in the ribs."),
    ("it pokes painfully", "you in the ribs very painfully."),
    ("a player gives in", "You surrender the"),
    ("somebody is seen to give in", "quickly surrenders the"),
    (
        "it gets a ring out of something",
        "gets the the ring hero from the ",
    ),
    ("it gets a ring off the floor", "gets the the ring hero."),
    ("it destroys a ring", "grimaces happily."),
];

/// Whether the hero has a ring.
fn is_kept(ours: &Ours) -> bool {
    let world = &ours.land.world;
    ours.land.items.iter().any(|item| {
        let is_ring = world.item(*item).is_some_and(|is| is.number().0 == RING);
        let holder = world.holder(*item).filter(|_| is_ring);
        holder.is_some_and(|holder| is_the_first_hero(world, holder, NOW))
    })
}

/// The wraith goes where it goes in the server, says the same, wakes the same people, and has the same rings.
#[test]
fn the_wraith_hunts_for_the_rings_as_in_the_server() {
    let mut server = Server::new(program());
    let [lib, dir] = ["hunted", "hunted-rings"].map(scratch_for_process);
    let goods = goods();
    // Before the first turn nobody has searched yet. Even when the
    // hero holds the only ring, the wraith keeps a record of looking.
    let mut hero = plain_character("ann");
    (hero.logon, hero.god_info[0], hero.points.hero) = (NOW.0 as _, 0, 40);
    let mut scene = scene(vec![
        Character {
            words: "ann".into(),
            ..somebody("ann")
        },
        Character {
            body: ACT_ISNPC,
            words: "wraith hero hunter".into(),
            hit_points: Some(5),
            most_hit_points: 5,
            ..somebody("the wraith of Sanctuary")
        },
    ]);
    scene.connections = vec![Some(0)];
    scene.land.rooms_before = HOME - 1;
    scene.land.items = vec![Thing {
        place: Carried(0),
        of: Some(RING),
        ..thing("ring hero", "the ring hero")
    }];
    scene.land.ask_monsters();
    let first = Hunting {
        saves: vec![hero],
        scene,
        steps: Vec::new(),
    };
    let mut ours = first.begins(&mut server, &lib, &dir, &goods);
    let wraith = ours.land.characters[1];
    let shown = |ours: &Ours| game::monsters::procedures::action_number(&ours.land.world, wraith);
    let ring = game::world::number::ItemNumber(RING);
    assert_eq!(ours.land.world.item_count(ring).unwrap().all(), 1);
    assert!(is_kept(&ours) && !server.remembers(1));
    assert_eq!(shown(&ours), Some(0));
    let idle = server.lets_hunt(1);
    assert_eq!(ours.lets_hunt(1), idle);
    assert!(!idle.1);
    assert!(server.remembers(1) && is_kept(&ours));
    assert_eq!(shown(&ours), None);
    assert_eq!(ours.land.world.search_of(wraith), None);

    let seen = HUNTED.map(|(outcome, _)| outcome);
    let others = [
        "it is at home",
        "it wakes somebody",
        "nothing for it",
        "the hero keeps it",
        "it gets up",
        "the one who has it is the hero now",
        "it gets up from a stun",
        "its wounds hold it down",
        "it seeks a ring that is nowhere",
    ];
    reaches(
        &[&seen[..], &others].concat(),
        2_000,
        some_hunting,
        |case| {
            let case = &case;
            let mut ours = case.begins(&mut server, &lib, &dir, &goods);
            for (n, step) in case.steps.iter().enumerate() {
                let before = ours.whereabouts();
                let wraith = ours.land.characters[WRAITH];
                let sought = ours.land.world.search_of(wraith);
                let (theirs, our) = match step {
                    Step::Known(saves) => {
                        lay_out(&lib, saves);
                        server.knows_everybody_in(&lib);
                        ours.knows_everybody(saves);
                        continue;
                    }
                    Step::Turn => {
                        let turn = (server.lets_hunt(WRAITH), ours.lets_hunt(WRAITH));
                        let shown =
                            game::monsters::procedures::action_number(&ours.land.world, wraith);
                        assert_eq!(shown, (!server.remembers(WRAITH)).then_some(0));
                        turn
                    }
                    // The emperor is not here.
                    Step::Typed(Visit {
                        emperor: Some(_), ..
                    }) => continue,
                    Step::Typed(visit) if before[visit.who][0] < 0 => continue,
                    Step::Typed(visit) => (
                        server.asks_for_the_ring(visit),
                        ours.asks_for_the_ring(visit),
                    ),
                };
                assert_eq!(our, theirs, "{n}: {step:?}");
                assert_eq!(ours.stores(), server.stores(), "{n}: {step:?}");
                let after = ours.whereabouts();
                assert_eq!(after, server.whereabouts(), "{n}: {step:?}");
                assert_eq!(ours.land.world.check(), Vec::<String>::new());
                let read = our.0.iter().filter_map(|event| match event {
                    Event::Read(_, text) => Some(String::from_utf8_lossy(text.as_bytes())),
                    _ => None,
                });
                let read = read.collect::<String>();
                for (outcome, words) in HUNTED {
                    cover(read.contains(words), outcome);
                }
                let is_turn = matches!(step, Step::Turn);
                cover(is_turn && after[WRAITH][0] == 0, "it is at home");
                let woke = (0..WRAITH).any(|who| before[who][1] < after[who][1]);
                cover(is_turn && woke, "it wakes somebody");
                let does_nothing = is_turn && !our.1 && our.0.is_empty();
                cover(does_nothing, "nothing for it");
                let position = |of: &Whereabouts| of[WRAITH][1];
                cover(
                    is_turn && position(&before) < position(&after),
                    "it gets up",
                );
                let was_stunned = is_turn && position(&before) == STUNNED as i32;
                let stands = position(&after) == STANDING as i32;
                cover(was_stunned && stands, "it gets up from a stun");
                let still_lies = is_turn && position(&after) <= STUNNED as i32;
                cover(still_lies, "its wounds hold it down");
                let is_nowhere = |item: &ItemId| {
                    let world = &ours.land.world;
                    let is_ring = world.item(*item).is_some_and(|is| is.number().0 == RING);
                    is_ring && world.room_around(*item).is_none()
                };
                let is_one_nowhere = ours.land.items.iter().any(is_nowhere);
                cover(
                    does_nothing && sought.is_some() && is_one_nowhere,
                    "it seeks a ring that is nowhere",
                );
                let gives_up = sought.is_some() && ours.land.world.search_of(wraith).is_none();
                cover(
                    does_nothing && gives_up && is_kept(&ours),
                    "the one who has it is the hero now",
                );
            }
            cover(is_kept(&ours), "the hero keeps it");
        },
    );

    // The target and item of a silent act still matter to a monster's program.
    let monster = |name| Character {
        body: ACT_ISNPC,
        ..somebody(name)
    };
    let mut here = super::scene(vec![somebody("ann"), monster("wraith"), monster("wolf")]);
    here.connections = vec![Some(0)];
    here.watching = vec![2];
    here.land.rooms_before = HOME - 1;
    here.land.rooms[0].flags = SILENCE;
    here.land.items = vec![Thing {
        of: Some(RING),
        place: Carried(0),
        ..thing("ring hero", "the ring hero")
    }];
    here.land.ask_monsters();
    lay_out(&lib, &[]);
    server.lay_out(&here);
    server.knows_everybody_in(&lib);
    server.stocks(&goods, &dir);
    server.knows_kinds(&here);
    let mut ours = Ours::with_goods(&here, &goods);
    ours.knows_everybody(&[]);
    // It chooses, pokes twice, takes the ring and destroys it.
    assert_eq!(ours.lets_hunt(1), server.lets_hunt(1));
    for (item, target) in [(None, 0), (None, 0), (Some(0), 0), (None, 1)] {
        let theirs = server.lets_hunt(1);
        let saw = theirs.0.iter().find_map(|event| match event {
            Event::Saw(2, seen) => Some((seen.actor, seen.item, &seen.other)),
            _ => None,
        });
        assert_eq!(saw, Some((1, item, &Other::Character(target))));
        assert_eq!(ours.lets_hunt(1), theirs);
    }
}

/// The guard that hears the command is the githezai. The one that answers is the one at this post.
/// The pony and whoever is on it must agree about the rider after every refusal.
pub(crate) fn at_every_post() {
    use game::class::{Class, ClassSet};
    use game::monsters::blockers::POSTS;
    use game::world::number::MonsterNumber;
    let mut server = Server::new(program());
    let mut seen = std::collections::BTreeSet::new();
    for post in POSTS {
        assert!(seen.insert(post.room));
        let gate = Character {
            kind_number: Some(post.monster),
            body: ACT_ISNPC,
            ..somebody("a guard")
        };
        let other = Character {
            kind_number: Some(MonsterNumber(1172)),
            body: ACT_ISNPC,
            ..somebody("a githezai")
        };
        let pony = Character {
            body: ACT_ISNPC,
            ..somebody("a pony")
        };
        let rider = Character {
            level: 10,
            mount: Some(2),
            position: 9,
            ..somebody("Ann")
        };
        let mut here = scene(vec![rider, somebody("Ben"), pony, other, gate]);
        here.land.items.clear();
        here.connections = vec![Some(0), Some(1)];
        here.land.rooms_before = post.room.0 - 1;
        let command = u16::from(post.way.number()) + 1;
        let mut asks = |here: &Scene, who, number| {
            let mut ours = super::looking::both(&mut server, here, 4);
            let theirs = server.may_bar(who, 3, number);
            assert_eq!(ours.may_bar(who, number), theirs, "{post:?}");
            assert_eq!(ours.whereabouts(), server.whereabouts(), "{post:?}");
            assert_eq!(ours.in_the_saddle(), server.in_the_saddle(), "{post:?}");
            assert!(ours.land.world.check().is_empty());
            theirs.1
        };
        let mut barred = false;
        for class in Class::ALL {
            here.land.characters[0].classes = ClassSet::of(class).0.into();
            barred |= asks(&here, 0, command);
        }
        assert!(barred, "{post:?}");
        here.land.characters[0].classes = 0;
        for level in [9, 10, 74, 75] {
            here.land.characters[0].level = level;
            asks(&here, 0, command);
        }
        here.land.characters[0].level = 10;
        assert!(!asks(&here, 0, command % 6 + 1));
        assert!(asks(&here, 0, command));
        // A pony can go. In the very same body a player is refused.
        let mut shape = here.clone();
        shape.land.characters[0].mount = None;
        shape.land.characters[0].position = STANDING;
        assert!(!asks(&shape, 2, command));
        takes_shape(&mut shape.land.characters, 0, 2, None);
        shape.connections = vec![Some(2), Some(1)];
        assert!(asks(&shape, 2, command));
        here.land.characters[0].trust = 9;
        assert!(!asks(&here, 0, command));
        here.land.characters[0].trust = 0;
        here.land.characters[4].affected = AFF_BLIND;
        assert!(!asks(&here, 0, command));
        here.land.characters[4].affected = 0;
        here.land.characters[4].position = SLEEPING;
        assert!(!asks(&here, 0, command));
        here.land.characters[4].position = 7;
        here.land.characters[4].opponent = Some(1);
        assert!(!asks(&here, 0, command));
    }
    assert_eq!(seen.len(), 29);
}

/// The Tormentor stops an ordinary monster, even one whose body a god has borrowed.
/// A player in another shape is still a player.
pub(crate) fn the_tormentor() {
    let god = || Character {
        trust: 9,
        ..somebody("a god")
    };
    let monster = |name| Character {
        body: ACT_ISNPC,
        ..somebody(name)
    };
    let mut people = vec![
        somebody("Ann"),
        god(),
        somebody("Ben"),
        god(),
        monster("a pony"),
        Character {
            body: ACT_ISNPC | ACT_IMMORTAL,
            ..somebody("the wind")
        },
        monster("a cat"),
        Character {
            shape_of: Some(1),
            ..monster("a dog")
        },
        Character {
            position: SLEEPING,
            ..monster("the Tormentor")
        },
    ];
    takes_shape(&mut people, 0, 6, None);
    let mut here = scene(people);
    here.connections = vec![Some(2), Some(3), Some(6), Some(7)];
    let mut server = Server::new(program());
    let ours = super::looking::both(&mut server, &here, 4);
    for who in 2..=8 {
        let takes = game::monsters::torments(&ours.land.world, ours.land.characters[who]);
        for command in [1, 15, 72] {
            assert_eq!(
                takes,
                server.torments(8, who, command),
                "{who} on {command}"
            );
        }
    }
}
