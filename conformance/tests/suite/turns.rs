//! What monsters do by themselves, in `game` and in the server's mobact.c and fight.c, through
//! `drive/monsters.c`. A fight, a flight, a procedure and a program are not what this is about: only
//! that they have their turn, and that whatever comes of it is as in the server for the rest of it.

use conformance::commands::hex;
use conformance::land::{Character, Land, Thing};
use conformance::monsters::{self, Consequence, Deed, Happens, Turns};
use conformance::movement::flag::{ACT_ISNPC, ACT_POLYSELF};
use conformance::places::Place;
use conformance::spock::{agrees, differs};
use conformance::telling::Scene;
use ephyra::Source;
use game::world::flags::{AffectFlags, MonsterFlags, PlayerFlags, RoomFlags};
use game::world::live::Feeling;
use game::world::number::Direction;

use crate::feelings::program;
use crate::hunting::{OPEN, able_to_walk, add, monster, rooms, some_door, some_land, some_way};
use crate::shapes::{takes_shape, waits};
use crate::{cover, reaches, spock_test};

/// Where a weapon is held: `WIELD`.
const WIELDED: usize = 16;

const CLASS_PALADIN: i64 = 16;

/// `ITEM_WEAPON`
const WEAPON: i64 = 5;

/// How monsters are, and how often of a hundred times.
const WAYS: [(MonsterFlags, u32); 11] = [
    (MonsterFlags::SPEC, 25),
    (MonsterFlags::SENTINEL, 35),
    (MonsterFlags::SCAVENGER, 15),
    (MonsterFlags::AGGRESSIVE, 35),
    (MonsterFlags::STAY_ZONE, 40),
    (MonsterFlags::WIMPY, 15),
    (MonsterFlags::ANNOYING, 10),
    (MonsterFlags::META_AGG, 20),
    (MonsterFlags::GUARDIAN, 40),
    (MonsterFlags::LIQUID, 5),
    (MonsterFlags::AFRAID, 5),
];

const RACES: [i16; 6] = [0, 1, 1, 11, 24, 23];

const MONSTERS: [&str; 5] = ["a wolf", "an orc", "a ghost", "a guard", "a rat"];
const PLAYERS: [&str; 3] = ["Ann", "Ben", "Cid"];

#[derive(Clone, Debug)]
struct Story {
    scene: Scene,
    turns: Turns,
    steps: Vec<Happens>,
}

/// Most of them are in the first room, so that they meet.
fn some_room(g: &mut Source, land: &Land) -> usize {
    match g.bool_with(0.7) {
        true => 0,
        false => g.int(0..=land.rooms.len() - 1),
    }
}

fn some_position(g: &mut Source) -> i64 {
    *g.pick(&[8, 8, 8, 8, 8, 8, 6, 5, 4])
}

fn some_monster(g: &mut Source, name: &str, room: usize) -> Character {
    let mut ways = MonsterFlags(ACT_ISNPC.cast_unsigned());
    for (way, percent) in WAYS {
        if g.bool_with(f64::from(percent) / 100.0) {
            ways = ways.with(way);
        }
    }
    let mut vitals = able_to_walk(*g.pick(&RACES)).expect("everybody has a race");
    vitals.hit_points = g.int(3..=10);
    let sounds = [
        format!("You hear {name}.\n\r"),
        // Some files have nothing here, or an empty line.
        match g.int(0..=9) {
            0 | 1 => String::new(),
            2 | 3 => "\n\r".to_owned(),
            _ => format!("{name} is near.\n\r"),
        },
    ];
    // Whoever is charmed by their file obeys nobody, and is not tame.
    let affected = match g.int(0..=19) {
        0 | 1 => AffectFlags::INVISIBLE,
        2 | 3 => AffectFlags::CHARM,
        _ => AffectFlags(0),
    };
    Character {
        body: ways.0.cast_signed(),
        affected: affected.0.cast_signed(),
        alignment: *g.pick(&[1000, 350, 349, 0, 0, -1000]),
        level: g.int(1..=30),
        beat: g.int(0..=199),
        sex: g.int(0..=2),
        position: some_position(g),
        at_rest: *g.pick(&[8, 8, 4]),
        vitals: Some(vitals),
        intelligence: Some(*g.pick(&[-3, 0, 3, 4, 9, 10, 12, 13, 15, 16, 18])),
        sounds: g
            .bool_with(0.4)
            .then(|| sounds.map(|text| text.as_str().into())),
        ..monster(name, room)
    }
}

