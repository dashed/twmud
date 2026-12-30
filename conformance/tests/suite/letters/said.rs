//! What everybody reads when somebody sends something, or asks for what waits for them, and where it is
//! then: `game::mail` beside `mail.c` (`drive/mail.h`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::disk::Fault;
use conformance::land::{Character, Land, Own, Room, Thing};
use conformance::mail::Mails;
use conformance::movement::flag::{
    ACT_ISNPC, ACT_LIQUID, ACT_POLYSELF, AFF_DETECT_INVISIBLE, AFF_INVISIBLE,
};
use conformance::places::Place;
use conformance::save::Save;
use conformance::scratch;
use conformance::shops::{Goods, Ware};
use conformance::telling::{Event, Ours, Scene, Server};
use conformance::world::NOW;
use ephyra::Source;
use game::effects::numbers::{Numbers, Strength};
use game::mail::file;
use game::save::{InFile, Item, LongText};

use crate::shapes::takes_shape;
use crate::{cover, reaches};

const PEOPLE: [&str; 5] = ["ann", "ben", "cid", "zeus", "rat"];
const GOD: usize = 3;
/// A monster, or the shape of somebody.
const RAT: usize = 4;
/// These have a save and are not in the game.
const AWAY: [&str; 2] = ["dan", "eve"];

const SLEEPING: i64 = 4;
const STANDING: i64 = 8;
const AFF_SILENCE: i64 = 1 << 21;
const SILENCE: i64 = 1 << 10;
const ITEM_INVISIBLE: u64 = 1 << 5;
const ITEM_NODROP: u64 = 1 << 7;
const CONTAINER: i8 = 15;

/// With the sanitizers, which notice what is used when it is gone.
fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("telling", Build::Sanitize))
}

/// A ring, and one that no inn takes.
fn goods() -> Goods {
    let kind = |(number, name, rent): (i32, &str, i32)| {
        format!(
            "#{number}\n{name} ring~\nthe {name} ring~\nIt lies here.~\n~\n9 0 1\n0 0 0 0\n\
             1 100 {rent}\n0 0 0\n"
        )
    };
    Goods {
        items: [(1, "golden", 5), (2, "iron", -1)].map(kind).concat(),
        shops: String::new(),
    }
}

