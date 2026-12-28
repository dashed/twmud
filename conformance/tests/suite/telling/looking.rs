//! What people see: `game::looking` must show what the server's own act.info.c shows whoever looks
//! around, at somebody, at something or into it.

use conformance::land::Exit;
use conformance::movement::flag::{
    ACT_SHIFTER, AFF_CHARM, AFF_FLYING, CLASS_PALADIN, EX_CLOSED, EX_ISDOOR, EX_SECRET,
};
use conformance::places::{CONTINUAL_DARK, CONTINUAL_LIGHT, FLAGS};
use conformance::telling::{Does, PLR_AFK, PLR_AUTOEXIT, PLR_BRIEF, PLR_CONTINUOUS, seeded};
use game::commands::Command;
use game::effects::lasting::Hands;
use game::skills::Skill;
use game::slot::Slot;
use game::world::code::{Code, ItemKind};
use game::world::flags::{AffectFlags, ItemFlags, MonsterFlags, MoreAffectFlags, RoomFlags};
use game::world::number::Direction;
use game::world::template::Extra;

use super::*;

pub(super) fn both<'a>(server: &mut Server, scene: &'a Scene, seed: u32) -> Ours<'a> {
    server.lay_out(scene);
    server.seed(seed);
    let mut ours = Ours::new(scene);
    ours.random = seeded(seed);
    ours
}

pub(super) fn does(who: usize, command: &str, argument: &str) -> Say {
    let named = |is: &Command| is.name() == command;
    Say::Do(Does {
        who,
        command: Command::all().find(named).expect("a command"),
        argument: argument.into(),
    })
}

/// What both show, which has to be the same bytes for everybody. In how many pieces they come nobody
/// notices.
pub(super) fn shown(server: &mut Server, ours: &mut Ours, say: &Say) -> Vec<Event> {
    let [theirs, our] = [server.say(say), ours.say(say)].map(in_one);
    assert_eq!(our, theirs, "{say:?} {:#?}", ours.land.land);
    our
}

pub(super) fn in_one(events: Vec<Event>) -> Vec<Event> {
    let mut all: Vec<Event> = Vec::new();
    for event in events {
        match (all.last_mut(), event) {
            (Some(Event::Read(who, text)), Event::Read(reader, more)) if *who == reader => {
                *text = [text.as_bytes(), more.as_bytes()].concat().into();
            }
            (_, event) => all.push(event),
        }
    }
    all
}

/// Two rooms, with a way north from the first to the second.
fn two_rooms(characters: Vec<Character>) -> Scene {
    let mut scene = scene(characters);
    scene.land.items.clear();
    let north = Exit {
        to: 2,
        ..Exit::default()
    };
    scene.land.rooms = vec![
        Room {
            name: "The stable".into(),
            exits: vec![(Direction::North, north)],
            ..Room::default()
        },
        Room {
            name: "The yard".into(),
            ..Room::default()
        },
    ];
    scene
}

/// The server had such a rider type `look` in the other room, and a rider who types something in
/// another room than their mount falls off.
#[test]
fn who_looks_into_the_next_room_stays_on_their_mount() {
    let mut server = Server::new(program());
    let mut scene = two_rooms(vec![
        Character {
            affected: AffectFlags::SCRYING.0.cast_signed(),
            mount: Some(1),
            position: 9,
            ..somebody("Alia")
        },
        Character {
            words: "horse".into(),
            body: ACT_ISNPC,
            ..somebody("a small horse")
        },
    ]);
    scene.connections = vec![Some(0)];
    let mut ours = both(&mut server, &scene, 1);
    let look = |argument| does(0, "look", argument);
    let there = shown(&mut server, &mut ours, &look(" north"));
    let text = "You see nothing special.\n\rYou look northwards.\n\rThe yard\n\r";
    assert_eq!(there, [Event::Read(0, text.into())]);
    let mount = shown(&mut server, &mut ours, &look(" horse"));
    let Event::Read(_, text) = &mount[0] else {
        panic!("{mount:?}");
    };
    let text = String::from_utf8_lossy(text.as_bytes()).into_owned();
    assert!(text.contains("is ridden by Alia."), "{text}");
}

