//! All that a god reads of a room, of somebody or of something: `game::gods::stat` must show what
//! `do_stat` in the server's own act.wizard.c shows.

use conformance::land::Exit;
use conformance::stat::{Ground, Lasting, More, Wear};
use conformance::telling::PLR_CONTINUOUS;
use game::effects::change::Change;
use game::slot::Slot;
use game::world::code::{Code, ItemKind};
use game::world::number::Direction;
use game::world::template::Extra;

use super::looking::{both, does, in_one, shown};
use super::oneself::some_own;
use super::*;
use crate::shapes::takes_shape;

const GOD: usize = 0;
const PLAYER: usize = 1;
const WOLF: usize = 3;
/// Who is in the wolf, if somebody is.
const BEHIND: usize = 2;

const ANTI_GOOD: i64 = 1 << 9;
const MONEY: i64 = 20;

const FIGHTING: i64 = 7;
const MOUNTED: i64 = 9;

/// The sectors where a druid and a ranger are at home.
const WILD: [i64; 5] = [2, 3, 4, 5, 10];
const DRUID: i64 = 1 << 5;
const RANGER: i64 = 1 << 7;

/// `ITEM_CONTAINER`
const CONTAINER: i64 = 15;

/// Of whoever and whatever a god can ask.
const ASKED: [&str; 11] = [
    "",
    " room",
    " Room now",
    " seer",
    " alia",
    " wolf",
    " cora",
    " box",
    " ring",
    " 2.ring",
    " nobody",
];

/// What a god reads of it. Each has to come up.
const SEEN: [(&str, &str); 60] = [
    ("nothing named", "Stats on who or what?"),
    ("nobody there", "No mobile or object by that name"),
    ("a room", "Room name: "),
    ("a special room", "Special procedure : Exists"),
    ("a room that sends on", "Ttime: 9  Ttype: 3"),
    ("words in a room", "Extra description keywords(s): \n\r"),
    ("a shape in a room", ") (PC)"),
    ("a monster in a room", "(MOB)"),
    ("a way without a door", "Direction north . Keyword : None"),
    ("a way with a door", "Direction north . Keyword : gate"),
    ("a way without a description", "UNDEFINED\n\rExit flag"),
    ("neither man nor woman", "NEUTRAL-SEX"),
    ("a sex that nobody has", "ILLEGAL-SEX!!"),
    ("a player", " PC - Name : "),
    ("a monster", " MOB - Name : "),
    ("may go", " DELETE"),
    ("may not go", " PROTECTED"),
    ("lodges", " HOUSED"),
    ("how far they are trusted", "   Trust ["),
    ("no title", "Title: None"),
    ("no long description", "Long description: None"),
    ("no rule", "Hp System: 0 - UN_DEFINED"),
    ("the new rule", "Hp System: 1 - NEW_SYSTEM"),
    ("the old rule", "Hp System: 2 - OLD_SYSTEM"),
    ("fights", "Fighting: a wolf"),
    ("rides", "Position: Mounted"),
    ("in no known position", "Position: UNDEFINED"),
    ("plays", ", Connected: Playing"),
    ("a special monster", "Mobile Special procedure : Exists"),
    ("no special monster", "Mobile Special procedure : None"),
    ("money", "Money in bank: "),
    ("follows", "Master is 'Alia'"),
    ("is followed", "Followers are:\n\ra wolf"),
    ("under something", "Affecting Spells/Skills:"),
    ("a skill", "Skill : '"),
    ("a spell", "Spell : 'armor'"),
    ("no spell that is known", "Illegal Spell #"),
    ("resists", "     IMMUNITY to "),
    ("changed", "     Modifies "),
    ("flags of a spell", "     Bits Set: "),
    ("for mana", "     Mana: 3  Caster: Alia"),
    ("for mana of nobody", "Caster: disconnected..."),
    ("for hours", "     Expires in "),
    ("a thing", "Object name: ["),
    ("a thing of no kind", "R-number: [-1], V-number: [0]"),
    ("a thing of a kind", "R-number: [0], V-number: [1]"),
    (
        "words on a thing",
        "Extra description keyword(s):\n\r----------",
    ),
    ("in something", ",In object: box"),
    ("lies there", "Equipment Status: NONE"),
    ("is carried", "Equipment Status: Inventory"),
    ("is worn", "Equipment Status: Worn on"),
    ("is held", "Equipment Status: Held"),
    ("is loaded", "Equipment Status: Loaded"),
    ("a special thing", "Special procedure : exists"),
    ("something in it", "Contains :\n\rring"),
    ("armor in a potion", "Spells : armor, "),
    ("no spell in a potion", "Spells : none, "),
    ("a drink", "Liquid: "),
    ("gives something", "    Affects : "),
    ("teaches armor", "    Affects : SPELLBOOK By armor"),
];