#[derive(Clone, Debug)]
enum Deed {
    Does(usize, Mails, Vec<u8>),
    /// No letter can be written from now on, or one can again.
    Disk(bool),
    /// Every save is there from now on, or none is for certain.
    Saves(Option<InFile>),
    /// The last bytes of the letters of somebody are gone.
    Cut(&'static str, usize),
    /// Their letters do not begin as letters do.
    Spoil(&'static str),
    Gets(usize, Ware),
    HasCoins(usize, u32),
}

fn some_ware(g: &mut Source) -> Ware {
    let mut is = |rare: i32, usual: i32, often: f64| if g.bool_with(often) { rare } else { usual };
    let number = is(2, 1, 0.05);
    let cost = is(-1, 7500, 0.03);
    let cost = is(7501, cost, 0.06);
    let weight = is(30, 1, 0.3);
    let weight = is(31, weight, 0.05);
    let kind = is(CONTAINER.into(), 9, 0.04);
    let level = is(11, 0, 0.2);
    let flags = (is(1, 0, 0.06) as u64 * ITEM_NODROP) | (is(1, 0, 0.06) as u64 * ITEM_INVISIBLE);
    Ware {
        number,
        cost,
        weight,
        kind: kind as i8,
        level: level.into(),
        flags,
        values: [0; 4],
    }
}

fn some_character(g: &mut Source, n: usize) -> Character {
    let words = PEOPLE[n];
    let mut affected = 0;
    for (flag, often) in [
        (AFF_INVISIBLE, 0.05),
        (AFF_DETECT_INVISIBLE, 0.3),
        (AFF_SILENCE, 0.05),
    ] {
        affected |= if g.bool_with(often) { flag } else { 0 };
    }
    let body = match n {
        RAT => ACT_ISNPC,
        _ if g.bool_with(0.04) => ACT_LIQUID,
        _ => 0,
    };
    Character {
        room: Some(usize::from(g.bool_with(0.3))),
        words: words.into(),
        name: if n == RAT { "a brown rat" } else { words }.into(),
        body,
        affected,
        trust: if n == GOD { *g.pick(&[1, 9]) } else { 0 },
        level: *g.pick(&[1, 9, 10, 10, 11, 40]),
        // Those who fight are none too well, and so are those below.
        position: *g.pick(&[STANDING, STANDING, STANDING, STANDING, SLEEPING, 3]),
        // How much they can carry. The rat is as strong as its kind.
        own: (n != RAT).then(|| Own {
            numbers: Numbers {
                strength: Strength {
                    points: *g.pick(&[4, 9, 12, 18]),
                    percent: 0,
                },
                dexterity: *g.pick(&[3, 12, 17]),
                ..Numbers::default()
            },
            since: NOW.0,
            ..Own::default()
        }),
        ..Character::default()
    }
}

fn some_scene(g: &mut Source) -> Scene {
    let mut characters: Vec<_> = (0..PEOPLE.len()).map(|n| some_character(g, n)).collect();
    // Ben or the god has taken the shape of a rat, or the god has borrowed one.
    let shaped = *g.pick(&[None, None, None, None, None, Some(1), Some(1), Some(GOD)]);
    let borrowed = g.bool_with(0.2);
    let shaped = if borrowed { Some(GOD) } else { shaped };
    match shaped {
        Some(who) if borrowed => {
            characters[RAT].shape_of = Some(who);
            // So that letters wait for them.
            characters[who].affected |= AFF_SILENCE;
        }
        Some(who) => takes_shape(&mut characters, who, RAT, None),
        None => {}
    }
    let connections = (0..PEOPLE.len()).filter(|who| match who {
        who if shaped == Some(*who) => false,
        &RAT => shaped.is_some(),
        _ => g.bool_with(0.9),
    });
    let connections = connections.map(Some).collect();
    let mut items = Vec::new();
    if g.bool_with(0.3) {
        let sack = Thing {
            place: Place::Carried(0),
            words: "purse".into(),
            name: "a purse".into(),
            ..Thing::default()
        };
        let coin = Thing {
            place: Place::Inside(0),
            words: "coin".into(),
            name: "a coin".into(),
            ..Thing::default()
        };
        items = vec![sack, coin];
    }
    let mut scene = Scene {
        land: Land {
            rooms: vec![
                Room::default(),
                Room {
                    flags: if g.bool_with(0.1) { SILENCE } else { 0 },
                    ..Room::default()
                },
            ],
            characters,
            items,
            ..Land::default()
        },
        connections,
        ..Scene::default()
    };
    scene.land.ask_monsters();
    scene
}

/// So many letters wait from the beginning, each with a ring of this weight.
type Waiting = (&'static str, usize, i32);

fn some_waiting(g: &mut Source) -> Vec<Waiting> {
    let mut all = Vec::new();
    for to in ["ann", "ben", "cid", "zeus", "dan"] {
        if g.bool_with(0.4) {
            all.push((to, g.int(1..=6), *g.pick(&[1, 1, 30, 200])));
        }
    }
    all
}

/// The file that they are in. The reader of the C++ server says whether it is one.
fn waiting((to, count, weight): Waiting) -> Vec<u8> {
    let ring = Item {
        number: 1,
        kind: 9,
        wear: 1,
        weight,
        rent: 5,
        name: LongText::cut(b"golden ring").0,
        short_description: LongText::cut(b"the golden ring").0,
        ..Item::default()
    };
    (0..count).fold(Vec::new(), |file, _| {
        file::add(&file, b"Somebody", to.as_bytes(), 0, &ring).unwrap()
    })
}

fn some_deed(g: &mut Source) -> Deed {
    let who = *g.pick(&[0, 0, 0, 1, 2, GOD, RAT]);
    match g.int(0..=39) {
        0..=18 => {
            let what = *g.pick(&[
                "ring", "ring", "ring", "ring", "2.ring", "purse", "crown", "",
            ]);
            let to = *g.pick(&[
                "dan", "dan", "dan", "dan", "Dan", "eve", "ann", "ben", "ben", "cid", "zeus",
                "zeus", "rat", "nobody", "",
            ]);
            let link = *g.pick(&[" ", " ", " to "]);
            Deed::Does(who, Mails::Post, format!(" {what}{link}{to}").into())
        }
        19..=26 => Deed::Does(who, Mails::Receive, Vec::new()),
        27 | 28 => Deed::Does(who, Mails::Check, Vec::new()),
        29 | 30 => Deed::Does(who, Mails::Comes, Vec::new()),
        31 => Deed::Disk(g.bool_with(0.5)),
        32 | 33 => Deed::Saves(*g.pick(&[None, Some(InFile::Last), Some(InFile::This)])),
        34 | 35 => Deed::Cut(g.pick(&["ann", "ben", "cid", "dan"]), g.int(1..=400)),
        36 => Deed::Spoil(g.pick(&["ann", "ben", "dan", "dan"])),
        37 => Deed::HasCoins(who, *g.pick(&[0, 499, 500])),
        _ => Deed::Gets(who, some_ware(g)),
    }
}

const OUTCOMES: [&str; 33] = [
    "nothing is asked for",
    "a level is too low",
    "there is no such thing",
    "there is nobody of that name",
    "it costs too much",
    "it has no price or no rent",
    "it is cursed",
    "it is a container",
    "there is something in it",
    "it is too heavy",
    "whoever sends is silent",
    "there is not enough gold",
    "to oneself",
    "it is too strong for them",
    "they are busy",
    "they get it at once",
    "it is stored",
    "it is stored for somebody who is there",
    "enough waits for them",
    "it cannot be stored",
    "nothing waits",
    "a shape gets nothing",
    "she hands it over",
    "somebody has too much",
    "it cannot be written down",
    "how many wait",
    "somebody comes and letters wait",
    "somebody comes and nothing waits",
    "half a letter goes",
    "letters are damaged",
    "a shape sends something",
    "whoever has it first is saved first",
    "the save of who receives may not last",
];

fn covers(events: &[Event], deed: &Deed) {
    let words = [
        ("nothing is asked for", "Huh? The command is SEND"),
        ("a level is too low", "not high enough level"),
        ("there is no such thing", "Hmmmm, you have no"),
        ("there is nobody of that name", "who are you trying to kid"),
        ("it costs too much", "way to valuable"),
        ("it has no price or no rent", "I cannot deliver that"),
        ("it is cursed", "CURSED"),
        ("it is a container", "cannot mail a container"),
        ("there is something in it", "there is something in that"),
        ("it is too heavy", "puff of smoke"),
        ("whoever sends is silent", "in a silence zone!"),
        ("there is not enough gold", "have enough money"),
        ("to oneself", "to yourself?"),
        ("it is too strong for them", "is WAY to powerful"),
        ("they are busy", "such a good time to deliver"),
        ("they get it at once", "in a screech of dust"),
        ("it is stored", "melts into the earth"),
        (
            "it is stored for somebody who is there",
            "a package waiting in storage",
        ),
        ("enough waits for them", "has enough waiting"),
        ("it cannot be stored", "unable to store mail"),
        ("nothing waits", "nothing in storage for you"),
        ("a shape gets nothing", "would not know you like this"),
        ("she hands it over", "She hands you"),
        ("somebody has too much", "put it on the floor"),
        ("it cannot be written down", "cannot write down"),
    ];
    let texts: Vec<String> = events.iter().filter_map(text).collect();
    let is_read = |words: &str| texts.iter().any(|text| text.contains(words));
    for (outcome, words) in words {
        cover(is_read(words), outcome);
    }
    let waits = is_read("items waiting in storage");
    let does = |what| matches!(deed, Deed::Does(_, does, _) if *does == what);
    cover(does(Mails::Check) && waits, "how many wait");
    cover(
        does(Mails::Comes) && waits,
        "somebody comes and letters wait",
    );
    cover(
        does(Mails::Comes) && !waits,
        "somebody comes and nothing waits",
    );
    let sends = matches!(deed, Deed::Does(RAT, Mails::Post, _));
    let is_sent = is_read("in a screech of dust") || is_read("melts into the earth");
    cover(sends && is_sent, "a shape sends something");
    let saved: Vec<_> = events
        .iter()
        .filter(|event| matches!(event, Event::Saved(..)))
        .collect();
    let first = saved.len() == 2 && is_read("in a screech of dust");
    cover(first, "whoever has it first is saved first");
}

fn text(event: &Event) -> Option<String> {
    match event {
        Event::Read(_, text) => Some(text.to_string()),
        _ => None,
    }
}

/// The letters in this folder, by their names.
fn letters_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    for name in PEOPLE.iter().chain(&AWAY).chain(&["nobody"]) {
        if let Ok(file) = fs::read(path(folder, name)) {
            all.insert(format!("mail/{name}"), file);
        }
    }
    all
}

fn path(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("mail/{}/{name}.mail", &name[..1]))
}

/// While these folders are there, no new file can be.
fn set_disk(folder: &Path, is_full: bool) {
    for name in PEOPLE.iter().chain(&AWAY) {
        let new = path(folder, name).with_extension("mail.tmp");
        match (is_full, new.is_dir()) {
            (true, false) => fs::create_dir(new).unwrap(),
            (false, true) => fs::remove_dir(new).unwrap(),
            _ => {}
        }
    }
}

/// Compare the reports of mail.c in order with what the players read. The two
/// fake disks fail with different system messages when installing saves.
fn mail_events(mut events: Vec<Event>) -> Vec<Event> {
    events.retain(|event| {
        let Event::Log(text) = event else { return true };
        let text = text.to_string();
        let mail = [
            " SENDS ",
            " sends ",
            " just mailed ",
            " tried to mail ",
            "ERROR UNABLE TO write_mail",
            "Invalid Magic Numero",
            "half a letter",
            " is lost",
        ];
        mail.iter().any(|key| text.contains(key))
    });
    events
}

/// After anything that somebody does with letters, everybody has read the same in both servers, the same
/// players were saved in the same order, everybody has the same things and coins, and the letters are the
/// same, byte for byte. That is so for letters that are damaged, and while nothing can be written, as
/// well.
#[test]
fn everybody_reads_the_same_of_letters() {
    let mut server = Server::new(program());
    let goods = goods();
    let cases = |g: &mut Source| {
        let scene = some_scene(g);
        let coins: Vec<u32> = PEOPLE
            .iter()
            .map(|_| *g.pick(&[499, 1000, 5000, 5000, 50_000]))
            .collect();
        let wares: Vec<_> = (0..g.int(3..=14))
            .map(|_| (*g.pick(&[0, 0, 0, 1, 2, GOD, RAT]), some_ware(g)))
            .collect();
        let deeds: Vec<_> = (0..g.int(6..=24)).map(|_| some_deed(g)).collect();
        (scene, (coins, wares, some_waiting(g)), deeds)
    };
    reaches(&OUTCOMES, 600, cases, |(scene, begins_with, deeds)| {
        let (coins, wares, letters) = begins_with;
        let folder = with_folders();
        let mut ours = in_both(&mut server, &scene, &goods, &folder);
        // What somebody in a shape has is with that, and nothing with their own body, which nobody can
        // reach. When they come back that has it: suite/effects/bodies.rs, suite/players/bodies.rs.
        let hand_of = |who: usize| {
            let shape = &scene.land.characters[RAT];
            let is_in_it = shape.shape_of == Some(who) && shape.body & ACT_POLYSELF != 0;
            if is_in_it { RAT } else { who }
        };
        for (who, coins) in coins.into_iter().enumerate() {
            let who = hand_of(who);
            server.has_coins(who, coins);
            ours.has_coins(who, coins);
        }
        for (who, ware) in &wares {
            let who = hand_of(*who);
            server.carries(who, ware);
            ours.carries(who, ware);
        }
        for one in letters {
            let file = waiting(one);
            fs::write(path(&folder, one.0), &file).unwrap();
            ours.mail.files.all.insert(format!("mail/{}", one.0), file);
        }
        for deed in &deeds {
            match deed {
                Deed::Does(who, does, argument) => {
                    // A body that waits for its player does nothing.
                    let waits = scene.land.characters[RAT].shape_of == Some(*who);
                    let who = if waits { RAT } else { *who };
                    let we = ours.mails(who, *does, argument);
                    let logged = |words: &str| {
                        let is = |event: &Event| matches!(event, Event::Log(text) if text.to_string().contains(words));
                        we.iter().any(is)
                    };
                    cover(logged("half a letter"), "half a letter goes");
                    cover(logged("Invalid Magic Numero"), "letters are damaged");
                    let they = server.mails(who, *does, argument);
                    covers(&they, deed);
                    let words = "cannot write down";
                    let is_refused = they.iter().filter_map(text).any(|it| it.contains(words));
                    let may_not_last = ours.mail.cannot_save == Some(InFile::This);
                    cover(
                        is_refused && may_not_last,
                        "the save of who receives may not last",
                    );
                    assert_eq!(mail_events(we), mail_events(they), "{deed:?}");
                }
                Deed::Disk(is_full) => {
                    ours.mail.files.is_full = *is_full;
                    set_disk(&folder, *is_full);
                }
                Deed::Saves(cannot) => {
                    ours.mail.cannot_save = *cannot;
                    server.has_a_disk(cannot.is_none());
                }
                Deed::Cut(name, bytes) => change(&mut ours, &folder, name, |file| {
                    file.truncate(file.len().saturating_sub(*bytes));
                }),
                Deed::Spoil(name) => change(&mut ours, &folder, name, |file| {
                    if let Some(first) = file.first_mut() {
                        *first = b'9';
                    }
                }),
                Deed::Gets(who, ware) => {
                    let who = hand_of(*who);
                    server.carries(who, ware);
                    ours.carries(who, ware);
                }
                Deed::HasCoins(who, coins) => {
                    let who = hand_of(*who);
                    server.has_coins(who, *coins);
                    ours.has_coins(who, *coins);
                }
            }
            assert_eq!(ours.wares(), server.wares(), "after {deed:?}");
            let mut letters = ours.mail.files.all.clone();
            letters.retain(|name, _| name.starts_with("mail/"));
            assert_eq!(letters, letters_in(&folder), "after {deed:?}");
        }
        fs::remove_dir_all(folder).unwrap();
    });
}

/// For the letters of anybody.
fn with_folders() -> PathBuf {
    let folder = scratch("letters");
    for letter in 'a'..='z' {
        fs::create_dir_all(folder.join(format!("mail/{letter}"))).unwrap();
    }
    folder
}

/// The scene in both servers, with a disk that works, and with saves of those who are away.
fn in_both<'a>(server: &mut Server, scene: &'a Scene, goods: &Goods, folder: &Path) -> Ours<'a> {
    let mut ours = Ours::with_goods(scene, goods);
    server.lay_out(scene);
    server.has_a_disk(true);
    server.stocks(goods, folder);
    server.chances(1);
    ours.chances(1);
    for name in AWAY {
        server.is_saved_as(name);
        ours.is_saved_as(name);
    }
    ours
}