/// Light that met darkness in the other room ended, although nobody came there, and whoever had
/// looked was the last who had come to their own.
#[test]
fn whoever_only_looks_changes_nothing() {
    let sees = AffectFlags::SCRYING.0.cast_signed();
    let mut scene = two_rooms(vec![
        Character {
            affected: sees,
            ..somebody("Alia")
        },
        Character {
            room: Some(1),
            ..somebody("Borin")
        },
        somebody("Cara"),
        somebody("Dara"),
    ]);
    let ring = |who, gives| Thing {
        place: Place::Worn(who, 1),
        effects: vec![(FLAGS, gives)],
        ..thing("ring", "a ring")
    };
    scene.land.items = vec![ring(0, CONTINUAL_LIGHT), ring(1, CONTINUAL_DARK)];
    let mut server = Server::new(program());
    let mut ours = both(&mut server, &scene, 1);
    let before = server.magic();
    assert_eq!(before.0, [sees | CONTINUAL_LIGHT, CONTINUAL_DARK, 0, 0]);
    let around = does(3, "look", "");
    let people = shown(&mut server, &mut ours, &around);

    let events = shown(&mut server, &mut ours, &does(0, "look", " north"));
    let text = "You see nothing special.\n\rYou look northwards.\n\rThe yard\n\r\
        Borin  is standing here.\n\r";
    assert_eq!(events, [Event::Read(0, text.into())]);
    assert_eq!(server.magic(), before);
    assert_eq!(ours.magic(), before);
    assert_eq!(shown(&mut server, &mut ours, &around), people);
}

/// By the light of the other room and not by that of their own. Whoever has true sight sees a room
/// that is always dark, but not what lies in it at night.
#[test]
fn who_looks_into_a_dark_room_sees_nothing_lie_there() {
    let looker = Character {
        affected: (AffectFlags::SCRYING.0 | AffectFlags::TRUE_SIGHT.0).cast_signed(),
        ..somebody("Alia")
    };
    let mut scene = two_rooms(vec![looker]);
    scene.land.items = vec![Thing {
        place: Place::Room(1),
        description: "A bowl lies here.".into(),
        ..thing("bowl", "a bowl")
    }];
    let bowl = "A bowl lies here.";
    assert!(read(&scene, "look", " north").contains(bowl));
    scene.land.rooms[1].flags = DARK;
    scene.land.rooms[1].night = true;
    let text = read(&scene, "look", " north");
    assert!(text.contains("The yard") && !text.contains(bowl), "{text}");
}

/// What belongs there is back before they see the room. No god wakes a zone.
#[test]
fn a_zone_wakes_when_a_mortal_looks_into_it() {
    let looker = |trust| Character {
        affected: AffectFlags::SCRYING.0.cast_signed(),
        trust,
        ..somebody("Alia")
    };
    let mut scene = two_rooms(vec![looker(5), looker(0)]);
    for room in &mut scene.land.rooms {
        room.is_swept = true;
    }
    let mut server = Server::new(program());
    let mut ours = both(&mut server, &scene, 1);
    let mut woken = |who, side| -> Vec<Event> {
        let events = shown(&mut server, &mut ours, &does(who, "look", side)).into_iter();
        events
            .skip_while(|event| !matches!(event, Event::Wakes(_)))
            .collect()
    };
    assert_eq!(woken(0, " north"), []);
    assert_eq!(woken(1, ""), []);
    let events = woken(1, " north");
    assert_eq!(events[0], Event::Wakes(scene.land.rooms[1].zone(1)));
    assert!(text_for(1, &events).starts_with("The yard"), "{events:?}");
    assert_eq!(woken(1, " north"), []);
}

/// What the first one reads of it, in both.
fn read(scene: &Scene, command: &str, argument: &str) -> String {
    let mut server = Server::new(program());
    let mut ours = both(&mut server, scene, 1);
    text_for(
        0,
        &shown(&mut server, &mut ours, &does(0, command, argument)),
    )
}

pub(super) fn text_for(reader: usize, events: &[Event]) -> String {
    let text = |event: &Event| match event {
        Event::Read(who, text) if *who == reader => {
            String::from_utf8_lossy(text.as_bytes()).into_owned()
        }
        _ => String::new(),
    };
    events.iter().map(text).collect()
}

/// They are there and back again, and neither people nor programs are to know of it. Whoever rides
/// sees the same as whoever stands.
#[test]
fn who_looks_into_a_room_does_not_arrive_there() {
    let pony = |room| Character {
        room: Some(room),
        body: ACT_ISNPC,
        long: "A pony stands here.\n\r".into(),
        at_rest: STANDING,
        ..somebody("a pony")
    };
    let sees = |name, room, mount: Option<usize>| Character {
        room: Some(room),
        affected: AffectFlags::SCRYING.0.cast_signed(),
        mount,
        position: if mount.is_some() { 9 } else { STANDING },
        ..somebody(name)
    };
    let mut scene = two_rooms(vec![
        sees("Alia", 0, Some(1)),
        pony(0),
        sees("Borin", 0, None),
        sees("Cara", 1, Some(4)),
        pony(1),
    ]);
    scene.connections = [0, 2, 3].map(Some).into();
    let mut server = Server::new(program());
    let ways = "You see nothing special.\n\rYou look northwards.\n\r";
    let yard = "The yard\n\rCara  is here, riding a pony.\n\r";
    let dark = "It is very dark in here...\n\r";
    for (flags, there) in [(0, yard), (DARK, dark)] {
        scene.land.rooms[1].flags = flags;
        let mut ours = both(&mut server, &scene, 1);
        for who in [0, 2] {
            let events = shown(&mut server, &mut ours, &does(who, "look", " north"));
            let all = format!("{ways}{there}");
            assert_eq!(events, [Event::Read(who, all.as_str().into())]);
        }
    }
}