/// What the text alone does not say.
const BESIDES: [&str; 4] = [
    "at home in the wild",
    "somebody whom the god does not see",
    "a god in another place",
    "coins",
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    more: More,
    seed: u32,
}

fn some_words(g: &mut Source) -> Vec<Extra> {
    let extra = |words: &str| Extra {
        keywords: words.into(),
        description: "Nothing.\n\r".into(),
    };
    let all = [extra("sign wood"), extra("$CRflowers")];
    all[..g.int(0..=2)].to_vec()
}

fn some_room(g: &mut Source) -> Room {
    let ways = [Direction::North, Direction::Up];
    let exits = ways.into_iter().filter(|_| g.bool()).collect::<Vec<_>>();
    let exits = exits.into_iter().map(|way| {
        let exit = Exit {
            to: *g.pick(&[-1, 2, 99_999]),
            flags: g.int(0..=0x3f),
            keyword: (*g.pick(&["", "gate iron"])).into(),
            description: (*g.pick(&["", "A way.\n\r"])).into(),
        };
        (way, exit)
    });
    Room {
        exits: exits.collect(),
        // Not dark: a god sees everywhere, and who does not is asked elsewhere.
        flags: some_of(g, &[DEATH, INDOORS, SILENCE], 0.2),
        name: "The $CGmeadow".into(),
        description: "Grass %s.\n\r".into(),
        sector: g.int(-1..=14),
        extras: some_words(g),
        ..Room::default()
    }
}

const DEATH: i64 = 1 << 1;
const SILENCE: i64 = 1 << 10;

fn some_thing(g: &mut Source, words: &str, kind: i64, place: Place) -> Thing {
    let flags = some_of(g, &[1, 1 << 5, ANTI_GOOD, 1 << 14, 1 << 30], 0.3);
    Thing {
        place,
        of_a_kind: g.bool_with(0.3),
        // Nobody good can put that on.
        flags: match place {
            Place::Worn(..) => flags & !ANTI_GOOD,
            _ => flags,
        },
        kind,
        level: g.int(0..=60),
        // No pile has less than nothing.
        values: std::array::from_fn(|n| match *g.pick(&[0, 0, 1, 1, 5, 15, 16, 45, 9_999, -1]) {
            -1 if (n, kind) == (0, MONEY) => 0,
            value => value,
        }),
        weight: g.int(0..=50),
        cost: g.int(0..=2_000),
        rent: g.int(-1..=500),
        description: (*g.pick(&["", "It lies %s here."])).into(),
        extras: some_words(g),
        effects: (0..g.int(0..=2))
            .map(|_| (*g.pick(&[2, 12, 13, 17, 18, 19]), g.int(-5..=5)))
            .collect(),
        ..thing(words, "a $n thing")
    }
}