/// Something becomes of the letters of somebody while nobody looks.
fn change(ours: &mut Ours, folder: &Path, name: &str, with: impl Fn(&mut Vec<u8>)) {
    if let Some(file) = ours.mail.files.all.get_mut(&format!("mail/{name}")) {
        with(file);
        fs::write(path(folder, name), file).unwrap();
    }
}

/// Ann and Ben, who is in the game or not, and a ring that Ann carries.
fn with_a_ring(ben: bool) -> Scene {
    let person = |words: &str| Character {
        room: Some(0),
        words: words.into(),
        name: words.into(),
        level: 40,
        position: STANDING,
        ..Character::default()
    };
    Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![person("ann"), person(if ben { "ben" } else { "cid" })],
            ..Land::default()
        },
        connections: vec![Some(0), Some(1)],
        ..Scene::default()
    }
}

/// What costs 100, and an elf can carry.
const RING: Ware = Ware {
    number: 1,
    cost: 100,
    weight: 1,
    kind: 9,
    level: 0,
    flags: 0,
    values: [0; 4],
};

/// Ann has a ring and 1000 coins, or the rat has, in which she is, and sends the ring to Dan. If she
/// cannot be saved then, it is in the letter and in her last save, and the log says so. What the rat had
/// was never in a save.
#[test]
fn whatever_is_in_a_letter_and_a_save_is_told() {
    let mut server = Server::new(program());
    let goods = goods();
    let as_ann = with_a_ring(false);
    let mut as_rat = as_ann.clone();
    let mut rat = Character {
        body: ACT_ISNPC,
        shape_of: Some(0),
        ..as_rat.land.characters[1].clone()
    };
    (rat.words, rat.name) = ("rat".into(), "a brown rat".into());
    as_rat.land.characters.push(rat);
    as_rat.connections = vec![Some(1), Some(2)];
    as_rat.land.ask_monsters();
    let told = "In two files until ann can be saved: what went to the letters of dan.";
    for (scene, who, can_be_saved, wanted) in [
        (&as_ann, 0, true, None),
        (&as_ann, 0, false, Some(told)),
        (&as_rat, 2, false, None),
    ] {
        let folder = with_folders();
        let mut ours = in_both(&mut server, scene, &goods, &folder);
        server.has_a_disk(can_be_saved);
        ours.mail.cannot_save = (!can_be_saved).then_some(InFile::Last);
        server.has_coins(who, 1000);
        ours.has_coins(who, 1000);
        server.carries(who, &RING);
        ours.carries(who, &RING);
        let here = ours.mails(who, Mails::Post, b" ring dan");
        let theirs = server.mails(who, Mails::Post, b" ring dan");
        for events in [&here, &theirs] {
            let line = |event: &Event| match event {
                Event::Log(line) => Some(line.to_string()).filter(|line| line.contains("files")),
                _ => None,
            };
            let lines: Vec<_> = events.iter().filter_map(line).collect();
            assert_eq!(lines, Vec::from_iter(wanted), "{events:?}");
        }
        assert_eq!(mail_events(here), mail_events(theirs));
        let has = &ours.wares()[who];
        assert_eq!(
            (has.0, has.1.len()),
            (500, 0),
            "they have paid, and sent it"
        );
        let save = ours.mail.files.all.get("save/ann");
        assert_eq!(save.is_some(), can_be_saved);
        if let Some(save) = save {
            let save = Save::decode(save).unwrap();
            assert_eq!((save.points.gold, save.objects.len()), (500, 0));
        }
        fs::remove_dir_all(folder).unwrap();
    }

    // An online handoff precedes the two saves. Even a refusal leaves the
    // ring with Ben and Ann has paid. Only a refused second save warns.
    let online = with_a_ring(true);
    for (which, file) in [(1, "save/ben"), (2, "save/ann")] {
        let folder = with_folders();
        let mut ours = in_both(&mut server, &online, &goods, &folder);
        server.has_coins(0, 1000);
        ours.has_coins(0, 1000);
        server.has_coins(1, 41);
        ours.has_coins(1, 41);
        server.carries(0, &RING);
        ours.carries(0, &RING);
        server.refuses_one_save(which);
        ours.mail.files.fault = Some(Fault::Fails(file.into()));
        let theirs = server.mails(0, Mails::Post, b" ring ben");
        let here = ours.mails(0, Mails::Post, b" ring ben");
        let held = ours.wares();
        assert_eq!(held, server.wares(), "refused save {which}");
        assert_eq!((held[0].0, held[0].1.len(), held[1].1.len()), (500, 0, 1));
        assert!(!theirs.contains(&Event::Saved(0, false)));
        assert_eq!(theirs.contains(&Event::Saved(1, false)), which == 2);
        let files = &ours.mail.files.all;
        assert!(!files.contains_key("save/ann"));
        assert_eq!(files.contains_key("save/ben"), which == 2);
        if let Some(ben) = files.get("save/ben") {
            assert_eq!(Save::decode(ben).unwrap().objects.len(), 1);
        }
        for events in [&here, &theirs] {
            let warned = events.iter().any(|e| {
                matches!(e, Event::Log(line) if line.to_string().contains("In two files until "))
            });
            assert_eq!(warned, which == 2, "{events:?}");
        }
        assert_eq!(
            mail_events(here),
            mail_events(theirs),
            "refused save {which}"
        );
        fs::remove_dir_all(folder).unwrap();
    }

    // One mail replacement reports failure. Exercise both actual outcomes
    // and count the ring even when both games give the same answer.
    for went in [false, true] {
        let folder = with_folders();
        let mut ours = in_both(&mut server, &as_ann, &goods, &folder);
        server.has_coins(0, 1000);
        ours.has_coins(0, 1000);
        server.has_coins(1, 41);
        ours.has_coins(1, 41);
        server.carries(0, &RING);
        ours.carries(0, &RING);
        server.reports_a_failed_post(went);
        ours.mail.files.fault = Some(Fault::SwapReported("mail/dan".into(), went));
        let theirs = server.mails(0, Mails::Post, b" ring dan");
        let ours_said = ours.mails(0, Mails::Post, b" ring dan");
        assert_eq!(
            mail_events(ours_said),
            mail_events(theirs),
            "swapped={went}"
        );
        let ours_has = ours.wares();
        assert_eq!(ours_has, server.wares(), "swapped={went}");
        let letter = match fs::read(path(&folder, "dan")) {
            Ok(bytes) => Some(bytes),
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => None,
            Err(why) => panic!("read the synthetic mailbox: {why}"),
        };
        assert_eq!(letter.as_ref(), ours.mail.files.all.get("mail/dan"));
        let waiting = file::read(letter.as_deref().unwrap_or_default()).unwrap();
        let (coins, bag) = &ours_has[0];
        let count = waiting.letters.len();
        fs::remove_dir_all(folder).unwrap();
        assert_eq!(count, usize::from(went));
        assert_eq!(bag.len() + count, 1, "swapped={went}");
        assert_eq!(*coins, if went { 500 } else { 1000 });
    }
}