/// Something that chance alone seldom brings about: who has to be how, and what happens first.
fn some_occasion(g: &mut Source, land: &mut Land) -> Vec<Happens> {
    let occasion = g.int(0..=9);
    let is = &mut land.characters;
    let last = is.len() - 1;
    if occasion < 4 {
        // Those of one kind are all alike, and one of them may change here.
        is.iter_mut().for_each(|one| one.like = None);
    }
    let is_able = |one: &mut Character, way: MonsterFlags| {
        one.room = Some(0);
        one.position = 8;
        one.body |= way.0.cast_signed();
    };
    match occasion {
        // Its leader is attacked by the last one.
        0 | 1 if last > 1 && is[1].is_monster() => {
            is_able(&mut is[1], MonsterFlags::GUARDIAN);
            is[0].room = Some(0);
            is[last].room = Some(0);
            vec![Happens::Charms(1, 0), Happens::Fights(0, Some(last))]
        }
        // A good paladin attacks a good monster.
        2 | 3 if !is[last].is_monster() => {
            is_able(&mut is[0], MonsterFlags::AGGRESSIVE);
            is[0].alignment = 1000;
            is[last].room = Some(0);
            is[last].alignment = 1000;
            is[last].flags = PlayerFlags::AGGR.0.cast_signed();
            is[last].classes = CLASS_PALADIN;
            is[last].affected = 0;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

/// Another one of the same kind.
fn twin(land: &Land, of: usize, name: &str, room: usize) -> Character {
    let is = land.characters[of].clone();
    Character {
        room: Some(room),
        words: name.into(),
        name: name.into(),
        like: Some(is.like.unwrap_or(of)),
        ..is
    }
}

fn some_player(g: &mut Source, name: &str, room: usize) -> Character {
    let mut flags = PlayerFlags(0);
    for (flag, percent) in [(PlayerFlags::NOHASSLE, 0.1), (PlayerFlags::AGGR, 0.25)] {
        if g.bool_with(percent) {
            flags = flags.with(flag);
        }
    }
    let affected = match g.int(0..=9) {
        0 => AffectFlags::SNEAK,
        1 => AffectFlags::INVISIBLE,
        _ => AffectFlags(0),
    };
    let classes = 1 << g.int(0..=10) | i64::from(g.bool_with(0.5)) << g.int(0..=10);
    Character {
        body: 0,
        flags: flags.0.cast_signed(),
        affected: affected.0.cast_signed(),
        classes,
        alignment: *g.pick(&[1000, 350, 0, -1000]),
        position: some_position(g),
        ..monster(name, room)
    }
}

/// Another player, who waits nowhere, and the monster whose shape they have.
fn some_shape(g: &mut Source, land: &mut Land) {
    let own = land.characters.len();
    let (player, shape) = (some_player(g, "Dan", 0), some_monster(g, "a bear", 0));
    land.characters.extend([player, shape]);
    takes_shape(&mut land.characters, own, own + 1, None);
}

fn is_shape(who: &Character) -> bool {
    who.body & ACT_POLYSELF != 0
}

/// Everybody but whoever waits for the way back.
fn those_who_act(land: &Land) -> impl Iterator<Item = usize> {
    (0..land.characters.len()).filter(|who| !waits(&land.characters, *who))
}

/// What may happen to these people, besides turns. Nobody follows somebody who came after them, so
/// there is never a circle.
fn some_change(g: &mut Source, land: &Land) -> Happens {
    let all: Vec<_> = those_who_act(land).collect();
    let (who, other) = (*g.pick(&all), *g.pick(&all));
    let is_itself = |who: &Character| who.is_monster() && !is_shape(who);
    let monsters = all.iter().filter(|who| is_itself(&land.characters[**who]));
    let monsters: Vec<_> = monsters.copied().collect();
    let monster = *g.pick(&monsters);
    let feeling = *g.pick(&Feeling::ALL);
    match g.int(0..=11) {
        0..=2 => Happens::Moves(who, some_room(g, land)),
        3 | 4 => Happens::Feels(monster, feeling, other),
        5 | 6 => Happens::Fights(who, (who != other).then_some(other)),
        7 if other < monster => Happens::Charms(monster, other),
        8 if who != monster => Happens::Hunts(monster, who),
        9 => {
            let (room, go) = some_way(g, land);
            Happens::Shut(room, go, some_door(g))
        }
        10 => Happens::Peace(g.bool_with(0.7)),
        _ => Happens::Fights(who, None),
    }
}

fn some_consequence(g: &mut Source, land: &Land) -> Consequence {
    let all: Vec<_> = those_who_act(land).collect();
    let of = *g.pick(&[
        Deed::Strikes,
        Deed::Flees,
        Deed::Procedure,
        Deed::Programs,
        Deed::Remembers,
        Deed::Arrives,
    ]);
    let by = *g.pick(&all);
    let whoever = if g.bool_with(0.5) { by } else { *g.pick(&all) };
    // Whoever has a shape comes back before they leave, which is another story.
    let is = match g.bool_with(0.5) && !is_shape(&land.characters[whoever]) {
        true => Happens::Leaves(whoever),
        false => some_change(g, land),
    };
    Consequence { of, by, is }
}

fn some_story(g: &mut Source) -> Story {
    let mut land = some_land(g);
    for room in &mut land.rooms {
        for (flag, percent) in [
            (RoomFlags::PEACEFUL, 0.25),
            (RoomFlags::NO_MOB, 0.1),
            (RoomFlags::DARK, 0.1),
        ] {
            if g.bool_with(percent) {
                room.flags |= flag.0;
            }
        }
    }
    let (monsters, players) = (g.int(1..=5), g.int(0..=3));
    for (n, name) in MONSTERS.iter().take(monsters).enumerate() {
        let room = some_room(g, &land);
        let one = match n > 0 && g.bool_with(0.25) {
            true => twin(&land, g.int(0..=n - 1), name, room),
            false => some_monster(g, name, room),
        };
        land.characters.push(one);
    }
    for name in PLAYERS.iter().take(players) {
        let room = some_room(g, &land);
        let one = some_player(g, name, room);
        land.characters.push(one);
    }
    for _ in 0..g.int(0..=2) {
        land.items.push(Thing {
            place: Place::Room(some_room(g, &land)),
            ..Thing::default()
        });
    }
    for who in 0..monsters {
        if g.bool_with(0.4) {
            land.items.push(Thing {
                place: Place::Worn(who, WIELDED),
                kind: WEAPON,
                values: [0, 1, 4, *g.pick(&[1, 2, 3, 10, 11])],
                ..Thing::default()
            });
        }
    }
    let mut steps = some_occasion(g, &mut land);
    if g.bool_with(0.2) {
        some_shape(g, &mut land);
    }
    let is_charmed = matches!(steps.first(), Some(Happens::Charms(1, _)));
    for who in 1..monsters {
        let leader = g.int(0..=who - 1);
        match g.int(0..=9) {
            0..=2 => steps.push(Happens::Charms(who, leader)),
            // It has not been tamed then, and may attack its leader if nothing stops it.
            3 | 4 if who != 1 || !is_charmed => steps.push(Happens::Follows(who, leader)),
            _ => (),
        }
    }
    for _ in 0..g.int(1..=6) {
        steps.push(some_change(g, &land));
    }
    let mut pulse = 10 * g.int::<u16>(0..=29);
    for _ in 0..g.int(3..=12) {
        if g.bool_with(0.3) {
            steps.push(some_change(g, &land));
        }
        steps.push(Happens::Turns(pulse));
        pulse = (pulse + 10) % 300;
    }
    let procedures = (0..monsters).map(|_| g.bool_with(0.7).then(|| g.bool_with(0.4)));
    let turns = Turns {
        procedures: procedures.collect(),
        blows_land: g.bool_with(0.7),
        seed: g.int(0..=u32::MAX),
        consequences: (0..g.int(0..=3))
            .map(|_| some_consequence(g, &land))
            .collect(),
    };
    let players = those_who_act(&land).filter(|who| *who >= monsters);
    let scene = Scene {
        connections: players.map(Some).collect(),
        land,
        ..Scene::default()
    };
    Story {
        scene,
        turns,
        steps,
    }
}

/// What there is to see after this pulse, in which this comes of what they do.
fn pulse(land: Land, before: &[Happens], turns: &Turns) -> Vec<String> {
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let mut server = monsters::Server::new(program());
    server.lay_out(&scene);
    server.prepare(&scene, turns);
    let mut ours = monsters::Ours::new(&scene);
    ours.prepare(turns);
    for step in before.iter().chain(&[Happens::Turns(0)]) {
        server.happens(&scene, *step);
        ours.happens(*step);
    }
    let lines = server.hunters();
    assert_eq!(lines, ours.hunters());
    assert_eq!(server.draw(), ours.draw(), "they draw other random numbers");
    lines
}

/// A monster that hunts a hare in the next room, and is heard now and then.
fn hunter() -> Land {
    let mut land = rooms(2);
    add(&mut land, 0, Direction::North, Some(1), OPEN);
    let sounds = ["You hear a wolf.\n\r", "A wolf is near.\n\r"];
    let wolf = Character {
        sounds: Some(sounds.map(Into::into)),
        ..monster("a wolf", 0)
    };
    land.characters = vec![wolf, monster("a hare", 1)];
    land.characters[1].beat = 1;
    land
}

/// Every way out of each of two rooms leads to the other one. It does not take the same way twice, one
/// time after the other, but the time after that it may.
#[test]
fn a_walk_is_as_in_the_server() {
    let mut land = rooms(2);
    for way in Direction::ALL {
        add(&mut land, 0, way, Some(1), OPEN);
        add(&mut land, 1, way, Some(0), OPEN);
    }
    land.characters = vec![monster("a wolf", 0)];
    let turns = Turns {
        procedures: vec![None],
        ..Turns::default()
    };
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let mut server = monsters::Server::new(program());
    server.lay_out(&scene);
    server.prepare(&scene, &turns);
    let mut ours = monsters::Ours::new(&scene);
    ours.prepare(&turns);
    let (mut before, mut steps) = (Vec::new(), 0);
    for turn in 0..1_000 {
        server.happens(&scene, Happens::Turns(0));
        ours.happens(Happens::Turns(0));
        let after = ours.hunters();
        assert_eq!(server.hunters(), after, "turn {turn}");
        steps += usize::from(before != after);
        before = after;
    }
    assert!(steps > 200, "it went {steps} steps");
}

/// One monster that attacks players, or whoever is not like it, and some players to choose from. It may
/// follow the first of them, and they may all be in an arena.
fn some_choice(g: &mut Source) -> (Scene, Turns, bool) {
    let way = *g.pick(&[MonsterFlags::AGGRESSIVE, MonsterFlags::META_AGG]);
    let mut wolf = Character {
        body: ACT_ISNPC | way.0.cast_signed(),
        level: g.int(1..=30),
        intelligence: Some(g.int(-3..=18)),
        ..monster("a wolf", 0)
    };
    wolf.vitals = able_to_walk(1);
    let mut land = rooms(1);
    if g.bool_with(0.3) {
        land.rooms[0].flags |= RoomFlags::ARENA.0;
    }
    land.characters = vec![wolf];
    for name in PLAYERS {
        land.characters.push(Character {
            flags: 0,
            affected: 0,
            ..some_player(g, name, 0)
        });
    }
    let scene = Scene {
        land,
        ..Scene::default()
    };
    let turns = Turns {
        procedures: vec![None],
        seed: g.int(0..=u32::MAX),
        ..Turns::default()
    };
    (scene, turns, g.bool_with(0.4))
}

/// How much it cares for each class goes by how clever it is, and whoever has less than no
/// intelligence chooses like the cleverest. If it follows a player, it attacks no other player whom
/// they may not attack: that is anybody here, for all are too young, but not in an arena.
#[test]
fn a_monster_picks_whom_it_picks_in_the_server() {
    let mut server = monsters::Server::new(program());
    let outcomes = [
        "the first",
        "the second",
        "the third",
        "nobody, for its leader may not",
        "another player, for its leader may",
    ];
    reaches(&outcomes, 1_000, some_choice, |(scene, turns, follows)| {
        server.lay_out(&scene);
        server.prepare(&scene, &turns);
        let mut ours = monsters::Ours::new(&scene);
        ours.prepare(&turns);
        let follows = follows.then_some(Happens::Follows(0, 1));
        for step in follows.into_iter().chain([Happens::Turns(0)]) {
            server.happens(&scene, step);
            ours.happens(step);
        }
        let lines = ours.hunters();
        assert_eq!(server.hunters(), lines);
        let struck = |n| lines.contains(&format!("struck 0 {n}"));
        for (n, outcome) in outcomes[..3].iter().enumerate() {
            cover(struck(n + 1), *outcome);
        }
        let (land, all) = (&scene.land, 1..=PLAYERS.len());
        let is_arena = land.rooms[0].flags & RoomFlags::ARENA.0 != 0;
        let attacks_players =
            land.characters[0].body & MonsterFlags::AGGRESSIVE.0.cast_signed() != 0;
        if follows.is_some() && attacks_players {
            cover(!is_arena && !all.clone().any(struck), outcomes[3]);
            cover(is_arena && all.clone().any(struck), outcomes[4]);
        }
    });
}

/// Until patch 0236 its programs still ran, and the log had a line about it.
#[test]
fn who_dies_in_its_procedure_does_nothing_more() {
    let mut land = hunter();
    land.characters[0].body |= MonsterFlags::SPEC.0.cast_signed();
    let turns = Turns {
        procedures: vec![Some(false), None],
        consequences: vec![Consequence {
            of: Deed::Procedure,
            by: 0,
            is: Happens::Leaves(0),
        }],
        ..Turns::default()
    };
    let lines = pulse(land, &[], &turns);
    assert!(
        lines.iter().any(|line| line == "procedure 0 -1"),
        "{lines:?}"
    );
}

/// Until patch 0236 it went on to look for a way out, and for somebody who would hear it.
#[test]
fn who_dies_as_it_strikes_does_nothing_more() {
    let turns = Turns {
        procedures: vec![None; 2],
        consequences: vec![Consequence {
            of: Deed::Strikes,
            by: 0,
            is: Happens::Leaves(0),
        }],
        ..Turns::default()
    };
    let before = [Happens::Feels(0, Feeling::Hate, 1), Happens::Hunts(0, 1)];
    let lines = pulse(hunter(), &before, &turns);
    assert!(lines.iter().any(|line| line == "struck 0 1"), "{lines:?}");
}

/// Both are nowhere then, which is no room to meet in.
#[test]
fn who_dies_as_it_arrives_strikes_nobody() {
    let leaves = |who| Consequence {
        of: Deed::Arrives,
        by: 0,
        is: Happens::Leaves(who),
    };
    let turns = Turns {
        procedures: vec![None; 2],
        consequences: vec![leaves(1), leaves(0)],
        ..Turns::default()
    };
    let mut land = hunter();
    // The server knows a player by name, even one who has left.
    land.characters[1].body = 0;
    land.characters[1].classes = 1;
    let before = [Happens::Feels(0, Feeling::Hate, 1), Happens::Hunts(0, 1)];
    let lines = pulse(land, &before, &turns);
    assert!(!lines.iter().any(|line| line.contains(" in ")), "{lines:?}");
}

/// `ACT_HATEFUL` goes with the last one whom it hates.
#[test]
fn whoever_is_charmed_no_longer_hates_their_leader() {
    let hates = Happens::Feels(0, Feeling::Hate, 1);
    let is_hateful = |before: &[Happens]| {
        let turns = Turns {
            procedures: vec![None; 2],
            ..Turns::default()
        };
        let lines = pulse(hunter(), before, &turns);
        let line = lines.iter().find(|line| line.starts_with("0 is ")).unwrap();
        let mut words = line.split(' ').skip_while(|word| *word != "ways");
        let ways = MonsterFlags(words.nth(1).unwrap().parse().unwrap());
        ways.has(MonsterFlags::HATEFUL)
    };
    assert!(is_hateful(&[hates]));
    assert!(!is_hateful(&[hates, Happens::Charms(0, 1)]));
}

/// Whether one of these texts has these words.
fn has_read(lines: &[String], words: &str) -> bool {
    let words = hex(words.as_bytes());
    lines
        .iter()
        .any(|line| line.starts_with("read") && line.contains(&words))
}

const TURNS: [&str; 17] = [
    "a procedure is all that it does",
    "a procedure leaves the rest to it",
    "there is no such procedure",
    "it helps a friend",
    "it wanders",
    "it opens a door",
    "it flees",
    "it strikes whom it hates",
    "it strikes from behind",
    "it attacks somebody",
    "a player attacks it",
    "a good one is good no more",
    "it growls in a peaceful room",
    "it guards its leader",
    "it is heard",
    "it is gone in the middle of its turn",
    "somebody in a shape is there",
];

#[test]
fn both_have_turns_as_the_model_does() {
    spock_test("spec/monsters.spock")
        .driver("monsters-driver", env!("CARGO_BIN_EXE_monsters-driver"))
        .env("MONSTERS", program())
        .gives(&[
            agrees("monsters_cpp"),
            agrees("monsters_rust"),
            differs("monsters_step_twice", "Walk::pulse", &["again"]),
        ]);
}

#[test]
fn a_monster_has_the_same_turn_as_in_the_server() {
    let mut server = monsters::Server::new(program());
    reaches(&TURNS, 1_000, some_story, |story| {
        server.lay_out(&story.scene);
        server.prepare(&story.scene, &story.turns);
        let mut ours = monsters::Ours::new(&story.scene);
        ours.prepare(&story.turns);
        let mut before = Vec::new();
        for step in &story.steps {
            if !step.people().iter().all(|who| ours.is_there(*who)) {
                continue;
            }
            server.happens(&story.scene, *step);
            ours.happens(*step);
            let after = ours.hunters();
            let when = || format!("{step:?} of {:?} with {:?}", story.steps, story.turns);
            assert_eq!(server.hunters(), after, "{}", when());
            assert_eq!(server.draw(), ours.draw(), "{}", when());
            server.over();
            if let Happens::Turns(_) = step {
                count(&before, &after);
            }
            before = after;
        }
    });
}

/// The most that there are in a story.
const PEOPLE: usize = MONSTERS.len() + PLAYERS.len() + 2;

/// What there was to see in a pulse.
fn count(before: &[String], after: &[String]) {
    let deeds = |what: &str| -> Vec<usize> {
        let deeds = after
            .iter()
            .filter_map(|line| line.strip_prefix(what)?.split(' ').nth(1));
        deeds.map(|who| who.parse().unwrap()).collect()
    };
    let [procedures, programs] = [deeds("procedure"), deeds("programs")];
    let goes_on = |who: &usize| programs.contains(who);
    cover(procedures.iter().any(|who| !goes_on(who)), TURNS[0]);
    cover(procedures.iter().any(goes_on), TURNS[1]);
    cover(after.iter().any(|line| line.starts_with("log")), TURNS[2]);
    let place = |lines: &[String], who: usize| {
        let start = format!("{who} in ");
        let line = lines.iter().find_map(|line| line.strip_prefix(&start))?;
        Some((
            line.split(' ').next()?.to_string(),
            line.contains(" hunts "),
        ))
    };
    let is = |lines: &[String], who: usize, what: &str| -> Option<i64> {
        let start = format!("{who} is ");
        let line = lines.iter().find_map(|line| line.strip_prefix(&start))?;
        let mut words = line.split(' ').skip_while(|word| *word != what);
        words.nth(1)?.parse().ok()
    };
    let struck = deeds("struck");
    let helps = |who: &usize| {
        let whom = after
            .iter()
            .find_map(|line| line.strip_prefix(&format!("struck {who} ")));
        let whom: Option<i64> = whom.and_then(|whom| whom.parse().ok());
        (0..PEOPLE)
            .any(|friend| friend != *who && whom.is_some() && is(before, friend, "fights") == whom)
    };
    cover(struck.iter().any(helps), TURNS[3]);
    let quiet = ["struck", "stabbed", "fled"]
        .iter()
        .all(|what| deeds(what).is_empty());
    let wanders = |who: &usize| {
        let (Some(from), Some(to)) = (place(before, *who), place(after, *who)) else {
            return false;
        };
        from.0 != to.0 && !from.1
    };
    cover(quiet && programs.iter().any(wanders), TURNS[4]);
    let doors = |lines: &[String]| -> Vec<String> {
        lines
            .iter()
            .filter(|line| line.starts_with("door"))
            .cloned()
            .collect()
    };
    cover(doors(before) != doors(after), TURNS[5]);
    cover(!deeds("fled").is_empty(), TURNS[6]);
    let hates = has_read(after, "s with rage...") || has_read(after, "growls ferociously at");
    cover(hates, TURNS[7]);
    cover(!deeds("stabbed").is_empty(), TURNS[8]);
    cover(
        !struck.is_empty() && !hates && !struck.iter().any(helps),
        TURNS[9],
    );
    cover(has_read(after, "rage and heroicly attack"), TURNS[10]);
    let turns = |who: usize| is(before, who, "alignment") != is(after, who, "alignment");
    cover(
        (0..PEOPLE).any(|who| place(after, who).is_some() && turns(who)),
        TURNS[11],
    );
    cover(has_read(after, "growls impotently"), TURNS[12]);
    let guards = has_read(after, "I must protect my master!") || has_read(after, "growls angrily!");
    cover(guards, TURNS[13]);
    let heard = ["You hear ", " is near.", "snores loudly", "loud snore"];
    cover(heard.iter().any(|text| has_read(after, text)), TURNS[14]);
    let is_gone = |who: &usize| place(before, *who).is_some() && place(after, *who).is_none();
    cover(programs.iter().chain(&procedures).any(is_gone), TURNS[15]);
    let has_a_shape = |who: usize| {
        let ways = is(before, who, "ways").unwrap_or(0);
        ways & ACT_POLYSELF != 0
    };
    cover((0..PEOPLE).any(has_a_shape), TURNS[16]);
}