fn some_case(g: &mut Source) -> Case {
    let classes = |g: &mut Source| match g.int(0..4) {
        0 => 0,
        1 => 1 << g.int(0..11),
        2 => DRUID,
        _ => g.int(0..1 << 11),
    };
    let player = |g: &mut Source, name: &str, words: &str| Character {
        words: words.into(),
        classes: classes(g),
        level: *g.pick(&[1, 2, 20, 50, 99, 126]),
        flags: some_of(g, &[PLR_COLOR, 1, 1 << 7], 0.5),
        own: Some(Own {
            idle: *g.pick(&[0, 7]),
            rule: g.int(0..=2),
            practices: g.int(-1..=20),
            deletion: g.int(0..=7),
            ..some_own(g)
        }),
        alignment: g.int(-1_000..=1_000),
        guild: *g.pick(&[0, 3]),
        role: g.int(0..=3),
        hit_points: Some(g.int(1..=5_000)),
        trust: *g.pick(&[0, 0, 0, 2]),
        ..somebody(name)
    };
    let god = Character {
        words: "seer".into(),
        trust: *g.pick(&[10, 10, 10, 5]),
        level: 126,
        // All in one, and not page by page.
        flags: PLR_CONTINUOUS | some_of(g, &[PLR_COLOR], 0.3),
        hit_points: Some(g.int(1..=5_000)),
        own: Some(some_own(g)),
        ..somebody("the seer")
    };
    let alia = Character {
        // ACT_IT. The colors of the reader count for the score.
        body: 1 << 17,
        sex: *g.pick(&[0, 1, 2, 3, -1]),
        position: *g.pick(&[
            1, 3, 4, 5, 6, FIGHTING, FIGHTING, 8, 8, MOUNTED, MOUNTED, 10, 11,
        ]),
        // Above the lower of the two gods.
        invisible: *g.pick(&[0, 0, 0, 7]),
        affected: some_of(g, &[AFF_BLIND, AFF_INVISIBLE, AFF_HIDE], 0.2),
        room: Some(*g.pick(&[0, 0, 1])),
        ..player(g, "Alia", "alia")
    };
    let wolf = Character {
        words: "wolf".into(),
        body: ACT_ISNPC | some_of(g, &[ACT_IMMORTAL, 1 << 2, 1 << 20, 1 << 21], 0.2),
        level: *g.pick(&[1, 20, 50]),
        sex: g.int(0..=2),
        position: *g.pick(&[4, 6, 8, 8]),
        long: (*g.pick(&["", "A wolf is here.\n\r"])).into(),
        hit_points: Some(g.int(1..=5_000)),
        room: alia.room,
        ..somebody("a wolf")
    };
    let mut characters = vec![god, alia, player(g, "Cora", "cora"), wolf];
    let is_shape = g.bool_with(0.3);
    if is_shape {
        takes_shape(&mut characters, BEHIND, WOLF, Some(1));
        let own = &mut characters[BEHIND];
        own.hit_points = Some(1);
        // The C++ server still shows there what they have in hand in the other body.
        own.own.as_mut().unwrap().gold[0] = 0;
    }
    match characters[PLAYER].position {
        FIGHTING if g.bool_with(0.7) => characters[PLAYER].opponent = Some(WOLF),
        MOUNTED => characters[PLAYER].mount = Some(WOLF),
        _ => (),
    }

    let mut scene = scene(characters);
    // The wolf reads nothing, but if somebody is in it.
    let third = if is_shape { WOLF } else { BEHIND };
    scene.connections = [GOD, PLAYER, third].map(Some).into();
    scene.follows = if g.bool() {
        vec![(WOLF, PLAYER)]
    } else {
        vec![]
    };
    scene.special = if !is_shape && g.bool_with(0.3) {
        vec![WOLF]
    } else {
        vec![]
    };
    scene.land.rooms = vec![some_room(g), some_room(g)];
    scene.land.ask_monsters();

    let first = match g.int(0..4) {
        0 => Place::Room(0),
        1 => Place::Carried(PLAYER),
        _ => Place::Worn(PLAYER, g.pick(&Slot::ALL).number()),
    };
    let kind = |g: &mut Source| g.int(0..=28);
    let kinds = [kind(g), kind(g)];
    // Never put two things in the same slot.
    let mut place = |slot, otherwise| match first {
        Place::Worn(_, taken) if taken == slot => otherwise,
        _ if g.bool() => Place::Worn(PLAYER, slot),
        _ => otherwise,
    };
    let places = [
        place(Slot::RightFinger.number(), Place::Inside(0)),
        place(Slot::Body.number(), Place::Room(0)),
    ];
    scene.land.items = vec![
        some_thing(g, "box wood", CONTAINER, first),
        some_thing(g, "ring", kinds[0], places[0]),
        some_thing(g, "ring", kinds[1], places[1]),
    ];

    // A book teaches a spell by its number. The god reads its name.
    if g.bool() {
        let ring = &mut scene.land.items[2];
        if matches!(ring.place, Place::Room(_)) {
            ring.kind = 25;
            ring.effects.push((51, 1));
        }
    }

    let effect = |g: &mut Source| Lasting {
        who: *g.pick(&[PLAYER, WOLF]),
        of: *g.pick(&[1, 1, 4, 45, 52, 101, 9_999]),
        left: g.int(0..=50),
        change: Change {
            on: *g.pick(&[0, 1, 5, 17, 18, 26, 27, 28]),
            by: g.int(-3..=3),
            flags: some_of(g, &[AFF_DETECT_INVISIBLE, AFF_TRUE_SIGHT], 0.3),
        },
        mana: *g.pick(&[0, 0, 3]),
        caster: *g.pick(&[None, Some(PLAYER), Some(GOD)]),
        bonus: g.int(-2..=2),
    };
    let ground = |room: &Room, g: &mut Source| Ground {
        is_special: g.bool_with(0.3),
        time: *g.pick(&[0, 0, 9, -9]),
        flags: 3,
        keys: room
            .exits
            .iter()
            .map(|(way, _)| (*way, g.int(-1..=9_000)))
            .collect(),
    };
    let more = More {
        is_special: g.bool(),
        effects: (0..g.int(0..=4)).map(|_| effect(g)).collect(),
        worn: (0..scene.land.items.len())
            .map(|_| Wear {
                on: g.int(0..1 << 19),
                hours: *g.pick(&[0, 0, 5]),
                durability: g.int(-1..=100),
                encumbrance: g.int(0..=9),
            })
            .collect(),
        grounds: scene
            .land
            .rooms
            .iter()
            .map(|room| ground(room, g))
            .collect(),
    };
    Case {
        scene,
        more,
        seed: g.int(0..=u32::MAX),
    }
}