/// The server wrote the next mark over this one.
#[test]
fn a_monster_that_is_described_can_be_invisible_and_hidden() {
    let ghost = |affected| Character {
        body: ACT_ISNPC,
        long: "A ghost floats here.\n\r".into(),
        at_rest: STANDING,
        affected,
        ..somebody("a ghost")
    };
    let mut scene = two_rooms(vec![
        Character {
            affected: AFF_DETECT_INVISIBLE | AFF_TRUE_SIGHT,
            ..somebody("Alia")
        },
        ghost(AFF_INVISIBLE),
    ]);
    scene.connections = vec![Some(0)];
    let sees = "The stable\n\r(invisible) A ghost floats here.\n\r";
    assert_eq!(read(&scene, "look", ""), sees);
    // Only gods see who hides.
    scene.land.characters[0].trust = 10;
    scene.land.characters[1] = ghost(AFF_INVISIBLE | AFF_HIDE);
    let sees = "The stable [1] NONE\n\rSector Type: Inside\n\r\
                (invisible) (hidden) A ghost floats here.\n\r";
    assert_eq!(read(&scene, "look", ""), sees);
}

/// The server took anything with a fourth value for a trap, but only behind the fiftieth kind.
#[test]
fn a_weapon_is_no_trap_however_much_lies_there() {
    let mut scene = two_rooms(vec![somebody("Alia")]);
    let sword = |n: usize| Thing {
        place: Place::Room(0),
        kind: ItemKind::Weapon.number().into(),
        values: [0, 0, 0, 2],
        description: format!("Sword {n} lies here.").as_str().into(),
        ..thing("sword", "a sword")
    };
    scene.land.items = (0..52).map(sword).collect();
    let sees = read(&scene, "look", "");
    assert_eq!(sees.matches("lies here").count(), 52, "{sees}");
}

/// Three rooms of the game have such a sector, and the server read behind the end of its table.
#[test]
fn a_god_may_look_around_in_a_room_of_no_known_sector() {
    for sector in [-1, 34] {
        let mut scene = two_rooms(vec![Character {
            trust: 10,
            ..somebody("Alia")
        }]);
        scene.land.rooms[0].sector = sector;
        let sees = "The stable [1] NONE\n\rSector Type: UNDEFINED\n\r";
        assert_eq!(read(&scene, "look", ""), sees);
    }
}

/// The cost of a step is in such a table, too. It is for `game::movement` to be compared, and here
/// only for the server not to look for it elsewhere.
#[test]
fn one_can_leave_a_room_of_no_known_sector() {
    let mut server = careful();
    let mut scene = two_rooms(vec![somebody("Alia")]);
    let mut step = |from, to| {
        scene.land.rooms[0].sector = from;
        scene.land.rooms[1].sector = to;
        server.lay_out(&scene);
        text_for(0, &server.say(&does(0, "north", "")))
    };
    let inside = step(0, 0);
    assert!(!inside.is_empty());
    for (from, to) in [(-1, 0), (34, 0), (0, -1), (0, 34)] {
        assert_eq!(step(from, to), inside);
    }
}

/// Only builders can make these.
#[test]
fn a_bottle_may_hold_what_nobody_knows() {
    let bottle = |values| {
        let mut scene = two_rooms(vec![somebody("Alia")]);
        scene.land.items = vec![Thing {
            place: Place::Carried(0),
            kind: ItemKind::DrinkContainer.number().into(),
            values,
            ..thing("bottle", "a bottle")
        }];
        read(&scene, "look", " in bottle")
    };
    assert_eq!(bottle([0, 3, 0, 0]), "It's full of a clear liquid.\n\r");
    assert_eq!(bottle([2, 90, 0, 0]), "It's full of a clear liquid.\n\r");
    assert_eq!(
        bottle([3, 1, 16, 0]),
        "It's about half full of a clear liquid.\n\r"
    );
    assert_eq!(
        bottle([3, 1, -1, 0]),
        "It's about half full of a clear liquid.\n\r"
    );
}