/// The disk has the new file, and only its folder may still be as it was. Then there is one ring as well:
/// a letter that is there was sent, and whoever gives a ring to somebody whose save may be gone some day
/// has it in their last one.
#[test]
fn a_file_that_is_there_is_no_file_that_is_not() {
    let goods = goods();
    let mut paid = Vec::new();
    for ben in [false, true] {
        let scene = with_a_ring(ben);
        let mut ours = Ours::with_goods(&scene, &goods);
        ours.is_saved_as("ben");
        ours.has_coins(0, 1000);
        ours.carries(0, &RING);
        let file = if ben { "save/ben" } else { "mail/ben" };
        ours.mail.files.fault = Some(Fault::IsNotFlushed(file.into()));
        let before = ours.mail.files.all.clone();
        let events = ours.mails(0, Mails::Post, b" ring ben");
        let files = &ours.mail.files;
        assert_ne!(files.all.get(file), before.get(file), "{events:?}");
        assert!(files.all.contains_key(file));
        let [ann, other] = &ours.wares()[..] else {
            panic!("two people")
        };
        assert_eq!((ann.0, ann.1.len()), (500, 0));
        assert_eq!(other.1.len(), usize::from(ben));
        // Whoever has sent a letter is saved without the ring, and whoever gave it to somebody is not.
        let saved = |who| events.contains(&Event::Saved(who, false));
        assert_eq!([saved(0), saved(1)], [!ben, ben]);

        // Her ordinary save after posting is the same in both scenes.
        // The second scene refuses confirmation before saving her.
        if !ben {
            paid = files.all["save/ann"].clone();
        }
        let mut paired = Ours::with_goods(&scene, &goods);
        paired.is_saved_as("ben");
        paired.has_coins(0, 1000);
        paired.carries(0, &RING);
        paired.mail.check_pair = true;
        let dispatched = paired.mails(0, Mails::Post, b" ring ben");
        assert!(!paired.mail.check_pair, "{dispatched:?}");
        assert_eq!(
            paired.mail.at_delivery,
            Some((500, 0)),
            "at delivery, online={ben}"
        );
        // The paired save is one operation. Everybody still reads the
        // same messages as when the two files are written separately.
        let read = |event: &&Event| matches!(event, Event::Read(..));
        assert!(
            dispatched
                .iter()
                .filter(read)
                .eq(events.iter().filter(read)),
            "{dispatched:?} beside {events:?}"
        );
        assert_eq!(paired.wares(), ours.wares());
        assert_eq!(paired.mail.files.all["save/ann"], paid);
        assert_eq!(paired.mail.files.all[file], files.all[file]);
        if !ben {
            // His letter is still there when the unlink itself is refused.
            let here = with_a_ring(true);
            let mut back = Ours::with_goods(&here, &goods);
            back.mail.files = ours.mail.files.clone();
            back.mail.files.fault = Some(Fault::Fails(file.into()));
            let denied = back.mails(1, Mails::Receive, b"");
            assert_eq!(back.mail.at_collection, Some((0, 0)), "refused collection");
            let tells = |events: &[Event], words: &str| {
                events
                    .iter()
                    .filter_map(text)
                    .any(|line| line.contains(words))
            };
            assert!(tells(&denied, "cannot write down"));
            assert!(!tells(&denied, "She hands you") && !tells(&denied, "POP!"));
            assert!(back.mail.files.all.contains_key(file), "{denied:?}");
            assert!(back.wares()[1].1.is_empty());
            // Only the directory flush fails now. The only copy is in his save.
            back.mail.files.fault = Some(Fault::IsNotFlushed(file.into()));
            let got = back.mails(1, Mails::Receive, b"");
            assert_eq!(back.mail.at_collection, Some((0, 1)), "accepted collection");
            assert!(tells(&got, "She hands you") && tells(&got, "POP!"));
            assert!(!tells(&got, "cannot write down"));
            assert!(!back.mail.files.all.contains_key(file), "{got:?}");
            let saved = Save::decode(&back.mail.files.all["save/ben"]).unwrap();
            assert_eq!(saved.objects.len(), 1, "{got:?}");
            assert_eq!(back.wares()[1].1.len(), 1);
            restart_with_both(
                &ours.mail.files.all["save/ben"],
                &ours.mail.files.all["save/ann"],
                &ours.mail.files.all[file],
                &back.mail.files.all["save/ben"],
            );
            restart_with_a_letter(
                &ours.mail.files.all["save/ben"],
                &ours.mail.files.all["save/ann"],
                &ours.mail.files.all[file],
                &back.mail.files.all["save/ben"],
            );
            let again = back.mails(1, Mails::Receive, b"");
            assert!(tells(&again, "nothing in storage"));
            assert!(!tells(&again, "She hands you") && !tells(&again, "POP!"));
            assert_eq!(back.wares()[1].1.len(), 1, "{again:?}");
        }
    }

    // As in the two orcs in the gifts story, the second item goes to
    // somebody else. The first pair must have finished before it moves.
    let mut scene = with_a_ring(true);
    let cid = with_a_ring(false).land.characters.pop().unwrap();
    scene.land.characters.push(cid);
    scene.connections.push(Some(2));
    for (held, stops, refused) in [
        (false, false, false),
        (false, false, true),
        (false, true, false),
        (true, false, false),
    ] {
        use game::world::live::Place::Carried;

        let mut game = Ours::with_goods(&scene, &goods);
        for _ in 0..2 {
            game.carries(0, &RING);
        }
        let [ann, ben, cid] = [0, 1, 2].map(|i| game.land.characters[i]);
        let rings: Vec<_> = game.land.world.items_in(Carried(ann)).collect();
        assert_eq!(rings.len(), 2);
        game.mail.check_pair = !refused;
        game.mail.stop_at_pair = stops;
        game.mail.cannot_save = refused.then_some(InFile::Last);
        let next = game::player::saving::handing(&mut game, |game, hands| {
            hands.give(game, rings[0], ben).unwrap();
            game.mail.held = held;
            hands.give(game, rings[1], cid)
        });
        let interrupted = held || stops;
        assert_eq!(game.mail.held, interrupted);
        assert_eq!(next.is_err(), interrupted);
        assert_eq!(game.land.world.place(rings[0]), Some(Carried(ben)));
        let keeps = if interrupted { ann } else { cid };
        assert_eq!(game.land.world.place(rings[1]), Some(Carried(keeps)));
        if interrupted {
            assert!(game.mail.files.all.is_empty());
        }
    }
}