/// Every recipient and byte, including the warning to somebody of higher trust.
fn player(server: &mut Server, ours: &mut Ours, who: usize, asked: &str) -> Vec<Event> {
    let say = does(who, "player", asked);
    let theirs = in_one(server.say(&say));
    let our = in_one(ours.say(&say));
    assert!(our == theirs, "player {asked} by {who}");
    our
}

/// The words and the framing of an inventory change at fixed places. A god also keeps the same
/// protection in another body. Reach those cases without making any other scene larger.
fn examining(trust: i64) -> Scene {
    let player = |words: &str, trust| Character {
        words: words.into(),
        flags: PLR_CONTINUOUS,
        hit_points: Some(50),
        trust,
        ..somebody(words)
    };
    let wolf = Character {
        words: "wolf".into(),
        body: ACT_ISNPC,
        shape_of: Some(BEHIND),
        hit_points: Some(50),
        ..somebody("a wolf")
    };
    let mut scene = scene(vec![
        player("seer", trust),
        player("alia", 1),
        player("cora", 9),
        wolf,
    ]);
    scene.connections = [GOD, PLAYER, WOLF].map(Some).into();
    scene.land.ask_monsters();
    let carried = |word: &str, name: &str, kind| Thing {
        kind,
        place: Place::Carried(PLAYER),
        ..thing(word, name)
    };
    // What came first is read last. The two identical bags stay closed in the grouped line.
    let mut items = vec![
        carried("box", "the old box", CONTAINER),
        Thing {
            place: Place::Inside(0),
            ..thing("key", "a small key")
        },
    ];
    items.extend((0..50).map(|n| carried("coin", &format!("coin {n}"), 12)));
    items.push(carried("bag", "a bag", CONTAINER));
    items.push(carried("bag", "a bag", CONTAINER));
    items.push(carried("box", "the new box", CONTAINER));
    scene.land.items = items;
    scene
}