/// The server, which ends here if it uses memory that is not its own.
pub(super) fn careful() -> Server {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    Server::new(PROGRAM.get_or_init(|| driver("telling", Build::Sanitize)))
}

/// It is water, whatever one does with it. The commands are not in Rust yet.
#[test]
fn one_can_drink_what_nobody_knows() {
    let mut server = careful();
    let holds = |liquid, words: &str, left| Thing {
        place: Place::Carried(0),
        kind: ItemKind::DrinkContainer.number().into(),
        values: [30, left, liquid, 0],
        ..thing(words, words)
    };
    let mut scene = two_rooms(vec![somebody("Alia")]);
    for liquid in [-1, 16, 90_000] {
        for (command, argument, says) in [
            ("drink", " bottle", "You drink the water.\n\r"),
            ("sip", " bottle", "It tastes like water.\n\r"),
            ("pour", " bottle cup", "You pour the water into the cup."),
        ] {
            scene.land.items = vec![holds(liquid, "bottle", 9), holds(0, "cup", 0)];
            server.lay_out(&scene);
            let events = server.say(&does(0, command, argument));
            let read = text_for(0, &events);
            assert!(read.starts_with(says), "{command} {liquid}: {read}");
        }
    }
}

/// The server kept only where in the room the next page begins.
#[test]
fn a_god_may_change_a_room_while_somebody_reads() {
    let mut scene = two_rooms(vec![somebody("Alia"), somebody("Zeus")]);
    scene.land.characters[1].groups = 1 << game::commands::Group::Redit as u8;
    let line = "Here is written what happened.\n\r";
    scene.land.rooms[0].extras = vec![Extra {
        keywords: "wall".into(),
        description: line.repeat(30).as_str().into(),
    }];
    let mut server = careful();
    server.lay_out(&scene);
    let mut events = server.say(&does(0, "look", " at wall"));
    // They get an editor for the text, and the old one is gone.
    let edit = server.say(&does(1, "edit", " extra wall"));
    assert_eq!(text_for(1, &edit), "Modifying description.\n\r");
    events.extend(server.next_page(0));
    let read = text_for(0, &events);
    assert_eq!(read.matches("what happened").count(), 30, "{read}");
}

/// Only builders can give these to several monsters.
#[test]
fn monsters_alike_may_have_an_empty_description() {
    let nobody = |like| Character {
        body: ACT_ISNPC,
        at_rest: STANDING,
        like,
        ..somebody("nobody")
    };
    let mut scene = two_rooms(vec![somebody("Alia"), nobody(None), nobody(Some(1))]);
    scene.connections = vec![Some(0)];
    let sees = "The stable\n\r [2]\n\r";
    let mut server = careful();
    server.lay_out(&scene);
    assert_eq!(text_for(0, &server.say(&does(0, "look", ""))), sees);
    assert_eq!(read(&scene, "look", ""), sees);
}

/// The server left out the first three bytes of all that is typed, and not of the words.
#[test]
fn spaces_in_front_of_at_and_in_mean_nothing() {
    let mut scene = two_rooms(vec![somebody("Alia")]);
    scene.land.rooms[0].extras = vec![Extra {
        keywords: "sign".into(),
        description: "It says: no horses.\n\r".into(),
    }];
    for argument in [" at sign", "   at   sign"] {
        assert_eq!(read(&scene, "look", argument), "It says: no horses.\n\r");
    }
    assert_eq!(
        read(&scene, "look", "   in  sign"),
        "You do not see that item here.\n\r"
    );
}

// ---- Generated scenes ----------------------------------------------------------------------

/// Flags of `game`, as a land has them.
fn affected(flags: &[AffectFlags]) -> Vec<i64> {
    flags.iter().map(|flag| flag.0.cast_signed()).collect()
}

const PEOPLE: [(&str, &str); 7] = [
    ("alia", "Alia"),
    ("borin", "Borin Oakenshield"),
    ("horse", "a small horse"),
    ("guard", "the city guard"),
    ("zed", "$CRZed$CN"),
    ("oscar", "O$$car"),
    ("lady lake", "the lady of the lake"),
];

const THINGS: [(&str, &str); 8] = [
    ("sword long", "a long sword"),
    ("bag", "a $Cobag$CN"),
    ("chest donate weapon", "a chest"),
    ("bottle", "a bottle"),
    ("paper", "a piece of paper"),
    ("lamp", "a lamp"),
    ("plate", "a breast plate"),
    ("trap bear", "a bear trap"),
];

/// What only a description knows of, and a name that is also a thing's.
const WORDS: [&str; 4] = ["sign", "engraving", "bag", "wall east"];