/// A restore can mix a newer crash copy of an earlier player with
/// a pending transfer. Use explicit times so the order is unambiguous.
fn other_image(lib: &Path, name: &str, bytes: &[u8], earlier: &[&Path]) -> PathBuf {
    let at = |file: &Path, seconds| {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
            .unwrap();
    };
    let other = lib.join("panic.d").join(name);
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::write(&other, bytes).unwrap();
    for file in earlier {
        at(file, 1000);
    }
    at(&other, 2000);
    other
}

/// Interrupt the same collection twice. The second restart sees exactly
/// what it could see if the mailbox unlink failed to reach the disk.
fn restart_with_a_letter(old: &[u8], sender: &[u8], letter: &[u8], delivered: &[u8]) {
    use game::save::FileName;
    use machine::install::{collection::Receipt, ready};
    use rules::install::Disk;
    use tw::runtime::recover_saves;

    let root = scratch("receiving");
    let lock = tw::runtime::DirLock::acquire(&root).unwrap();
    let lib = root.join("lib");
    let ben = FileName::of(b"BeN").unwrap();
    assert_eq!(ben.as_str(), "ben");
    assert_eq!(ben.letter(), "b");
    assert_eq!(ben.mail(), "mail/b/ben.mail");
    let player = machine::install::Place::of_player(&lib, ben.as_str());
    let letters = lib.join(ben.mail());
    fs::create_dir_all(player.name.parent().unwrap()).unwrap();
    fs::create_dir_all(letters.parent().unwrap()).unwrap();
    fs::write(&player.name, old).unwrap();
    fs::write(&letters, letter).unwrap();
    let stage = || {
        let mut disk = Receipt::for_player(&lib, &ben);
        disk.create().unwrap();
        disk.write(delivered).unwrap();
        disk.flush().unwrap();
        assert!(!player.new.exists());
        assert!(ready(&lib).is_err());
        disk
    };
    let pending = lib.join("players.d/.receiving-ben");
    drop(stage());
    let short = &letter[..letter.len() - 1];
    let invalid_tail = [letter, b"unreadable"].concat();
    for (case, lost) in [
        ("empty", &b""[..]),
        ("ended", short),
        ("bad", b"unreadable"),
        ("damaged tail", invalid_tail.as_slice()),
    ] {
        assert!(!file::read(lost).is_ok_and(|found| !found.letters.is_empty()));
        fs::write(&letters, lost).unwrap();
        for _ in 0..2 {
            let Err(why) = recover_saves(&root) else {
                panic!(
                    "discarded the receipt for {case} mailbox, preserved {}, previous save {}",
                    pending.try_exists().unwrap(),
                    fs::read(&player.name).unwrap() == old
                );
            };
            assert_eq!(
                why.to_string(),
                "finishing an interrupted collection of letters: no complete letter for collection"
            );
            assert!(ready(&lib).is_err());
            assert_eq!(fs::read(&pending).unwrap(), delivered);
            assert_eq!(fs::read(&player.name).unwrap(), old);
            assert_eq!(fs::read(&letters).unwrap(), lost);
        }
    }
    fs::write(&letters, letter).unwrap();
    recover_saves(&root).expect("a repaired mailbox keeps its letter");
    ready(&lib).unwrap();
    assert!(!pending.try_exists().unwrap());
    assert_eq!(fs::read(&player.name).unwrap(), old);
    assert_eq!(fs::read(&letters).unwrap(), letter);

    // Collection counts whole envelopes. An older item can be damaged,
    // a final letter incomplete, or the private save still being written.
    let mut earlier = file::add(&[], b"Cid", b"oldname", -1, &Item::default()).unwrap();
    let at = earlier.len() - file::read(&earlier).unwrap().letters[0].item.len();
    earlier[at] ^= 0xff;
    assert!(game::save::read_item(&earlier[at..]).is_err());
    for (case, bytes) in [
        ("older enclosure", [earlier.as_slice(), letter].concat()),
        ("unfinished tail", [letter, b"3054"].concat()),
        ("unfinished save", letter.to_vec()),
    ] {
        fs::write(&letters, &bytes).unwrap();
        drop(stage());
        if case == "unfinished save" {
            fs::write(&pending, b"cut").unwrap();
        }
        recover_saves(&root).unwrap_or_else(|why| panic!("refused {case}: {why}"));
        ready(&lib).unwrap();
        assert!(!pending.try_exists().unwrap());
        assert_eq!(fs::read(&player.name).unwrap(), old);
        assert_eq!(fs::read(&letters).unwrap(), bytes);
    }

    drop(stage());
    let _ = recover_saves(&root).unwrap();
    ready(&lib).unwrap();
    assert_eq!(fs::read(&player.name).unwrap(), old);
    assert_eq!(fs::read(&letters).unwrap(), letter);

    let mut disk = stage();
    disk.swap().unwrap();
    disk.flush_folder().unwrap();
    assert!(ready(&lib).is_err());
    // No other candidate may supersede this save after cleanup.
    // A link proves which file moved, never that it still contains his save.
    for (fault, bytes) in [("truncated", &b"cut"[..]), ("another player", sender)] {
        fs::write(&pending, bytes).unwrap();
        assert_eq!(fs::read(&player.name).unwrap(), bytes);
        for _ in 0..2 {
            let Err(why) = recover_saves(&root) else {
                panic!(
                    "collected against {fault}, mailbox present {}, receipt present {}",
                    letters.try_exists().unwrap(),
                    pending.try_exists().unwrap()
                );
            };
            assert!(
                why.to_string()
                    .starts_with("finishing an interrupted collection of letters:")
            );
            assert!(why.to_string().contains("invalid player save for transfer"));
            assert!(ready(&lib).is_err());
            assert_eq!(fs::read(&pending).unwrap(), bytes);
            assert_eq!(fs::read(&player.name).unwrap(), bytes);
            assert_eq!(fs::read(&letters).unwrap(), letter);
        }
    }
    fs::write(&pending, delivered).unwrap();
    // Ben's installed save is still the evidence for taking his letter.
    // Do not turn a second handover into two unrelated player writes.
    use machine::install::handover::{self, Target};
    use rules::install::collection::Owner;
    let ann = machine::install::Place::of_player(&lib, "ann");
    fs::create_dir_all(ann.name.parent().unwrap()).unwrap();
    fs::write(&ann.name, sender).unwrap();
    let mut gets_it = Save::decode(sender).unwrap();
    assert!(gets_it.objects.is_empty());
    gets_it.objects = Save::decode(delivered).unwrap().objects;
    assert_eq!(gets_it.objects.len(), 1);
    let next = gets_it.encode();
    let give_back = || {
        let to = FileName::of(b"Ann").unwrap();
        handover::deliver(&lib, Target::Player, &ben, &to, old, &next)
    };
    let why = give_back().expect_err("a gift replaced the receipt for taking a letter");
    let handover::Blocked::Checking(why) = why else {
        panic!("a second transfer started while the first was pending");
    };
    assert_eq!(
        why.to_string(),
        "a collection needs recovery before startup"
    );
    assert_eq!(fs::read(&ann.name).unwrap(), sender);
    assert_eq!(fs::read(&player.name).unwrap(), delivered);
    assert_eq!(fs::read(&pending).unwrap(), delivered);
    assert_eq!(fs::read(&letters).unwrap(), letter);
    let crash = other_image(&lib, "ben", old, &[&player.name]);
    for competing in [
        crash,
        player.new.clone(),
        player.name.with_extension("bak"),
        player.name.with_extension("mended"),
    ] {
        if !competing.try_exists().unwrap() {
            fs::write(&competing, old).unwrap();
        }
        for _ in 0..2 {
            if let Err(why) = recover_saves(&root) {
                assert!(
                    why.to_string()
                        .starts_with("finishing an interrupted collection of letters:")
                );
                assert!(ready(&lib).is_err());
                assert_eq!(fs::read(&pending).unwrap(), delivered);
                assert_eq!(fs::read(&player.name).unwrap(), delivered);
                assert_eq!(fs::read(&letters).unwrap(), letter);
                assert_eq!(fs::read(&competing).unwrap(), old);
            } else {
                let after = fs::read(&player.name).unwrap();
                let held = Save::decode(&after).unwrap().objects.len();
                panic!(
                    "collected across a conflict: {held} items, mailbox present {}",
                    letters.try_exists().unwrap()
                );
            }
        }
        fs::remove_file(competing).unwrap();
    }
    other_image(&lib, "ann", sender, &[&ann.name]);
    // With the installed save and an old mailbox both visible, restart
    // must finish that transfer, never hand out the letter a second time.
    for pass in 0..2 {
        let settled = recover_saves(&root).expect("a separate player can still recover");
        assert_eq!(settled.crash_saves.len(), usize::from(pass == 0));
        assert_eq!(fs::read(&ann.name).unwrap(), sender);
        ready(&lib).unwrap();
        assert_eq!(fs::read(&player.name).unwrap(), delivered);
        assert_eq!(
            fs::read(&letters).unwrap_err().kind(),
            std::io::ErrorKind::NotFound
        );
    }
    // The mailbox went before the receipt. An unrelated replacement
    // of the player has left the receipt as the only readable save.
    fs::hard_link(&player.name, &pending).unwrap();
    fs::remove_file(&player.name).unwrap();
    fs::write(&player.name, b"cut").unwrap();
    for _ in 0..2 {
        let Err(why) = recover_saves(&root) else {
            panic!(
                "unsettled collection admitted, last save present {}",
                pending.try_exists().unwrap()
            );
        };
        assert!(
            why.to_string()
                .starts_with("finishing an interrupted collection of letters:")
        );
        assert!(why.to_string().contains("unexpected delivery receipt"));
        assert!(ready(&lib).is_err());
        assert_eq!(fs::read(&pending).unwrap(), delivered);
        assert_eq!(fs::read(&player.name).unwrap(), b"cut");
        assert!(!letters.try_exists().unwrap());
    }
    // With the installed link intact, that same interrupted removal is safe.
    fs::remove_file(&player.name).unwrap();
    fs::hard_link(&pending, &player.name).unwrap();
    recover_saves(&root).expect("a published save settles without a mailbox");
    ready(&lib).unwrap();
    assert_eq!(fs::read(&player.name).unwrap(), delivered);
    assert!(!pending.try_exists().unwrap());
    assert!(!letters.try_exists().unwrap());
    let done = give_back().expect("the letter no longer owns the save");
    assert_eq!(done.owner, Owner::Transferred);
    assert!(done.prepared.is_none() && done.first.is_none());
    for _ in 0..2 {
        let _ = recover_saves(&root).unwrap();
        ready(&lib).unwrap();
        assert_eq!(fs::read(&ann.name).unwrap(), next);
        assert_eq!(fs::read(&player.name).unwrap(), old);
        assert!(!letters.try_exists().unwrap());
    }
    drop(lock);
    fs::remove_dir_all(root).unwrap();
}