#[test]
fn gods_read_the_same_of_everything() {
    let mut server = Server::new(program());
    // A monster can have a higher level than any mortal. A god can still ask its score.
    let seer = Character {
        words: "seer".into(),
        trust: 9,
        ..somebody("Seer")
    };
    let wolf = Character {
        words: "wolf".into(),
        body: ACT_ISNPC,
        level: 130,
        sex: 2,
        ..somebody("a wolf")
    };
    let mut high = scene(vec![seer, wolf]);
    high.connections = vec![Some(GOD)];
    high.land.ask_monsters();
    high.land.items.push(Thing {
        kind: ItemKind::FireWeapon.number().into(),
        values: [10, 2, 3, 1],
        ..thing("bow", "a yew bow")
    });
    let mut ours = both(&mut server, &high, 1);
    // Both start with 100 of 100. A player's age raises the limit a little.
    let look = does(GOD, "look", " at seer");
    let read = shown(&mut server, &mut ours, &look);
    let [Event::Read(GOD, text)] = read.as_slice() else {
        panic!("the god alone looks");
    };
    assert!(String::from_utf8_lossy(text.as_bytes()).contains(" is barely scratched."));
    let read = player(&mut server, &mut ours, GOD, " score wolf");
    let [Event::Read(GOD, text)] = read.as_slice() else {
        panic!("the god alone reads the score");
    };
    let score = String::from_utf8_lossy(text.as_bytes());
    assert!(score.contains("a level 130 Lady Slaver"));
    assert!(score.contains("100(100) hit"));

    // Before 0187 the strength line replaced the heading of a bow.
    let more = More::default();
    server.shows(&high, &more);
    ours.shows(&more);
    let bow = shown(&mut server, &mut ours, &does(GOD, "stat", " bow"));
    let [Event::Read(GOD, text)] = bow.as_slice() else {
        panic!("the god alone reads about the bow");
    };
    let text = String::from_utf8_lossy(text.as_bytes());
    assert!(text.contains("Object name: [bow]"));
    assert!(text.contains("Item type: FIRING WEAPON\n\rShort description: a yew bow"));
    assert!(text.contains("Strength to draw: 10\n\rTohit: 2\n\rMax range/Todam: 3\n\rType: 1"));

    for trust in [5, 6, 7, 8, 9] {
        let mut scene = examining(trust);
        // Which details to print is for the reader's level. Try both ways round.
        let (reader, subject) = if trust == 8 { (2, 20) } else { (20, 2) };
        scene.land.characters[GOD].level = reader;
        scene.land.characters[PLAYER].level = subject;
        scene.land.characters[PLAYER].own = Some(Own::default());
        let mut ours = both(&mut server, &scene, 1);
        let read = player(&mut server, &mut ours, GOD, " attr alia");
        let [Event::Read(GOD, text)] = read.as_slice() else {
            panic!("the god alone reads the attributes");
        };
        let text = String::from_utf8_lossy(text.as_bytes());
        assert_eq!(text.contains("You are immune to:"), reader == 20);
        for asked in [
            "",
            " list",
            " list alia",
            " s",
            " score absent",
            " what alia",
            " aff wolf",
            " inv alia",
            " eq alia",
            " cont alia",
            " cont alia coin",
            " cont alia 2.box",
            " all alia",
        ] {
            let reads = player(&mut server, &mut ours, GOD, asked);
            if trust == 8 && asked == " list" {
                assert!(
                    matches!(&reads[..], [Event::Read(GOD, text)] if text.as_bytes() ==
                    b"Usage:  player [ list | score | attr | aff | inv | eq | cont | all ] <character>\n\r")
                );
            }
            if trust == 8 && asked == " aff wolf" {
                assert!(matches!(
                    &reads[..],
                    [Event::Read(GOD, _), Event::Read(WOLF, _)]
                ));
            }
        }
        player(&mut server, &mut ours, WOLF, " list");
        player(&mut server, &mut ours, PLAYER, " wrong seer");
    }
    let slots = Slot::ALL.map(|slot| format!("worn at {slot:?}"));
    let outcomes: Vec<_> = SEEN
        .iter()
        .map(|(outcome, _)| *outcome)
        .chain(BESIDES)
        .chain(slots.iter().map(String::as_str))
        .collect();
    reaches(&outcomes, 1_500, some_case, |case| {
        let Case { scene, more, seed } = &case;
        let mut ours = both(&mut server, scene, *seed);
        server.shows(scene, more);
        ours.shows(more);
        server.notes_on(&mut ours, PLAYER);
        // A look at the same person through the commands a player has for themselves.
        let what = [
            " s alia",
            " a alia",
            " aff alia",
            " e alia",
            " i alia",
            " co alia box",
            " al alia",
            " score wolf",
            " attr wolf",
            " aff wolf",
        ];
        player(
            &mut server,
            &mut ours,
            GOD,
            what[*seed as usize % what.len()],
        );
        for asked in ASKED {
            let say = does(GOD, "stat", asked);
            let theirs = in_one(server.say(&say));
            if let [Event::Read(GOD, text)] = &theirs[..] {
                let read = String::from_utf8_lossy(text.as_bytes());
                if read.contains("Name : Alia") {
                    let lines = "Variables are:\n\r  missingroom: (room)0\n\r  missingitem: (obj)0\n\r  missing   : (char)0\n\r  what      : (obj)1\n\r  where     : (room)1\n\r  who       : (char)1\n\r  colour    : a blue flag\n\r  distance  : -19\n\r  empty     : -NULL-\n\r";
                    assert!(read.contains(lines), "unexpected list of variables");
                }
            }
            let our = in_one(ours.say(&say));
            assert_eq!(our, theirs, "{asked}");
            let [Event::Read(GOD, read)] = &our[..] else {
                panic!("only the god reads something, and once: {our:?}");
            };
            let read = String::from_utf8_lossy(read.as_bytes());
            if read.contains("File version: ") {
                assert!(
                    read.contains("\n\rShort description: "),
                    "missing line break"
                );
            }
            for (outcome, text) in SEEN {
                cover(read.contains(text), outcome);
            }
            if asked == " box"
                && let Place::Worn(_, slot) = scene.land.items[0].place
            {
                assert!(
                    read.contains("Equipment Status: ") && !read.contains("Equipment Status: NONE")
                );
                cover(true, &slots[slot]);
            }
            let alia = &scene.land.characters[PLAYER];
            let room = &scene.land.rooms[alia.room.unwrap()];
            let is_wild = WILD.contains(&room.sector) && alia.classes & (DRUID | RANGER) != 0;
            let is_alia = read.contains("Name : Alia");
            cover(is_alia && is_wild, "at home in the wild");
            let is_unseen = asked == " alia" && !is_alia;
            cover(is_unseen, "somebody whom the god does not see");
            cover(is_alia && alia.room == Some(1), "a god in another place");
            let coins = read.contains("Item type: MONEY") && !read.contains("Values 0-3 : [0]");
            cover(coins, "coins");
        }
        assert_eq!(ours.land.world.check(), Vec::<String>::new());
    });
}