/// Any text that somebody reads, also one of several pages.
fn some_text(g: &mut Source) -> Text {
    match g.int(0..=9) {
        0 => Text::default(),
        1..=5 => "It is $CGgreen$CN.\n\r".into(),
        6..=8 => "Two lines,\n\rand no end".into(),
        _ => "A long line of a long text.\n\r"
            .repeat(g.int(20..=50))
            .as_str()
            .into(),
    }
}

fn some_extras(g: &mut Source, likely: f64) -> Vec<Extra> {
    let count = if g.bool_with(likely) { g.int(1..=2) } else { 0 };
    let extra = |g: &mut Source| Extra {
        keywords: (*g.pick(&WORDS)).into(),
        description: some_text(g),
    };
    (0..count).map(|_| extra(g)).collect()
}

fn some_exit(g: &mut Source, rooms: usize) -> Exit {
    Exit {
        to: match g.int(0..=12) {
            0 => -1,
            1 => 0,
            2..=3 => 999,
            _ => g.int(1..=rooms as i64),
        },
        flags: *g.pick(&[
            0,
            0,
            EX_ISDOOR,
            EX_ISDOOR | EX_CLOSED,
            EX_ISDOOR | EX_CLOSED,
            EX_ISDOOR | EX_CLOSED | EX_SECRET,
            EX_CLOSED,
        ]),
        keyword: (*g.pick(&["", "door oak", "gate", "secret panel"])).into(),
        description: (*g.pick(&["", "A road.\n\r"])).into(),
    }
}

fn some_room(g: &mut Source, rooms: usize) -> Room {
    let there = Direction::ALL.into_iter().filter(|_| g.bool_with(0.5));
    let there: Vec<_> = there.collect();
    Room {
        flags: some_of(g, &[DARK, INDOORS], 0.12)
            | some_of(g, &[RoomFlags::GOD_RM.0], 0.2)
            | if g.bool_with(0.1) { 1 << 40 } else { 0 },
        night: g.bool_with(0.12),
        name: (*g.pick(&["A road", "The $CRred$CN room"])).into(),
        description: some_text(g),
        sector: *g.pick(&[-1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 34]),
        exits: there
            .into_iter()
            .map(|side| (side, some_exit(g, rooms)))
            .collect(),
        extras: some_extras(g, 0.4),
        zone: 0,
        is_swept: g.bool_with(0.9),
    }
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let looks = n == 0;
    let monster = n >= PEOPLE.len() || g.bool_with(if looks { 0.1 } else { 0.6 });
    let god = !monster && g.bool_with(if looks { 0.25 } else { 0.1 });
    let (words, name) = PEOPLE[if monster { g.int(2..=3) } else { n }];
    let hit_points = match g.bool_with(if looks { 0.08 } else { 0.27 }) {
        true => *g.pick(&[-1, -4, -8]),
        false => *g.pick(&[1, 20, 30, 45, 60, 80, 100, 104]),
    };
    let position = match hit_points {
        // What one lies in with so few: rules::position.
        -8 => 1,
        -4 => 2,
        -1 => 3,
        _ if g.bool_with(if looks { 0.8 } else { 0.5 }) => STANDING,
        // Who fights or rides.
        _ if g.bool_with(0.5) => *g.pick(&[7, 9]),
        _ => g.int(if looks { 3 } else { 0 }..=9),
    };
    let most = [0, 100, 100, 100, 100][g.int(0..=4)];
    let glows = [
        AffectFlags::SANCTUARY,
        AffectFlags::FIRESHIELD,
        AffectFlags::ILLUSION,
        AffectFlags::MEDITATE,
    ];
    let senses = [AffectFlags::SENSE_AURA, AffectFlags::SENSE_LIFE];
    let shields = [
        MoreAffectFlags::ELECSHIELD,
        MoreAffectFlags::ACIDSHIELD,
        MoreAffectFlags::COLDSHIELD,
        MoreAffectFlags::POISONSHIELD,
        MoreAffectFlags::ENERGYSHIELD,
        MoreAffectFlags::MANASHIELD,
        MoreAffectFlags::MOVESHIELD,
        MoreAffectFlags::VAMPSHIELD,
        MoreAffectFlags::TOLERANCE,
        MoreAffectFlags::HASTE,
    ];
    let shields = shields.map(|flag| flag.0.cast_signed());
    let monsters = [ACT_IMMORTAL, MonsterFlags::IT.0 as i64];
    let skills = [
        Skill::Form,
        Skill::Plate,
        Skill::Wings,
        Skill::Gills,
        Skill::FireShield,
    ];
    let under = skills.into_iter().filter(|_| g.bool_with(0.08));
    let under = under.map(|skill| skill.number() as i16).collect();
    Character {
        room: Some(if looks || g.bool_with(0.8) {
            0
        } else {
            g.int(0..=rooms - 1)
        }),
        words: words.into(),
        name: name.into(),
        body: match monster {
            true => ACT_ISNPC | some_of(g, &monsters, 0.08),
            false => some_of(g, &[ACT_SHIFTER], 0.1),
        },
        flags: some_of(g, &[PLR_COLOR, PLR_CONTINUOUS, PLR_AUTOEXIT], 0.4)
            | some_of(g, &[PLR_MASK, PLR_BRIEF], 0.1)
            // Whoever types something is back.
            | some_of(g, &[PLR_AFK], if looks { 0.0 } else { 0.1 }),
        affected: some_of(g, &[AFF_BLIND, AFF_GREAT_SIGHT], 0.04)
            | some_of(g, &[AFF_TRUE_SIGHT, AFF_INFRAVISION, AFF_CHARM], 0.08)
            | some_of(g, &[AFF_INVISIBLE, AFF_DETECT_INVISIBLE, AFF_HIDE], 0.15)
            | some_of(g, &affected(&glows), 0.1)
            | some_of(g, &affected(&senses), if looks { 0.3 } else { 0.0 })
            | some_of(g, &affected(&[AffectFlags::SCRYING]), 0.4)
            | some_of(g, &[CONTINUAL_LIGHT, CONTINUAL_DARK], 0.12)
            | some_of(g, &[AFF_FLYING], 0.1),
        trust: if god { g.int(1..=10) } else { 0 },
        all_seeing: g.bool_with(0.02),
        invisible: if g.bool_with(0.05) { g.int(1..=10) } else { 0 },
        sees: if god { g.int(0..=10) } else { 0 },
        classes: *g.pick(&[0, 0, CLASS_THIEF, CLASS_PALADIN]),
        level: *g.pick(&[1, 40, 71, 125]),
        position,
        sex: g.int(0..=2),
        long: if monster {
            (*g.pick(&["It stands here.\n\r", "It is $CRred$CN. \n\r", ""])).into()
        } else {
            Text::default()
        },
        description: some_text(g),
        title: if monster { "" } else { "the $CGgreat$CN" }.into(),
        at_rest: *g.pick(&[position, position, STANDING]),
        alignment: *g.pick(&[0, 0, 349, 350, -349, -350, 1000, -1000]),
        hit_points: Some(hit_points),
        most_hit_points: most,
        more: some_of(g, &shields, 0.06),
        under,
        hands: *g.pick(&[
            None,
            Some(Hands::Blades),
            Some(Hands::Lances),
            Some(Hands::Claws),
        ]),
        search: *g.pick(&[0, 0, 60, 100]),
        ..Character::default()
    }
    .possible()
}