/// The same single ring, either in the other player's hand or waiting
/// in a letter. Exercise the real recovery and then allow a later save.
fn restart_with_both(old: &[u8], giving: &[u8], letter: &[u8], delivered: &[u8]) {
    use game::save::FileName;
    use machine::install::handover::{self, Target};
    use machine::install::{Place as SaveFile, ready};
    use rules::install::collection::Owner;
    use tw::runtime::recover_saves;

    let after = Save::decode(giving).unwrap();
    assert!(after.objects.is_empty());
    assert_eq!(after.points.gold, 500);
    let mut before = after;
    before.points.gold = 1000;
    before.objects = Save::decode(delivered).unwrap().objects;
    assert_eq!(before.objects.len(), 1);
    let before = before.encode();
    let ann = FileName::of(b"Ann").unwrap();
    let ben = FileName::of(b"Ben").unwrap();

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Cut {
        Draft,
        BothStaged,
        EarlierLetters,
        OtherPayer,
        OtherReader,
        Recipient,
        Retiring,
        Ordinary,
    }
    use Cut::*;
    let mut admitted = Vec::new();
    for (kind, tag, getting) in [
        (Target::Letters, "mail", letter),
        (Target::Player, "save", delivered),
    ] {
        for cut in [
            Draft,
            BothStaged,
            EarlierLetters,
            OtherPayer,
            OtherReader,
            Recipient,
            Retiring,
            Ordinary,
        ] {
            if cut == EarlierLetters && matches!(kind, Target::Player) {
                continue;
            }
            let root = scratch("two-files");
            let lock = tw::runtime::DirLock::acquire(&root).unwrap();
            let lib = root.join("lib");
            let players = lib.join("players.d");
            let mut giver = SaveFile::of_player(&lib, ann.as_str());
            let player = SaveFile::of_player(&lib, ben.as_str());
            let (folder, target) = match kind {
                Target::Player => (players.clone(), player.name.clone()),
                Target::Letters => (lib.join("mail"), lib.join(ben.mail())),
            };
            for path in [&giver.name, &player.name, &target] {
                fs::create_dir_all(path.parent().unwrap()).unwrap();
            }
            fs::write(&giver.name, &before).unwrap();
            fs::write(&player.name, old).unwrap();
            let mut mailbox = Vec::new();
            if cut == EarlierLetters {
                // A whole old letter may contain an unreadable item. It
                // stays byte for byte. An unfinished one is left behind.
                let first = file::add(&[], b"Cid", b"oldname", -1, &Item::default()).unwrap();
                mailbox.extend_from_slice(&first);
                let item = file::read(&first).unwrap().letters[0].item;
                let at = first.len() - item.len();
                mailbox[at] ^= 0xff;
                assert!(game::save::read_item(&mailbox[at..]).is_err());
                fs::write(&target, [mailbox.as_slice(), b"3054"].concat()).unwrap();
                mailbox.extend_from_slice(getting);
            }
            let getting = if cut == EarlierLetters {
                mailbox.as_slice()
            } else {
                getting
            };
            if cut == Ordinary {
                let done = handover::deliver(&lib, kind, &ann, &ben, giving, getting).unwrap();
                assert_eq!(done.owner, Owner::Transferred);
                assert!(done.prepared.is_none() && done.first.is_none());
            } else {
                let state = if cut == Draft { "draft" } else { "kept" };
                let receipt = players.join(format!(".giving-{state}-{tag}-ann-ben"));
                let staged = folder.join(".incoming");
                fs::write(&receipt, giving).unwrap();
                fs::write(&staged, getting).unwrap();
                let a = giver.name.with_extension("giving");
                let b = target.with_extension("giving");
                fs::hard_link(&receipt, &a).unwrap();
                fs::hard_link(&staged, &b).unwrap();
                if matches!(cut, Recipient | Retiring) {
                    fs::rename(&b, &target).unwrap();
                }
                if cut == Retiring {
                    fs::rename(&a, &giver.name).unwrap();
                    fs::remove_file(&staged).unwrap();
                }
                assert!(ready(&lib).is_err());
                let refuses = |case: &str, reason: &str| {
                    for _ in 0..2 {
                        let Err(why) = recover_saves(&root) else {
                            panic!(
                                "admitted {case} during {tag}, receipt present {}",
                                receipt.try_exists().unwrap()
                            );
                        };
                        let why = why.to_string();
                        assert!(
                            why.starts_with("finishing an interrupted transfer between two files:")
                        );
                        assert!(why.contains(reason), "{case}: {why}");
                        assert!(ready(&lib).is_err());
                    }
                };
                if cut == BothStaged {
                    let damaged = |role: &str, file: &Path, valid: &[u8], wrong: &[u8]| {
                        for bytes in [&b"cut"[..], wrong] {
                            fs::write(file, bytes).unwrap();
                            let other = file == staged.as_path() && bytes == wrong;
                            let case = if other { "other recipient" } else { role };
                            refuses(case, "invalid player save for transfer");
                            assert_eq!(fs::read(file).unwrap(), bytes);
                            assert_eq!(fs::read(&giver.name).unwrap(), before);
                            assert_eq!(fs::read(&player.name).unwrap(), old);
                            let (sent, received) = if file == receipt.as_path() {
                                (bytes, getting)
                            } else {
                                (giving, bytes)
                            };
                            for path in [&receipt, &a] {
                                assert_eq!(fs::read(path).unwrap(), sent);
                            }
                            for path in [&staged, &b] {
                                assert_eq!(fs::read(path).unwrap(), received);
                            }
                            if matches!(kind, Target::Letters) {
                                assert!(!target.try_exists().unwrap());
                            }
                        }
                        fs::write(file, valid).unwrap();
                    };
                    damaged("bad sender", &receipt, giving, delivered);
                    if matches!(kind, Target::Player) {
                        damaged("bad recipient", &staged, delivered, giving);
                    } else {
                        // Only the final letter was added by this delivery.
                        let read = file::read(getting).unwrap();
                        let [one] = read.letters.as_slice() else {
                            panic!("one new letter")
                        };
                        let (item, _) = game::save::read_item(one.item).unwrap();
                        let mut damaged = getting.to_vec();
                        let at = damaged.len() - one.item.len();
                        damaged[at] ^= 0xff;
                        let mut short = getting.to_vec();
                        short.pop().unwrap();
                        // The old reader accepts a space in place of leading zero.
                        // A new delivery always writes ten decimal digits.
                        let mut spaced = getting.to_vec();
                        let size = at - b"0000000000\n".len();
                        assert_eq!(spaced[size], b'0');
                        spaced[size] = b' ';
                        assert_eq!(file::read(&spaced).unwrap().letters, read.letters);
                        for (reason, image) in [
                            ("short envelope", short),
                            ("changed length field", spaced),
                            ("bad enclosed item", damaged),
                            (
                                "wrong letter writer",
                                file::add(&[], b"Cid", b"ben", 0, &item).unwrap(),
                            ),
                            (
                                "wrong mailbox",
                                file::add(&[], b"Ann", b"cid", 0, &item).unwrap(),
                            ),
                        ] {
                            fs::write(&staged, &image).unwrap();
                            refuses(reason, "invalid interrupted letter");
                            assert_eq!(fs::read(&receipt).unwrap(), giving);
                            assert_eq!(fs::read(&giver.name).unwrap(), before);
                            assert_eq!(fs::read(&staged).unwrap(), image);
                            assert!(!target.try_exists().unwrap());
                        }
                        // This previous letter even has the same two names.
                        // A truncation exactly on its boundary still loses the new one.
                        let prior = file::add(&[], b"Ann", b"ben", 73, &Item::default()).unwrap();
                        fs::write(&target, &prior).unwrap();
                        // Another well-formed earlier letter of the same length.
                        let other = file::add(&[], b"Ann", b"ben", 74, &Item::default()).unwrap();
                        assert_eq!(other.len(), prior.len());
                        for (reason, image) in [
                            ("absent last letter", prior.clone()),
                            (
                                "overwritten earlier letter",
                                [other.as_slice(), getting].concat(),
                            ),
                            (
                                "two new letters",
                                [prior.as_slice(), getting, getting].concat(),
                            ),
                        ] {
                            fs::write(&staged, &image).unwrap();
                            refuses(reason, "invalid interrupted letter");
                            assert_eq!(fs::read(&receipt).unwrap(), giving);
                            assert_eq!(fs::read(&giver.name).unwrap(), before);
                            assert_eq!(fs::read(&staged).unwrap(), image);
                            assert_eq!(fs::read(&target).unwrap(), prior);
                        }
                        fs::remove_file(&target).unwrap();
                        fs::write(&staged, getting).unwrap();
                    }
                }
                if matches!(kind, Target::Letters) && matches!(cut, Recipient | Retiring) {
                    // After either swap, even a correctly linked public
                    // file can have lost the end of its promised letter.
                    let cut_off = &getting[..getting.len() - 1];
                    fs::write(&target, cut_off).unwrap();
                    refuses("already published", "invalid interrupted letter");
                    assert_eq!(fs::read(&target).unwrap(), cut_off);
                    assert_eq!(fs::read(&receipt).unwrap(), giving);
                    fs::write(&target, getting).unwrap();
                }
                if cut == Recipient {
                    // Neither the private delivery alias nor the intended primary.
                    fs::remove_file(&target).unwrap();
                    refuses("lost recipient link", "unexpected delivery receipt");
                    assert_eq!(fs::read(&a).unwrap(), giving);
                    assert!(!b.try_exists().unwrap());
                    if matches!(kind, Target::Letters) {
                        assert_eq!(fs::read(&player.name).unwrap(), old);
                    }
                    assert!(!target.try_exists().unwrap());
                    assert_eq!(fs::read(&staged).unwrap(), getting);
                    assert_eq!(fs::read(&receipt).unwrap(), giving);
                    assert_eq!(fs::read(&giver.name).unwrap(), before);
                    fs::hard_link(&staged, &target).unwrap();
                }
                if cut == Retiring {
                    // The private destination can be gone now, but not the primary.
                    fs::remove_file(&target).unwrap();
                    refuses("missing final delivery", "unexpected delivery receipt");
                    for path in [&staged, &a, &b] {
                        assert!(!path.try_exists().unwrap());
                    }
                    if matches!(kind, Target::Letters) {
                        assert_eq!(fs::read(&player.name).unwrap(), old);
                    }
                    assert_eq!(fs::read(&receipt).unwrap(), giving);
                    assert_eq!(fs::read(&giver.name).unwrap(), giving);
                    assert!(!target.try_exists().unwrap());
                    fs::write(&target, getting).unwrap();
                }
                if matches!(cut, OtherPayer | OtherReader) {
                    let (name, old_bytes) = if cut == OtherPayer {
                        ("ann", &before[..])
                    } else {
                        ("ben", old)
                    };
                    let crash = other_image(
                        &lib,
                        name,
                        old_bytes,
                        &[&receipt, &staged, &player.name, &giver.name],
                    );
                    if cut == OtherPayer || matches!(kind, Target::Player) {
                        let result = recover_saves(&root);
                        if let Err(why) = result {
                            assert!(why.to_string().starts_with(
                                "finishing an interrupted transfer between two files:"
                            ));
                            assert!(ready(&lib).is_err());
                            for file in [&receipt, &a] {
                                assert_eq!(fs::read(file).unwrap(), giving);
                            }
                            for file in [&staged, &b] {
                                assert_eq!(fs::read(file).unwrap(), getting);
                            }
                            assert_eq!(fs::read(&giver.name).unwrap(), before);
                            assert_eq!(fs::read(&player.name).unwrap(), old);
                            assert_eq!(fs::read(&crash).unwrap(), old_bytes);
                            fs::remove_file(crash).unwrap();
                        } else {
                            let carried = |file: &Path| {
                                let data = fs::read(file).unwrap();
                                Save::decode(&data).unwrap().objects.len()
                            };
                            let received = match kind {
                                Target::Player => carried(&target),
                                Target::Letters => {
                                    let data = fs::read(&target).unwrap();
                                    game::mail::file::read(&data).unwrap().letters.len()
                                }
                            };
                            admitted.push((tag, name, carried(&giver.name) + received));
                            drop(lock);
                            fs::remove_dir_all(&root).unwrap();
                            continue;
                        }
                    }
                }
            }
            let settled = recover_saves(&root).expect("an unrelated save must not block a mailbox");
            if cut == OtherReader && matches!(kind, Target::Letters) {
                // A delivery to the mailbox does not reserve Ben's player save.
                assert_eq!(settled.crash_saves.len(), 1);
            }
            ready(&lib).unwrap();
            let sent = cut != Draft;
            let bytes = fs::read(&giver.name).unwrap();
            assert_eq!(bytes, if sent { giving } else { &before });
            if sent {
                assert_eq!(fs::read(&target).unwrap(), getting);
            } else {
                assert_eq!(fs::read(&player.name).unwrap(), old);
                assert_eq!(
                    fs::read(lib.join(ben.mail())).unwrap_err().kind(),
                    std::io::ErrorKind::NotFound
                );
            }
            let mut later = Save::decode(&bytes).unwrap();
            later.points.gold += 1;
            let later = later.encode();
            let _ = giver.install(&later).unwrap();
            let _ = recover_saves(&root).unwrap();
            ready(&lib).unwrap();
            assert_eq!(fs::read(&giver.name).unwrap(), later);
            drop(lock);
            fs::remove_dir_all(root).unwrap();
        }
    }
    assert!(
        admitted.is_empty(),
        "mixed restore admitted (destination, save, copies): {admitted:?}"
    );
}

/// The delay here belongs to the observer. The full payment and handoff in
/// between use ordinary game code. Both player files, or player and letters,
/// must already be correct before a delayed proposal is offered.
fn delayed_at_post(online: bool, together: bool, previous: usize) {
    use game::player::saving::IN_THE_GAME;

    let scene = with_a_ring(online);
    let mut game = Ours::with_goods(&scene, &goods());
    game.is_saved_as("ben");
    game.has_coins(0, 1000);
    game.has_coins(1, 41);
    game.carries(0, &RING);
    let who = game.land.characters[previous];
    let earlier = game::player::save(&mut game.land.world, who, IN_THE_GAME, NOW.0)
        .unwrap()
        .save;
    assert_eq!(earlier.save().items.len(), usize::from(previous == 0));
    game.mail.check_pair = together;
    let sent = game.mails(0, Mails::Post, b" ring ben");
    assert_eq!(game.mail.at_delivery.is_some(), together, "{sent:?}");
    let before = game.mail.files.clone();
    let ann = Save::decode(&before.all["save/ann"]).unwrap();
    assert_eq!((ann.points.gold, ann.objects.len()), (500, 0));
    if online {
        let ben = Save::decode(&before.all["save/ben"]).unwrap();
        assert_eq!((ben.points.gold, ben.objects.len()), (41, 1));
        assert!(!before.all.contains_key("mail/ben"));
    } else {
        let mail = file::read(&before.all["mail/ben"]).unwrap();
        assert_eq!(mail.letters.len(), 1);
    }
    let live = game.wares();
    assert_eq!((live[0].0, live[0].1.len()), (500, 0));
    assert_eq!(live[1].1.len(), usize::from(online));
    let refused = earlier.install(&mut game.land.world, &mut game.mail.files);
    assert!(
        game.mail.files == before,
        "the older image changed the delivery"
    );
    let failed = refused.expect_err("the completed post supersedes the earlier save");
    assert_eq!(failed.file, InFile::Last);
    assert!(matches!(failed.why, game::save::Why::Pending));
    assert_eq!(game.wares(), live);
    let fresh = game::player::save(&mut game.land.world, who, IN_THE_GAME, NOW.0).unwrap();
    let _ = fresh
        .save
        .install(&mut game.land.world, &mut game.mail.files)
        .unwrap();
    let key = ["save/ann", "save/ben"][previous];
    let now = Save::decode(&game.mail.files.all[key]).unwrap();
    assert_eq!(now.objects.len(), previous);
    assert_eq!(now.points.gold, [500, 41][previous]);
}