/// Now and then a monster is one of several of its kind, and most of those look the same.
fn some_company(g: &mut Source, characters: &mut [Character]) {
    let is_monster = |who: &Character| who.body & ACT_ISNPC != 0;
    for n in 2..characters.len() {
        let other = g.int(1..=n - 1);
        if !is_monster(&characters[n]) || !is_monster(&characters[other]) || g.bool_with(0.5) {
            continue;
        }
        let first = &characters[other];
        let mut one = Character {
            like: first.like.or(Some(other)),
            room: characters[n].room,
            ..first.clone()
        };
        match g.int(0..=11) {
            0 => one.name = "a black horse".into(),
            1 => one.affected ^= AFF_INVISIBLE,
            2 => one.more ^= MoreAffectFlags::HASTE.0.cast_signed(),
            3 => one.long = "It is another one.\n\r".into(),
            _ => {}
        }
        characters[n] = one;
    }
}

/// Those who ride and fight, each at most one and nobody themselves.
fn pair_up(g: &mut Source, characters: &mut [Character]) {
    let count = characters.len();
    let mut ridden = vec![false; count];
    let rooms: Vec<_> = characters.iter().map(|who| who.room).collect();
    for (n, who) in characters.iter_mut().enumerate() {
        let other = g.int(0..=count - 1);
        // Nobody rides or fights a body that waits, and it does neither.
        if rooms[n].is_none() || rooms[other].is_none() {
            continue;
        }
        if who.position == 7 && g.bool_with(0.8) && other != n {
            who.opponent = Some(other);
        }
        // Earlier ones ride later ones, so that nobody rides in a circle, and nobody rides from afar.
        // Whoever has got on a mount is in a position that they chose, or that a fight has put them in.
        let rides = who.position == 9 || (4..9).contains(&who.position) && g.bool_with(0.05);
        if rides && other > n && !ridden[other] && rooms[n] == rooms[other] {
            who.mount = Some(other);
            ridden[other] = true;
        }
    }
}