#[test]
fn post_to_a_live_player_supersedes_both_earlier_saves() {
    delayed_at_post(true, false, 0);
    delayed_at_post(true, false, 1);
}

#[test]
fn paired_post_to_a_live_player_supersedes_both_earlier_saves() {
    delayed_at_post(true, true, 0);
    delayed_at_post(true, true, 1);
}

#[test]
fn the_senders_prior_image_must_not_recreate_a_posted_item() {
    delayed_at_post(false, false, 0);
    delayed_at_post(false, true, 0);
}

/// A paired gold gift leaves both players' item packs unchanged, so only
/// the delivery's publication revision bump supersedes earlier drafts.
#[test]
fn paired_gold_gift_supersedes_both_earlier_saves() {
    use game::player::saving::IN_THE_GAME;

    for previous in [0, 1] {
        let scene = with_a_ring(true);
        let mut game = Ours::with_goods(&scene, &goods());
        game.is_saved_as("ben");
        game.has_coins(0, 1000);
        game.has_coins(1, 41);
        game.carries(0, &RING);
        let [ann, ben] = [0, 1].map(|i| game.land.characters[i]);
        let who = game.land.characters[previous];
        let earlier = game::player::save(&mut game.land.world, who, IN_THE_GAME, NOW.0)
            .unwrap()
            .save;
        game.mail.check_pair = true;
        game::player::saving::handing(&mut game, |game, hands| {
            hands.pay(game, (ann, ben), 100, false).unwrap();
        });
        assert!(!game.mail.check_pair);
        let before = game.mail.files.clone();
        assert_eq!(
            Save::decode(&before.all["save/ann"]).unwrap().points.gold,
            900
        );
        assert_eq!(
            Save::decode(&before.all["save/ben"]).unwrap().points.gold,
            141
        );
        let failed = earlier
            .install(&mut game.land.world, &mut game.mail.files)
            .expect_err("paired gold delivery supersedes both earlier saves");
        assert_eq!(game.mail.files, before);
        assert_eq!(failed.file, InFile::Last);
        assert!(matches!(failed.why, game::save::Why::Pending));
        let fresh = game::player::save(&mut game.land.world, who, IN_THE_GAME, NOW.0).unwrap();
        let _ = fresh
            .save
            .install(&mut game.land.world, &mut game.mail.files)
            .unwrap();
        let key = ["save/ann", "save/ben"][previous];
        assert_eq!(
            Save::decode(&game.mail.files.all[key]).unwrap().points.gold,
            [900, 141][previous]
        );
    }
}