fn some_thing(g: &mut Source, n: usize, many: bool) -> Thing {
    let which = g.int(0..=THINGS.len() - 1);
    let (words, name) = THINGS[which];
    let kind = match which {
        1 | 2 => ItemKind::Container,
        3 => ItemKind::DrinkContainer,
        4 => ItemKind::Note,
        6 => ItemKind::Armor,
        7 => ItemKind::Trap,
        _ => *g.pick(&[ItemKind::Weapon, ItemKind::Other]),
    };
    let marks = [
        ItemFlags::TWO_HANDED,
        ItemFlags::ANTI_GOOD,
        ItemFlags::ANTI_EVIL,
        ItemFlags::MAGIC,
        ItemFlags::GLOW,
        ItemFlags::HUM,
    ];
    let marks = marks.map(|flag| flag.0.cast_signed());
    let room = g.int(0..=9);
    let left = if g.bool_with(0.1) { 99 } else { room };
    Thing {
        invisible: g.bool_with(0.1),
        flags: some_of(g, &marks, 0.08),
        kind: kind.number().into(),
        level: *g.pick(&[0, 7, 60, -1, 1000]),
        values: match kind {
            ItemKind::DrinkContainer => [room, g.int(0..=left), g.int(-1..=16), 0],
            ItemKind::Container => [100, if g.bool_with(0.2) { 5 } else { 1 }, 0, 0],
            ItemKind::Armor => [g.int(0..=10), g.int(0..=10), 0, 0],
            _ => [0, 0, 0, if g.bool_with(0.3) { 2 } else { 0 }],
        },
        description: if many {
            format!("Thing {n} lies here.").as_str().into()
        } else {
            (*g.pick(&["Something lies here.", "It $CRglitters$CN.", ""])).into()
        },
        action: some_text(g),
        extras: some_extras(g, 0.15),
        ..thing(words, name)
    }
}

/// Everything has its place: what is worn a slot of its own, and what is in something an earlier
/// one that holds it.
fn put_away(g: &mut Source, items: &mut [Thing], characters: usize, rooms: usize) {
    let mut free: Vec<_> = Slot::ALL.map(Slot::number).into();
    for n in 0..items.len() {
        let who = if g.bool_with(0.6) {
            0
        } else {
            g.int(0..=characters - 1)
        };
        let holds = |thing: &Thing| thing.kind == i64::from(ItemKind::Container.number());
        let bags: Vec<_> = (0..n).filter(|n| holds(&items[*n])).collect();
        items[n].place = match g.int(0..=9) {
            0..=3 => Place::Room(if g.bool_with(0.9) {
                0
            } else {
                g.int(0..=rooms - 1)
            }),
            4..=5 => Place::Carried(who),
            6..=7 if !free.is_empty() => {
                // Whoever is good does not get to wear what is against the good.
                let against = ItemFlags::ANTI_GOOD.with(ItemFlags::ANTI_EVIL);
                items[n].flags &= !against.0.cast_signed();
                if g.bool_with(0.3) {
                    let gives = *g.pick(&[CONTINUAL_LIGHT, CONTINUAL_DARK]);
                    items[n].effects = vec![(FLAGS, gives)];
                }
                let slot = free.swap_remove(g.int(0..=free.len() - 1));
                Place::Worn(who, slot)
            }
            _ if !bags.is_empty() => Place::Inside(*g.pick(&bags)),
            _ => Place::Room(0),
        };
    }
}

pub(super) fn some_sight(g: &mut Source) -> Scene {
    let rooms = g.int(2..=4);
    let count = match g.bool_with(0.05) {
        true => g.int(55..=70),
        false => g.int(1..=PEOPLE.len()),
    };
    let mut characters: Vec<_> = (0..count).map(|n| some_character(g, n, rooms)).collect();
    if count <= PEOPLE.len() {
        some_company(g, &mut characters);
        some_in_another_body(g, &mut characters, 0.2, None);
    }
    pair_up(g, &mut characters);
    let many = g.bool_with(0.13);
    let count = if many { g.int(52..=70) } else { g.int(0..=14) };
    let mut items: Vec<_> = (0..count).map(|n| some_thing(g, n, many)).collect();
    put_away(g, &mut items, characters.len(), rooms);
    // Whose own body waits somewhere reads what the shape does.
    let here = |n: &usize| *n == 0 || characters[*n].room.is_some() && g.bool_with(0.7);
    let connections: Vec<_> = (0..characters.len()).filter(here).map(Some).collect();
    let writing = (0..characters.len())
        .filter(|_| g.bool_with(0.08))
        .collect();
    Scene {
        land: Land {
            rooms: (0..rooms).map(|_| some_room(g, rooms)).collect(),
            characters,
            items,
            ..Land::default()
        },
        connections,
        writing,
        ..Scene::default()
    }
}

fn some_look(g: &mut Source, scene: &Scene) -> Say {
    let name = |g: &mut Source| {
        let people = scene.land.characters.iter().map(|who| &who.words);
        let things = scene.land.items.iter().map(|thing| &thing.words);
        let all: Vec<_> = match g.bool_with(0.5) {
            true => people.collect(),
            false => things.collect(),
        };
        match all.is_empty() || g.bool_with(0.25) {
            true => g
                .pick(&["sign", "engraving", "east", "nobody", "me", "2.bag"])
                .to_string(),
            false => {
                let words = String::from_utf8_lossy(g.pick(&all).as_bytes()).into_owned();
                words.split(' ').next().unwrap().to_string()
            }
        }
    };
    let who = 0;
    match g.int(0..=19) {
        0..=3 => does(who, "look", ""),
        4 => does(who, "look", " room"),
        5..=6 => does(
            who,
            "look",
            g.pick(&[" n", " east", " Sou", " w", " up", " d"]),
        ),
        7..=10 => does(who, "look", &format!(" at {}", name(g))),
        11 => does(who, "look", &format!(" {}", name(g))),
        12 => does(who, "look", &format!(" in {}", name(g))),
        13 => does(
            who,
            "look",
            g.pick(&[" in bag", " in bottle", " in bottle", " in chest"]),
        ),
        14 => does(
            who,
            "look",
            g.pick(&[" at ", " in ", "  ", "  at sign", " IN bag"]),
        ),
        15..=16 => does(who, "examine", &format!(" {}", name(g))),
        17 => does(who, "exits", ""),
        18 => does(who, "inventory", ""),
        _ => does(who, "equipment", ""),
    }
}

/// What can happen when somebody looks, and what they read then.
const SEEN: [(&str, &str); 24] = [
    ("in the dark", "It is very dark in here"),
    ("sees nothing", "You can't see a"),
    ("several alike", "[2]"),
    ("an aura", " aura)"),
    ("somebody invisible", "(invisible)"),
    ("senses life", "You sense hidden"),
    ("a rider", ", riding "),
    ("a fight", ", fighting "),
    ("a shield", "blazing"),
    ("how somebody is", " is in awful condition."),
    ("peeks", "You attempt to peek"),
    ("a door", " is closed.\n\r"),
    ("ahead", "wards.\n\r"),
    ("nowhere", "You see swirling chaos."),
    ("only for gods", "wanted you nosing around"),
    ("a sector", "Sector Type: "),
    ("no known sector", "Sector Type: UNDEFINED"),
    ("the exits", "Exits: "),
    ("into a bag", ") : \n\r"),
    ("into a bottle", " liquid.\n\r"),
    ("what is worn", "<worn "),
    ("somebody in another form", "shapeshifter formed"),
    ("many things", "Thing 51 lies here."),
    ("nothing of that name", "You do not see that"),
];

#[test]
fn everybody_sees_what_the_server_shows_them() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let scene = some_sight(g);
        let looks: Vec<_> = (0..12).map(|_| some_look(g, &scene)).collect();
        (scene, looks, g.int(0..=u32::MAX))
    };
    let more = ["others read it", "more than a page", "a zone wakes"];
    let outcomes: Vec<_> = SEEN.iter().map(|(name, _)| *name).chain(more).collect();
    reaches(&outcomes, 2000, scenes, |(scene, looks, seed)| {
        let mut ours = both(&mut server, &scene, seed);
        let before = server.magic();
        for look in &looks {
            let events = shown(&mut server, &mut ours, look);
            let text = text_for(0, &events);
            for (name, words) in SEEN {
                cover(text.contains(words), name);
            }
            let is_other = |event: &Event| matches!(event, Event::Read(who, _) if *who != 0);
            cover(events.iter().any(is_other), "others read it");
            let wakes = |event: &Event| matches!(event, Event::Wakes(_));
            cover(events.iter().any(wakes), "a zone wakes");
            let lines = text.matches("A long line of a long text.").count();
            cover(lines > 22, "more than a page");
        }
        // Nothing has changed by that, and everybody stands where they stood.
        assert_eq!(server.magic(), before);
        assert_eq!(ours.magic(), before);
        for who in scene.connections.iter().skip(1).flatten() {
            shown(&mut server, &mut ours, &does(*who, "look", ""));
        }
    });
}
