//! The world that `game` loads must be the one that the C++ server loads: `drive/world.c` calls
//! what the server calls at a start, and prints all that it then has, and `conformance::world`
//! prints the same of the one in Rust. On the shipped files, on small worlds that Ephyra makes
//! up, and on damaged ones, which must give an error that says where, or the same world.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::Mutex;

use conformance::compile::{self, Build};
use conformance::drive::Program;
use conformance::{repo, scratch, world};
use ephyra::Source;
use game::class::ClassSet;
use game::world::code::{Code, Coded, ItemKind, Named, Sector, Sex, name_of_change};
use game::world::flags::*;
use game::world::number::RoomNumber;
use game::world::template::{self, Files, Loaded, Oddity, Problem, Reference};
use rules::position::Position;

use crate::{cover, reaches};
use small::Lib;

mod deeds;
mod history;
pub(crate) mod live;
mod small;

const SHOPS: &str = "tinyworld.shp";

/// The driver with the objects of this server.
fn driver(build: Build) -> &'static Path {
    static DRIVERS: Mutex<BTreeMap<Build, &'static Path>> = Mutex::new(BTreeMap::new());
    let mut drivers = DRIVERS.lock().unwrap_or_else(|e| e.into_inner());
    drivers
        .entry(build)
        .or_insert_with(|| Box::leak(compile::driver("world", build).into_boxed_path()))
}

/// What came of a start of the C++ server.
struct Original {
    /// What it has, or None if it crashed, ended or never came to an end.
    world: Option<String>,
    /// Whether it chose to stop, and with what code.
    status: ExitStatus,
    /// Whether it wrote more than it may.
    never_ended: bool,
    /// What it said meanwhile.
    log: String,
}

/// Has the C++ server load the world in `lib`, and make copies of everything for these seeds.
fn original(build: Build, lib: &Path, seeds: &[u64], megabytes: u64) -> Original {
    let seeds: Vec<String> = seeds.iter().map(u64::to_string).collect();
    let ran = run(build, lib, &seeds, megabytes);
    // exit(0) is also what it does about a file that it cannot use.
    let done = ran.status.success() && ran.out.contains("\ntotal\t0\t");
    Original {
        world: done.then_some(ran.out),
        status: ran.status,
        never_ended: ran.status.signal() == Some(libc::SIGXFSZ),
        log: ran.log,
    }
}

/// What the driver did and said.
pub struct Ran {
    status: ExitStatus,
    pub out: String,
    pub log: String,
}

/// Runs the driver in `lib`. It may write so many megabytes: when it never ends, it always writes
/// the same.
pub fn run(build: Build, lib: &Path, args: &[String], megabytes: u64) -> Ran {
    let dir = scratch("world");
    let [out, log] = ["out", "log"].map(|name| dir.join(name));
    // In blocks of 512 bytes.
    let status = Command::new("sh")
        .args(["-c", "ulimit -f $0 && exec \"$@\""])
        .arg((megabytes * 2048).to_string())
        .arg(driver(build))
        .args(args)
        .current_dir(lib)
        .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
        .stdin(Stdio::null())
        .stdout(File::create(&out).unwrap())
        .stderr(File::create(&log).unwrap())
        .status()
        .unwrap();
    let mut beginning = Vec::new();
    let file = File::open(&log).unwrap();
    file.take(100_000).read_to_end(&mut beginning).unwrap();
    let ran = Ran {
        status,
        out: String::from_utf8_lossy(&fs::read(&out).unwrap()).into_owned(),
        log: String::from_utf8_lossy(&beginning).into_owned(),
    };
    fs::remove_dir_all(dir).unwrap();
    ran
}

/// The files of a world, in a directory with the name that the server wants.
fn write(lib: &Lib) -> PathBuf {
    let dir = scratch("small-world").join("lib");
    for (name, bytes) in &lib.0 {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    // The server opens programs by way of these.
    for kind in ["mob", "obj", "room", "zone"] {
        fs::create_dir_all(dir.join(format!("progs/{kind}progs"))).unwrap();
    }
    fs::create_dir_all(dir.join("mobprogs")).unwrap();
    dir
}

pub fn delete(lib: PathBuf) {
    fs::remove_dir_all(lib.parent().unwrap()).unwrap();
}

fn files(lib: &Lib) -> Files {
    let mut files = Files::default();
    for (name, bytes) in &lib.0 {
        files.insert(name.clone(), bytes.clone());
    }
    files
}

fn shipped() -> PathBuf {
    repo().join("lib")
}

pub fn load(lib: &Path) -> Loaded {
    template::load(&world::files(lib)).unwrap_or_else(|e| panic!("{}: {e}", lib.display()))
}

/// A copy of the shipped files without the players, for a driver that may do what it likes.
pub fn copy_of_shipped() -> PathBuf {
    let dir = scratch("shipped-world").join("lib");
    for name in world::names(&shipped()) {
        let path = dir.join(&name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(shipped().join(&name), path).unwrap();
    }
    dir
}

/// The lines that differ.
fn differences(cpp: &str, rust: &str) -> Vec<String> {
    /// Lines of the same thing: its name, and each field with its value.
    fn things(text: &str) -> Vec<(&str, Vec<(&str, &str)>)> {
        let mut things: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
        for line in text.lines() {
            let which = line.match_indices('\t').nth(1).unwrap().0;
            let (thing, rest) = (&line[..which], &line[which + 1..]);
            let field = rest.split_once('\t').unwrap();
            match things.last_mut() {
                Some((last, fields)) if *last == thing => fields.push(field),
                _ => things.push((thing, vec![field])),
            }
        }
        things
    }
    let (cpp, rust) = (things(cpp), things(rust));
    let mut wrong = Vec::new();
    if cpp.len() != rust.len() {
        wrong.push(format!("{} things, not {}", rust.len(), cpp.len()));
    }
    for ((thing, theirs), (same, ours)) in cpp.iter().zip(&rust) {
        if thing != same {
            wrong.push(format!("{same}, not {thing}"));
            break;
        }
        if theirs == ours {
            continue;
        }
        let (mut theirs, mut ours) = (theirs.iter(), ours.iter());
        loop {
            match (theirs.next(), ours.next()) {
                (None, None) => break,
                (one, other) if one == other => {}
                (one, other) => {
                    wrong.push(format!("{thing}: {other:?}, not {one:?}"));
                    break;
                }
            }
        }
    }
    wrong
}

#[track_caller]
fn assert_same(cpp: &str, rust: &str) {
    let wrong = differences(cpp, rust);
    let first = &wrong[..wrong.len().min(20)];
    assert!(wrong.is_empty(), "{} differ: {first:#?}", wrong.len());
}

/// Every field of every room, zone, command, shop, program, monster and item, and two monsters
/// and two items of each kind made with the same random numbers.
#[test]
fn the_shipped_world_is_as_in_the_original() {
    let lib = copy_of_shipped();
    let seeds = [1, 20_261_224];
    let cpp = original(Build::Normal, &lib, &seeds, 2_000);
    // Since compat/0172 it says what it cannot read.
    let unread: Vec<&str> = cpp
        .log
        .lines()
        .filter(|line| line.contains("Syntax Error"))
        .collect();
    assert_eq!(unread, Vec::<&str>::new());
    let cpp = cpp.world.unwrap();
    let loaded = load(&lib);
    let rust = world::describe(&loaded.definitions, &seeds);
    assert_same(&cpp, &rust);

    let world = &loaded.definitions;
    let commands: usize = world.zones.iter().map(|zone| zone.commands.len()).sum();
    let programs = &world.programs;
    let old: usize = programs.old.values().map(Vec::len).sum();
    assert_eq!(
        [
            world.zones.len(),
            commands,
            world.rooms.len(),
            world.monsters.len(),
            world.items.len(),
            world.shops.len(),
            old,
        ],
        [150, 17_801, 11_320, 3_148, 2_965, 65, 630]
    );
    delete(lib);
}

/// Numbers that name nothing, lines that say nothing and all else that a builder should look at in
/// the shipped files. The server does something about each of them, and none is changed.
#[test]
fn the_oddities_of_the_shipped_world_are_counted() {
    let files = world::files(&shipped());
    let Loaded { definitions, notes } = template::load(&files).unwrap();
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for note in &notes {
        let kind = match &note.oddity {
            Oddity::Dangling(Reference::Key(_), _) => "Dangling key of a door".to_owned(),
            Oddity::Dangling(Reference::Exit(_), _) => "Dangling exit".to_owned(),
            Oddity::Dangling(reference, _) => format!("Dangling {reference:?}"),
            other => format!("{other:?}")
                .split(['(', ' '])
                .next()
                .unwrap()
                .to_owned(),
        };
        *kinds.entry(kind).or_default() += 1;
    }
    // Every text is ASCII: there is no NotUtf8.
    let expected = [
        ("Again", 2),
        ("Dangling ContainerKey", 42),
        ("Dangling ShopSells", 13),
        ("Dangling Teleport", 3),
        ("Dangling exit", 50),
        ("Dangling key of a door", 368),
        ("LastEntryTwice", 1),
        ("NeverFound", 1),
        ("NoGold", 1),
        ("NoRooms", 1),
        ("RangedInHand", 1),
        ("TooBig", 81),
    ];
    let expected = expected.map(|(kind, count)| (kind.to_owned(), count));
    assert_eq!(kinds, BTreeMap::from(expected));

    // What names nothing keeps the number that the file has.
    let teleport = |room| definitions.rooms[&RoomNumber(room)].teleport.unwrap().to;
    assert_eq!(
        [505, 519, 4329].map(teleport),
        [98, 11_017, 4330].map(RoomNumber)
    );
}

/// Each of the 256 numbers that a code can have stays as it is, and is known if and only if
/// something on the list has it.
#[test]
fn a_code_keeps_every_number() {
    fn check<T: Code + PartialEq + Debug>() {
        for number in i8::MIN..=i8::MAX {
            let coded = Coded::<T>::from_number(number);
            assert_eq!(coded.number(), number);
            let on_the_list: Vec<T> = (T::ALL.iter().copied())
                .filter(|known| known.number() == number)
                .collect();
            assert!(on_the_list.len() <= 1, "{on_the_list:?} are both {number}");
            assert_eq!(coded.known(), on_the_list.first().copied());
        }
        for &known in T::ALL {
            assert_eq!(Coded::from(known).known(), Some(known));
        }
    }
    check::<Sector>();
    check::<ItemKind>();
    check::<Sex>();
    check::<Position>();
}

/// The names and numbers of flags and codes are those of the server's `structs.h`.
#[test]
fn flags_and_codes_are_those_of_the_original() {
    let header = fs::read(repo().join("src/structs.h")).unwrap();
    let header = String::from_utf8_lossy(&header);
    // Without underscores, as some names here have others.
    let plain = |name: &str| name.replace('_', "").to_uppercase();
    let mut defined: BTreeMap<String, u64> = BTreeMap::new();
    for line in header.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("#define") {
            continue;
        }
        let Some(name) = words.next() else { continue };
        let value: String = words.take_while(|word| !word.starts_with("/*")).collect();
        let value = value.split("/*").next().unwrap();
        let value = value.trim_matches(['(', ')']).trim_end_matches(['L', 'U']);
        let number = if let Some(bit) = value.strip_prefix("1<<") {
            bit.parse().ok().map(|bit: u32| 1 << bit)
        } else if let Some(hex) = value.strip_prefix("0x") {
            u64::from_str_radix(hex, 16).ok()
        } else {
            value.parse().ok()
        };
        if let Some(number) = number {
            defined.entry(plain(name)).or_insert(number);
        }
    }
    let mut wrong = Vec::new();
    let mut compared = 0;
    let mut compare = |prefix: &str, name: &str, number: u64| {
        compared += 1;
        let theirs = defined.get(&plain(&format!("{prefix}{name}")));
        if theirs != Some(&number) {
            wrong.push(format!("{prefix}{name}: {number}, not {theirs:?}"));
        }
    };
    macro_rules! flags {
        ($($set:ident $prefix:literal)*) => {$(
            for (name, flag) in $set::NAMES {
                compare($prefix, name, flag.0 as u64);
            }
        )*};
    }
    flags! {
        RoomFlags "" DoorFlags "EX_" TeleportFlags "TELE_" MonsterFlags "ACT_"
        AffectFlags "AFF_" MoreAffectFlags "AFF2_" Immunities "IMM_" ItemFlags "ITEM_"
        WearFlags "ITEM_"
    }
    for sector in Sector::ALL {
        compare("SECT_", &format!("{sector:?}"), sector.number() as u64);
    }
    for kind in ItemKind::ALL {
        let name = match kind {
            ItemKind::DrinkContainer => "DRINKCON".to_owned(),
            kind => format!("{kind:?}"),
        };
        compare("ITEM_", &name, kind.number() as u64);
    }
    assert_eq!(compared, 217);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Every word that `identify` and `stat` have for a flag, a kind, a place or a position is that of
/// the server. So is what they say where it has none: a number behind the last word, one below 0,
/// and a set without flags.
#[test]
fn names_are_those_of_the_original() {
    let mut server = Program::new(&compile::driver("names", Build::Normal));

    fn kinds<T: Named>() -> Vec<&'static str> {
        (i8::MIN..=i8::MAX)
            .map(|number| Coded::<T>::from_number(number).name())
            .collect()
    }
    assert_eq!(server.lines("kinds sector"), kinds::<Sector>());
    assert_eq!(server.lines("kinds item"), kinds::<ItemKind>());
    assert_eq!(server.lines("kinds position"), kinds::<Position>());
    let changes: Vec<_> = (i16::MIN..=i16::MAX).map(name_of_change).collect();
    assert_eq!(server.lines("changes"), changes);

    // As a field of the server has them, and as an item gives them.
    type Names = fn(u64) -> String;
    let sets: [(&str, Names); 12] = [
        ("flags room", |bits| RoomFlags(bits as i64).names()),
        ("flags exit", |bits| DoorFlags(bits as i16).names()),
        ("flags monster", |bits| MonsterFlags(bits).names()),
        ("flags classes", |bits| ClassSet(bits as u16).names()),
        ("flags affected", |bits| AffectFlags(bits).names()),
        ("flags more", |bits| MoreAffectFlags(bits).names()),
        ("flags immune", |bits| Immunities(bits as u32).names()),
        ("flags wear", |bits| WearFlags(bits as i32).names()),
        ("flags item", |bits| ItemFlags(bits).names()),
        ("given affected", names::<AffectFlags>),
        ("given more", names::<MoreAffectFlags>),
        ("given immune", names::<Immunities>),
    ];
    let pure = ItemFlags::PURE_CLASS.0;
    let each = (0..u64::BITS).flat_map(|bit| [1 << bit, 1 << bit | pure]);
    // Each half of the bits together, a quarter, and so on.
    let many = (0..6).map(|half| u64::MAX / ((1 << (1 << half)) + 1));
    for bits in each.chain(many).chain([0, u64::MAX]) {
        for (set, ours) in sets {
            let theirs = server.ask(&format!("{set} {bits}"));
            assert_eq!(ours(bits), theirs, "{set} {bits:#x}");
        }
    }
}

/// Two loads give the same world, and files that nobody asked for change nothing.
#[test]
fn a_world_is_only_what_its_files_say() {
    let mut files = world::files(&shipped());
    let first = template::load(&files).unwrap();
    files.insert("players.d/somebody", b"no player".to_vec());
    let second = template::load(&files).unwrap();
    assert!(first.definitions == second.definitions);
    assert_eq!(first.notes, second.notes);

    // With -s the shop file is skipped. Programs still load, and
    // the flagged shifter begins with the numbers of its ordinary kind.
    // Give the ordinary assignments to flagged kinds that usually keep
    // shops, have no flag, or have no entry at all in the shipped world.
    let mut little = live::with_monsters(&[
        3, 162, 1163, 1505, 1505, 1506, 1808, 2935, 3000, 3003, 3004, 3034, 3040, 3042, 3043, 3044,
        3045, 3161, 3166, 3167, 3169, 3605, 3679, 3680, 3838, 5432, 6813, 6814, 8003, 8005, 8007,
        8023, 16116, 16117, 16118, 31570, 32432,
    ]);
    for (file, bytes) in &mut little.0 {
        if file == "tinyworld.mob" {
            *bytes = String::from_utf8_lossy(bytes)
                .replace("0 0 0 S", "1 0 0 S")
                .into_bytes();
        }
    }
    let lib = write(&little);
    let compare = |how: &str, definitions| {
        let original = run(Build::Normal, &lib, &[how.into(), "7".into()], 20);
        let (_, after) = original.out.split_once("begins\n").unwrap();
        let (theirs, _) = after.split_once("done\n").unwrap();
        // Only the entry reachable by number begins here.
        assert_eq!(theirs.matches("1505 is not found").count(), 1);
        let ours = world::beginners(definitions, 7);
        assert_eq!(ours.len(), theirs.lines().count());
        for (one, expected) in ours.iter().zip(theirs.lines()) {
            assert_eq!(one, expected);
        }
    };
    // main.c allows the directory and address to follow their letters
    // directly. Both spellings should load this same little world.
    let mut folder = std::ffi::OsString::from("-d");
    folder.push(&lib);
    let opt =
        server::options::Options::read(["-s".into(), folder, "-b127.0.0.2".into(), "1025".into()])
            .unwrap();
    let split = server::options::Options::read([
        "-s".into(),
        "-d".into(),
        lib.clone().into_os_string(),
        "-b".into(),
        "127.0.0.2".into(),
        "1025".into(),
    ])
    .unwrap();
    assert_eq!(opt, split);
    assert_eq!(opt.lib, lib);
    assert_eq!(opt.address.octets(), [127, 0, 0, 2]);
    // The directory argument is a path, even if it is not UTF-8.
    use std::os::unix::ffi::OsStrExt;
    let raw = std::ffi::OsStr::from_bytes(b"-ddir\xff");
    let bytes = server::options::Options::read([raw.into(), "1025".into()]).unwrap();
    assert_eq!(bytes.lib.as_os_str().as_bytes(), b"dir\xff");
    let usual = server::options::Options::read(["1025".into()]).unwrap();
    let mut notices = Vec::new();
    let closed =
        server::options::Options::read_with(["-w", "-a", "-w", "1025"].map(Into::into), |line| {
            notices.push(line)
        })
        .unwrap();
    assert_eq!(
        notices,
        [
            "WizLock engaged",
            "Player authorization turned off.",
            "WizLock engaged",
        ]
    );
    assert!(!usual.locked);
    assert!(closed.locked && !closed.asks_gods);
    assert!(!usual.lawful && !usual.count_saves);
    let mut heard = Vec::new();
    let words = ["-p".into(), raw.into(), "-l".into(), "1025".into()];
    let options = server::options::Options::read_with(words, |line| heard.push(line))
        .unwrap()
        .once_listening();
    assert_eq!(
        heard,
        [
            "Loading pfiles and generating logs.\n",
            "Lawful mode selected."
        ]
    );
    assert!(options.lawful && options.count_saves);
    assert_eq!(options.lib, bytes.lib);
    let recorded = server::options::Options::replay(bytes.lib.clone(), &["-p", "-l"]).unwrap();
    assert_eq!(options, recorded);
    for other in [raw, std::ffi::OsStr::new("-b127.0.0.1"), "1025".as_ref()] {
        assert!(server::options::Options::replay(bytes.lib.clone(), &[other]).is_err());
    }
    let disk = server::files::Files::of(&opt.lib);
    let read = disk.of_the_world(usual.specials).unwrap();
    assert!(read.get(SHOPS).is_some());
    compare("begins", template::load(&read).unwrap().definitions);
    let read = disk.of_the_world(opt.specials).unwrap();
    let loaded = template::load(&read).unwrap();
    assert!(read.get(SHOPS).is_none());
    let all = loaded.definitions;
    assert!(!all.programs.monsters.is_empty());
    assert!(all.shops.is_empty());
    compare("plain", all.clone());
    delete(lib);
    let night = server::options::Options::read(["-x", "1025"].map(Into::into)).unwrap();
    let chaos = night.world(template::Definitions::default());
    assert!(chaos.is_chaos_night());
    assert_eq!(chaos.duels(), game::world::live::Duels::Guilds);

    let mut plain = opt.world(all);
    assert!(!plain.is_chaos_night());
    let kind = game::world::number::MonsterNumber(5432);
    let who = plain
        .new_monster(kind, world::NOW, &mut live::Lowest)
        .unwrap();
    let one = plain.character(who).unwrap();
    assert!(one.traits().flags.has(MonsterFlags::SPEC));
    assert!(!game::monsters::procedures::asked(&plain, who));
    assert!(game::monsters::procedures::of(&plain, who).is_none());
    conformance::inventory::behavior::shows_behaviors(
        "world::a_world_is_only_what_its_files_say",
        &[conformance::inventory::behavior::Observation::paired(
            "operator",
            "options",
            "world::a_world_is_only_what_its_files_say",
            "cli:options",
            "startup_flags",
            "world_load_matched",
            "world_load_matched",
        )],
    );
}

// ---- Small worlds ----

/// Small worlds that nobody wrote, with rooms on both sides of each boundary between two zones,
/// ways across it, numbers that name nothing, numbers of too many bits and bytes that are not
/// UTF-8: the C++ server and this one make the same of each.
#[test]
fn small_worlds_are_as_in_the_original() {
    reaches(
        &["two zones", "dangling", "not UTF-8", "too big", "loaded"],
        60,
        small::world,
        |lib| {
            let dir = write(&lib);
            let cpp = original(Build::Normal, &dir, &[7], 20);
            match template::load(&files(&lib)) {
                Ok(Loaded { definitions, notes }) => {
                    let rust = world::describe(&definitions, &[7]);
                    let cpp = cpp.world.as_deref().unwrap_or_else(|| {
                        panic!("the C++ server ended:\n{}", cpp.log);
                    });
                    assert_same(cpp, &rust);
                    boundaries_hold(&definitions);
                    cover(true, "loaded");
                    cover(definitions.zones.len() > 1, "two zones");
                    let any = |is: fn(&Oddity) -> bool| notes.iter().any(|note| is(&note.oddity));
                    cover(any(|o| matches!(o, Oddity::Dangling(..))), "dangling");
                    cover(any(|o| matches!(o, Oddity::NotUtf8(_))), "not UTF-8");
                    cover(any(|o| matches!(o, Oddity::TooBig { .. })), "too big");
                }
                Err(error) => panic!("{error}"),
            }
            delete(dir);
        },
    );
}

/// The room at the end of a zone is in it, and the next one in the next.
fn boundaries_hold(world: &template::Definitions) {
    for (number, room) in &world.rooms {
        let zone = room.zone.0 as usize;
        assert!(number.0 <= world.zones[zone].last_room.0, "{number}");
        assert!(
            world.zones[..zone]
                .iter()
                .all(|zone| number.0 > zone.last_room.0)
        );
    }
}

/// A world with one damage in one file. Either there is an error that says where, and no world,
/// or the world is the one that the C++ server makes of it.
#[test]
fn a_damaged_file_gives_an_error_or_the_world_of_the_original() {
    let damaged = |g: &mut Source| {
        let mut lib = small::world(g);
        let damage = small::damage(g, &mut lib);
        (lib, damage)
    };
    reaches(&["refused", "compared"], 150, damaged, |(lib, damage)| {
        match template::load(&files(&lib)) {
            Err(error) => {
                cover(true, "refused");
                says_where(&lib, &damage, &error);
            }
            Ok(Loaded { definitions, .. }) => {
                let world = world::describe(&definitions, &[7]);
                let dir = write(&lib);
                let cpp = original(Build::Sanitize, &dir, &[7], 20);
                // What it read past the end of its memory is no reference.
                let wrong_memory = cpp.log.contains("AddressSanitizer");
                cover(!wrong_memory, "compared");
                if !wrong_memory {
                    let cpp = cpp.world.unwrap_or_else(|| {
                        panic!("the C++ server ended:\n{}", cpp.log);
                    });
                    assert_same(&cpp, &world);
                }
                delete(dir);
            }
        }
    });
}

/// The letter of a command can be any byte but zero, and is the same one afterwards.
#[test]
fn a_command_keeps_its_letter() {
    let is_one = |byte: &u8| !b"S*\n".contains(byte);
    let commands = (1..=255).filter(is_one).map(|letter| {
        let mut line = b"  0 1 1 1\n".to_vec();
        line[0] = letter;
        line
    });
    let commands = commands.collect::<Vec<_>>().concat();
    let zone = [b"#1\nZone~\n99 30 2\n", &commands[..], b"S\n$~\n"].concat();
    is_as_in_the_original("tinyworld.zon", &|_| zone.clone());
}

/// The server has the name of a monster twice, and one of them is cut off at 4,096 bytes.
#[test]
fn a_name_may_have_any_length_and_empty_lines() {
    // With a space after the closing mark the list keeps a tilde that the name itself loses.
    for (file, name) in [("tinyworld.mob", "wolf"), ("tinyworld.obj", "sword")] {
        is_as_in_the_original(file, &|bytes| {
            std::str::from_utf8(bytes)
                .unwrap()
                .replacen(&format!("{name}~\n"), &format!("{name}~ \n"), 1)
                .into_bytes()
        });
    }
    for length in [4_091, 4_092, 4_093, 4_094, 4_095, 16_000, 20_000] {
        for name in ["{}", "\n{}", "a\n\n\nb\n{}", "{}\na"] {
            let name = name.replace("{}", &"a".repeat(length));
            is_as_in_the_original("tinyworld.mob", &|text| {
                let text = String::from_utf8(text.to_vec()).unwrap();
                text.replacen("wolf~\n", &format!("{name}~\n"), 1)
                    .into_bytes()
            });
        }
    }
}

/// Both servers have room for so much of a function of a program, and leave out one that has more,
/// with all that follow it in the file: patch 0146.
#[test]
fn a_function_may_be_so_long() {
    let functions = |name: usize, parameters: usize, code: usize| {
        let [name, parameters, code] = [name, parameters, code].map(|length| "a".repeat(length));
        format!(">{name} ({parameters}) {{{code}}}\n>f (a) {{ Return(a); }}\n").into_bytes()
    };
    let cases = [
        (functions(254, 3, 3), functions(255, 3, 3)),
        (functions(3, 252, 3), functions(3, 253, 3)),
        (functions(3, 3, 4_093), functions(3, 3, 4_094)),
    ];
    for (longest, too_long) in cases {
        for (text, count) in [(longest, 2), (too_long, 0)] {
            let world = is_as_in_the_original("progs/mobprogs/new.prg", &|_| text.clone());
            assert_eq!(world.matches("\tprogram.name\t").count(), count);
        }
    }
}

/// The same for a line with `#`. The one that has too much is left out alone, and so it was in the
/// server only since patch 0189. A file may end with such a line, without a new one behind it.
#[test]
fn a_line_that_includes_or_defines_may_be_so_long() {
    let define = |name: usize, all: usize| {
        let start = format!("define {}", "x".repeat(name));
        format!("#{start}{}7", " ".repeat(all - start.len() - 1))
    };
    let include = |name: usize| {
        let more = "../include/more";
        // Each . is the directory itself, and so is an empty name.
        let here = "./".repeat((name - more.len()) / 2);
        let slash = "/".repeat((name - more.len()) % 2);
        format!("#include {here}{slash}{more}")
    };
    let cases = [
        (define(3, 4_095), define(3, 4_096), "define.name"),
        (define(3, 4_095), define(3, 20_000), "define.name"),
        (define(254, 300), define(255, 300), "define.name"),
        (include(254), include(255), "program.name\tg"),
        (include(254), include(5_000), "program.name\tg"),
    ];
    for (longest, too_long, field) in cases {
        for (line, count) in [(longest, 1), (too_long, 0)] {
            for text in [format!("{line}\n>f (a) {{ Return(a); }}\n"), line] {
                let functions =
                    text.matches('>').count() + usize::from(field.ends_with('g')) * count;
                let world = with_programs(&with_more(&text));
                assert_eq!(world.matches(&format!("\t{field}")).count(), count);
                assert_eq!(world.matches("\tprogram.name\t").count(), functions);
            }
        }
    }
}

/// The server takes a number for a call if a function has that name, and the constant gets nothing.
/// One damaged byte makes such a name of `f1`. Neither server should give the constant a number.
#[test]
fn a_function_may_be_called_like_a_number() {
    for line in [
        "#define A 1",
        "#define A -1",
        "#define A (1<<3)",
        "#define A (3*1)",
    ] {
        let program =
            |name: &str| format!(">{name} (a, b) {{ Return(a); }}\n{line}\n").into_bytes();
        let world = is_as_in_the_original("progs/mobprogs/new.prg", &|_| program("f1"));
        assert!(world.contains("\tdefine.number\t"), "{line}");

        let mut lib = live::lib();
        let new = lib.0.iter_mut().find(|(name, _)| name.ends_with("new.prg"));
        new.unwrap().1 = program(" 1");
        let dir = write(&lib);
        let cpp = original(Build::Sanitize, &dir, &[1], 20);
        assert!(!cpp.log.contains("ERROR: "), "{}", cpp.log);
        let cpp = cpp.world.unwrap();
        assert!(!cpp.contains("\tdefine.number\t"), "{line}");
        let definitions = template::load(&files(&lib)).unwrap().definitions;
        assert_same(&cpp, &world::describe(&definitions, &[1]));
        delete(dir);
    }
}

/// The files of [`live::lib`] with these programs, each with its name in `progs`, and what the
/// server with the sanitizers makes of them.
fn server_with_programs(programs: &[(&str, &str)]) -> (Lib, String) {
    let mut lib = live::lib();
    for (name, text) in programs {
        let name = format!("progs/{name}.prg");
        lib.0.retain(|(other, _)| *other != name);
        lib.0.push((name, text.as_bytes().to_vec()));
    }
    let dir = write(&lib);
    let cpp = original(Build::Sanitize, &dir, &[1], 20);
    delete(dir);
    assert!(!cpp.log.contains("ERROR: "), "{programs:?}: {}", cpp.log);
    let world = cpp.world;
    let world = world.unwrap_or_else(|| panic!("{programs:?}: {}", cpp.log));
    (lib, world)
}

/// The same, and `game` makes the same of them.
fn with_programs(programs: &[(&str, &str)]) -> String {
    let (lib, cpp) = server_with_programs(programs);
    let definitions = template::load(&files(&lib)).unwrap().definitions;
    assert_same(&cpp, &world::describe(&definitions, &[1]));
    cpp
}

/// A program and one that it can include.
fn with_more(text: &str) -> [(&str, &str); 2] {
    let more = ">g (a) { Return(a); }\n";
    [("mobprogs/new", text), ("include/more", more)]
}

/// A file of programs with something that it includes, and one byte of it another one.
fn with_another_byte(g: &mut Source) -> Vec<u8> {
    let part = *g.pick(&[
        "#include ../include/more",
        "#include nothing",
        "#define ONE 1",
        "#define ONE (1<<2)",
        ">rand_prog(50) { // a } in a comment\n Do(\"a } in quotes\"); }",
        ">speech_prog(hello, a=1)\n{\n if(a) { Do(a); }\n}",
        "words between functions",
        ">f0 (a, b) { Return(a); }",
    ]);
    let more = "#include ../include/more";
    let text = if g.bool() {
        format!("{part}\n{more}\n")
    } else {
        format!("{more}\n{part}\n")
    };
    let mut text = text.into_bytes();
    let at = g.index(text.len());
    let mut others = vec![
        "\0", "#", "$", "~", "S", "9", "-", " ", "\n", ">", "{", "}", "(", "\"", "",
    ];
    if text[at].is_ascii_digit() {
        others.extend(["x", "-1", "50000", "99999999999999999999"]);
    }
    let other = match g.index(others.len() + 1) {
        0 => &[0xff][..],
        n => others[n - 1].as_bytes(),
    };
    text.splice(at..=at, other.iter().copied());
    text
}

/// Rooms with these programs, one each.
fn rooms_with(programs: &[Vec<u8>]) -> Lib {
    let mut lib = live::lib();
    let more = b"#define MORE (1<<3)\n>more(a) { Str(a); }\n";
    lib.0.push(("progs/include/more.prg".into(), more.to_vec()));
    let (mut rooms, mut list) = (String::new(), String::new());
    for (at, program) in programs.iter().enumerate() {
        let number = at + 1;
        rooms += &format!("#{number}\nA~\n~\n0 0 0\nS\n");
        list += &format!("{number} p{number}\n");
        let name = format!("progs/roomprogs/p{number}.prg");
        lib.0.push((name, program.clone()));
    }
    for (name, bytes) in &mut lib.0 {
        match name.as_str() {
            "tinyworld.wld" => *bytes = format!("{rooms}$~\n").into_bytes(),
            "tinyworld.zon" => *bytes = b"#1\nTown~\n999 30 2\nS\n$~\n".to_vec(),
            "progs/roomprog.ini" => *bytes = list.clone().into_bytes(),
            _ => {}
        }
    }
    lib
}

/// Whatever one byte does to a program, both servers read the same. Many of them are the rooms of
/// one world, since the server takes longer to start than to read them.
#[test]
fn a_byte_of_a_program_may_be_another() {
    let programs = ephyra::gens::vec(with_another_byte).len(1..=200);
    let is_read = |program: &Vec<u8>| {
        template::load(&files(&rooms_with(std::slice::from_ref(program)))).is_ok()
    };
    reaches(&["most are read"], 8, programs, |mut programs| {
        let all = programs.len();
        programs.retain(is_read);
        cover(programs.len() * 2 > all, "most are read");
        if programs.is_empty() {
            return;
        }
        let lib = rooms_with(&programs);
        let dir = write(&lib);
        let cpp = original(Build::Sanitize, &dir, &[1], 60);
        delete(dir);
        assert!(!cpp.log.contains("ERROR: "), "{}", cpp.log);
        let definitions = template::load(&files(&lib)).unwrap().definitions;
        let world = cpp.world.unwrap_or_else(|| panic!("{}", cpp.log));
        assert_same(&world, &world::describe(&definitions, &[1]));
    });
}

/// Patch 0233. Without it the server reads a file that includes itself again and again, until it has
/// no more memory for that, and ends when it starts. Such a line is left out now, and so is one in a
/// tenth file that each of the others includes.
#[test]
fn a_file_may_include_itself() {
    // There can be more than one with this name, so each time that a file is read counts.
    let itself = "#include new\n>rand_prog(5) { sit; }\n";
    let other = "#include ../include/other\n>rand_prog(5) { sit; }\n";
    let back = "#include ../mobprogs/new\n>rand_prog(5) { sit; }\n";
    let long: Vec<(String, String)> = (0..12)
        .map(|n| {
            let name = if n == 0 {
                "mobprogs/new".into()
            } else {
                format!("include/f{n}")
            };
            let text = format!(
                "#include ../include/f{}\n>g{n} (a) {{ Return(a); }}\n",
                n + 1
            );
            (name, text)
        })
        .collect();
    let first = |count: usize| -> Vec<(&str, &str)> {
        let files = long[..count].iter();
        files.map(|(name, text)| (&name[..], &text[..])).collect()
    };
    let cases = [
        (vec![("mobprogs/new", itself)], 1),
        (vec![("mobprogs/new", other), ("include/other", back)], 2),
        (first(9), 9),
        (first(10), 10),
        (first(11), 10),
        (first(12), 10),
    ];
    for (programs, count) in cases {
        let world = with_programs(&programs);
        assert_eq!(
            world.matches("\tprogram.name\t").count(),
            count,
            "{programs:?}"
        );
    }
}

/// Spaces behind a line with a `#` do not count, but a tab does, and so do spaces where the file
/// ends without a new line: then no file is found that has them in its name.
#[test]
fn blanks_may_stand_behind_a_line_that_includes() {
    let cases = [
        ("", true, true),
        ("  ", true, false),
        ("\t", false, false),
        (" \t", false, false),
        ("\t ", false, false),
        ("\r", true, true),
    ];
    for (blanks, is_found, is_found_at_the_end) in cases {
        for (end, is_found) in [("\n", is_found), ("", is_found_at_the_end)] {
            let text = format!("#include ../include/more{blanks}{end}");
            let included = with_programs(&with_more(&text))
                .matches("\tprogram.name\tg")
                .count();
            assert_eq!(included, usize::from(is_found), "{text:?}");
        }
    }
}

/// Patch 0222. Without it each of these ends the server when it starts, as no function comes before
/// it. It says what is wrong now, and goes on with the file.
#[test]
fn a_constant_may_be_wrong() {
    // The first ONE has no value. The included file supplies the first name.
    // The second TWO must use its old value, and the final mistake leaves it alone.
    let text = "#define ONE \n#include ../include/more\n#define ONE 1\n\
                #define TWO (ONE*2)\n#define ONE 7\n#define TWO (TWO*2)\n#define TWO price\n#define ONE\n";
    let world = with_programs(&[("mobprogs/new", text), ("include/more", "#define MORE 8\n")]);
    let fields = world
        .lines()
        .filter_map(|line| line.split_once("\tdefine.").map(|(_, field)| field));
    assert_eq!(
        fields.collect::<Vec<_>>(),
        [
            "name\tTWO",
            "number\t4",
            "name\tONE",
            "number\t7",
            "name\tMORE",
            "number\t8"
        ]
    );

    // The server goes on with a value of which only the inside is wrong.
    let cases = [
        ("price", 0),
        ("500 +", 0),
        ("(1<<x)", 1),
        ("(1#<2)", 1),
        ("(1><2)", 1),
        ("-", 0),
        ("-\"a\"", 0),
        ("\"a", 0),
        ("\u{e9}", 0),
    ];
    for (value, count) in cases {
        let text = format!("#define ONE {value}\n#define TWO 2\n>f (a) {{ Return(a); }}\n");
        let world = with_programs(&with_more(&text));
        assert_eq!(
            world.matches("\tdefine.name\tONE").count(),
            count,
            "{value}"
        );
        assert_eq!(world.matches("\tdefine.name\tTWO").count(), 1, "{value}");
        assert_eq!(world.matches("\tprogram.name\tf").count(), 1, "{value}");
    }
}

/// Patch 0229. Without it the server closes the file of each of these twice, and ends when it
/// starts. The programs before the one that it cannot read are those of the monster, and `game` says
/// in which line it is.
#[test]
fn an_older_program_that_cannot_be_read_ends_its_file() {
    let good = ">rand_prog 5\nsay a\n~\n";
    let long = |length: usize| format!(">rand_prog 6\n{}~\n", "\n".repeat(length));
    let cases = [
        // Those that can be read.
        (">rand_prog 6\nsay b\n~\n".into(), 3, None),
        (">\n\n rand_prog 6\nsay b\n~\n".into(), 3, None),
        (">'rand_prog'6\nsay b\n~\n".into(), 3, None),
        (long(4_095), 3, None),
        // And those that cannot.
        (long(4_096), 1, Some(4_100)),
        ("\n".into(), 1, Some(4)),
        ("rand_prog 6\nsay b\n~\n".into(), 1, Some(4)),
        (">sit_prog 6\nsay b\n~\n".into(), 1, Some(4)),
        (">in_file_prog other\n".into(), 1, Some(4)),
        (">'rand_prog 6\nsay b'\n~\n".into(), 1, Some(4)),
    ];
    for (text, count, wrong) in cases {
        let which = &text[..text.len().min(30)];
        let mut lib = live::lib();
        let list = lib
            .0
            .iter_mut()
            .find(|(name, _)| name == "mobprogs/mobprog.ini");
        list.unwrap().1 = b"3 old".to_vec();
        let programs = format!("{good}{text}{good}").into_bytes();
        lib.0.push(("mobprogs/old.prg".into(), programs));
        let dir = write(&lib);
        let cpp = original(Build::Sanitize, &dir, &[1], 20);
        delete(dir);
        assert!(!cpp.log.contains("ERROR: "), "{which:?}: {}", cpp.log);
        let cpp = cpp
            .world
            .unwrap_or_else(|| panic!("{which:?}: {}", cpp.log));
        assert_eq!(
            cpp.matches("\told_program.type").count(),
            count,
            "{which:?}"
        );
        let loaded = template::load(&files(&lib)).unwrap();
        assert_same(&cpp, &world::describe(&loaded.definitions, &[1]));
        let notes = loaded.notes.iter();
        let mut notes = notes.filter(|note| note.place.file == "mobprogs/old.prg");
        assert_eq!(notes.next().map(|note| note.place.line), wrong, "{which:?}");
    }
}

/// Each text of a file may be empty. Before compat/0170 an empty line between two shops ended the
/// server, and so did an item whose extra description has no words.
#[test]
fn any_text_may_be_empty() {
    let cases = [
        ("tinyworld.zon", "Town~", "~"),
        ("tinyworld.wld", "#1\nA~", "#1\n~"),
        ("tinyworld.wld", "0 0 0\nS\n$~", "0 0 0\nE\n~\n~\nS\n$~"),
        (
            "tinyworld.mob",
            "#3\nwolf~\na wolf~\nA wolf.\n~\nGrey.\n~",
            "#3\n~\n~\n~\n~",
        ),
        (
            "tinyworld.obj",
            "#1\nsword~\na sword~\nA sword.~",
            "#1\n~\n~\n~",
        ),
        ("tinyworld.obj", "0 0 0\n#5", "0 0 0\nE\n~\n~\n#5"),
        ("tinyworld.shp", "$~", "~\n$~"),
    ];
    for (file, text, empty) in cases {
        is_as_in_the_original(file, &|bytes| {
            let whole = String::from_utf8(bytes.to_vec()).unwrap();
            assert_eq!(whole.matches(text).count(), 1, "{text:?} in {whole:?}");
            whole.replace(text, empty).into_bytes()
        });
    }
}

/// A kind that is not in order in its file, or is there twice, is not found by its number. So no
/// command of a zone makes one of it or gives it a limit.
#[test]
fn what_is_not_found_has_no_limit() {
    for (file, first, other, hidden) in [
        ("tinyworld.obj", "#1\n", "#9\n", "obj_index\t5"),
        ("tinyworld.obj", "#1\n", "#5\n", "obj_index\t5"),
        ("tinyworld.mob", "#3\n", "#9\n", "mob_index\t4"),
        ("tinyworld.mob", "#3\n", "#4\n", "mob_index\t4"),
        // The first #3 owns the program. A second one gets neither that nor the limit.
        ("tinyworld.mob", "#4\n", "#3\n", "mob_index\t3"),
    ] {
        let mut lib = live::lib();
        for (file, from, to) in [
            (file, first, other),
            // A smaller limit after a larger one still leaves the larger.
            (
                "tinyworld.zon",
                "S\n",
                "O 0 5 6 1\nM 0 4 7 1\nO 0 5 2 1\nM 0 4 1 1\nS\n",
            ),
        ] {
            let (_, bytes) = lib.0.iter_mut().find(|(name, _)| name == file).unwrap();
            let text = String::from_utf8(bytes.clone()).unwrap();
            assert_eq!(text.matches(from).count(), 1, "{from:?} in {text:?}");
            *bytes = text.replace(from, to).into_bytes();
        }
        let world = same_world(&lib);
        assert!(world.contains(&format!("{hidden}\tlimit\t-1\n")), "{file}");
        let other_table = if file == "tinyworld.obj" {
            "mob_index\t4\tlimit\t7\n"
        } else {
            "obj_index\t5\tlimit\t6\n"
        };
        assert!(world.contains(other_table), "{file}");
    }
}

/// A file that breaks off in its last monster or item, at any line of it, in a word and in a text
/// that is too long. Before compat/0172 the server took what its memory held for a text, and read a
/// number at address 0, when it made the first one of that kind.
#[test]
fn a_file_may_break_off_in_a_monster_or_an_item() {
    // One that howls: its record ends with two texts.
    let wolf = "wolf~\na wolf~\nA wolf.\n~\nGrey.\n~\n0 0 0 L 1\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n\
                It howls.~\nSomething howls.~\n";
    let sword = "sword~\na sword~\nA sword.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n";
    let mut wrong = Vec::new();
    for (file, number, record, [made, which_one]) in [
        ("tinyworld.mob", 4, wolf, ["first_mob", "monster 4: "]),
        ("tinyworld.obj", 5, sword, ["exact_obj", "item 5: "]),
    ] {
        let long = "a line\n".repeat(3_000);
        let mut ends = vec![format!("{record}$~\n"), long.clone()];
        // Nothing is missing behind the last text of the monster but its end.
        ends.extend(record.strip_suffix("~\n").map(|all| all.to_owned() + &long));
        ends.extend(
            (0..record.len())
                .filter(|at| *at == 0 || *at == 2 || record[..*at].ends_with('\n'))
                .map(|at| record[..at].to_owned()),
        );
        for (which, end) in ends.iter().enumerate() {
            let mut lib = live::lib();
            let (_, bytes) = lib.0.iter_mut().find(|(name, _)| name == file).unwrap();
            let before = String::from_utf8(bytes.clone()).unwrap();
            let (before, _) = before.split_once(&format!("#{number}\n")).unwrap();
            *bytes = format!("{before}#{number}\n{end}").into_bytes();
            let refused = template::load(&files(&lib)).err();
            let dir = write(&lib);
            let cpp = original(Build::Sanitize, &dir, &[1], 20);
            delete(dir);
            let world = cpp.world.unwrap_or_default();
            // The first one is whole.
            let seen = [
                refused.is_some_and(|error| error.to_string().contains(which_one)),
                world.contains(&format!("\n{made}\t{number}\tunreadable\t1\n")),
                cpp.log
                    .contains(&format!("Syntax Error at Identifier: {number} ")),
            ];
            let harmed = ["Sanitizer", "runtime error"]
                .iter()
                .any(|word| cpp.log.contains(word));
            if seen != [which > 0; 3] || world.is_empty() || harmed {
                let end: String = end.chars().take(80).collect();
                let log = cpp.log.lines().take(8).collect::<Vec<_>>().join("\n  ");
                wrong.push(format!(
                    "{file}, {end:?}: {seen:?}, harmed: {harmed}\n  {log}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// With another text in one of its files, the world is the one that the C++ server makes of it.
/// Gives all that is in it.
fn is_as_in_the_original(file: &str, other: &dyn Fn(&[u8]) -> Vec<u8>) -> String {
    let mut lib = live::lib();
    let changed = lib.0.iter_mut().find(|(name, _)| name == file);
    let bytes = &mut changed.expect("this file").1;
    let other = other(bytes);
    assert_ne!(*bytes, other);
    *bytes = other;
    same_world(&lib)
}

/// What both servers make of these files.
fn same_world(lib: &Lib) -> String {
    let dir = write(lib);
    let cpp = original(Build::Normal, &dir, &[1], 20).world.unwrap();
    let definitions = template::load(&files(lib)).unwrap().definitions;
    assert_same(&cpp, &world::describe(&definitions, &[1]));
    delete(dir);
    cpp
}

/// What a keeper says is a format for `sprintf` in the C++ server. A file where one of them asks for
/// something that nobody gives it is refused here, and the error names its line.
#[test]
fn a_keeper_says_only_what_they_know() {
    /// The messages of the first shop are in this line and the six behind it.
    const FIRST: usize = 14;
    let shops = fs::read(repo().join("lib").join(SHOPS)).unwrap();
    for line in FIRST..FIRST + 7 {
        let mut lib = live::lib();
        let mut lines: Vec<_> = shops.split(|byte| *byte == b'\n').collect();
        assert!(lines[line - 1].starts_with(b"%s "), "{line}");
        lines[line - 1] = b"%s has %s~";
        lib.0.retain(|(name, _)| name != SHOPS);
        lib.0.push((SHOPS.to_owned(), lines.join(&b'\n')));
        let error = template::load(&files(&lib)).expect_err("two names");
        assert_eq!(error.problem, Problem::NoSuchPlace, "{error}");
        assert_eq!((&error.place.file[..], error.place.line), (SHOPS, line));
    }
}

/// The file and the line of an error are there, and a file that is not there is named.
fn says_where(lib: &Lib, damage: &small::Damage, error: &template::LoadError) {
    let place = &error.place;
    let file = lib.0.iter().find(|(name, _)| *name == place.file);
    let Some((_, bytes)) = file else {
        assert_eq!(error.problem, Problem::NoFile, "{error}");
        assert_eq!(place.file, damage.file, "{error}");
        return;
    };
    let lines = bytes.split_inclusive(|byte| *byte == b'\n').count();
    assert!(
        (1..=lines + 1).contains(&place.line),
        "{error}: {lines} lines"
    );
    assert!(
        error
            .to_string()
            .starts_with(&format!("{}:{}", place.file, place.line))
    );
}

/// A room that no zone has, in a world with as many zones as the table of the C++ server has room
/// for. That server finds no zone for it without looking behind the table (patch 0084), and keeps
/// the half of the room that it has read. Here there is no world.
#[test]
fn a_room_behind_the_last_zone_is_refused() {
    let mut lib = live::lib();
    for (name, bytes) in &mut lib.0 {
        if name == "tinyworld.zon" {
            let zones = (0..100).map(|i| format!("#{i}\nZone {i}~\n{} 30 2\nS\n", i + 9));
            *bytes = (zones.collect::<String>() + "$~\n").into_bytes();
        } else if name == "tinyworld.wld" {
            let text = String::from_utf8(bytes.clone()).unwrap();
            *bytes = text.replace("#2\n", "#109\n").into_bytes();
        }
    }
    let error = template::load(&files(&lib)).unwrap_err();
    let place = "tinyworld.wld:10, room 109";
    assert_eq!(
        error.to_string(),
        format!("{place}: it is behind the last zone")
    );
    let dir = write(&lib);
    let cpp = original(Build::Sanitize, &dir, &[], 20);
    assert!(!cpp.log.contains("AddressSanitizer"), "{}", cpp.log);
    assert!(
        cpp.log.contains("Room 109 is outside of any zone."),
        "{}",
        cpp.log
    );
    let world = cpp.world.unwrap();
    assert!(world.contains("\nroom\t109\tname\tB\n"), "{world}");
    delete(dir);
}

/// A `~` ends a text of a monster also when space stands behind it (patch 0086), as in the shipped
/// record of the receptionist 10210.
#[test]
fn space_may_stand_behind_the_end_of_a_text() {
    let mut lib = live::lib();
    for (name, bytes) in &mut lib.0 {
        if name == "tinyworld.mob" {
            let text = String::from_utf8(bytes.clone()).unwrap();
            *bytes = text.replace("a wolf~\n", "a wolf~ \n").into_bytes();
        }
    }
    let dir = write(&lib);
    let cpp = original(Build::Normal, &dir, &[1], 20).world.unwrap();
    for monster in [3, 4] {
        let line = format!("\nfirst_mob\t{monster}\tplayer.short_descr\ta wolf\n");
        assert!(cpp.contains(&line), "{cpp}");
    }
    let definitions = template::load(&files(&lib)).unwrap().definitions;
    assert_same(&cpp, &world::describe(&definitions, &[1]));
    delete(dir);
}

/// What is too long for the memory of the server is cut after the last line that fits, and what is
/// behind it in the file is read as before. Before patch 0157 the text of a room ended the server.
#[test]
fn a_text_that_is_too_long_is_cut_off() {
    // A line has 4 bytes in memory, where `\n\r` is behind it. 4,092 bytes fit, with their end.
    let line = "ab\n";
    for (lines, end, kept) in [
        (1_022, "abcd", 1_023),
        (1_022, "abcde", 1_022),
        (3_000, "", 1_023),
    ] {
        let text = format!("B~\n{}{end}~\n", line.repeat(lines));
        let mut lib = live::lib();
        let rooms = lib.0.iter_mut().find(|(name, _)| name == "tinyworld.wld");
        let bytes = &mut rooms.unwrap().1;
        *bytes = String::from_utf8(bytes.clone())
            .unwrap()
            .replace("B~\n~\n", &text)
            .into_bytes();
        let dir = write(&lib);
        let cpp = original(Build::Sanitize, &dir, &[1], 20).world.unwrap();
        let definitions = template::load(&files(&lib)).unwrap().definitions;
        let mut rooms = definitions.rooms.values();
        let room = rooms.find(|room| room.name.to_string() == "B").unwrap();
        let text = std::str::from_utf8(room.description.as_bytes()).unwrap();
        assert_eq!(text.matches("ab").count(), kept);
        assert_same(&cpp, &world::describe(&definitions, &[1]));
        delete(dir);
    }
}

/// A cleric is promised at least 25, 50 and 100 points by their three greater healing spells (patch
/// 0094). The levels are those where the dice give about as much on average.
#[test]
fn a_healing_spell_gives_the_least_that_it_promises() {
    let dir = write(&live::lib());
    let args = ["heal", "500", "20", "25", "30", "40"].map(str::to_owned);
    let ran = run(Build::Normal, &dir, &args, 20);
    delete(dir);
    let (_, said) = ran.out.split_once("heal\n").unwrap();
    let mut wrong = Vec::new();
    for line in said.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let promised = match words[0] {
            "serious" => 25,
            "critic" => 50,
            _ => 100,
        };
        if words[2].parse::<i32>().unwrap() < promised {
            wrong.push(line);
        }
    }
    assert_eq!(said.lines().count(), 12, "{said}\n{}", ran.log);
    assert!(wrong.is_empty(), "{wrong:?} of {said}");
}

/// In front of the tables of monsters and items is an entry for what is of no kind, and has place
/// -1 (patch 0112): with the number that stands for none, and nothing else. So it is in the shipped
/// world, in a small one, and in one with as many items as the table has room for after it grew.
/// Nothing can be made of that kind.
#[test]
fn what_is_of_no_kind_has_an_entry_of_its_own() {
    let expected: String = ["mob_index", "obj_index"]
        .iter()
        .flat_map(|table| {
            [
                ("place", "0"),
                ("name", ""),
                ("limit", "-1"),
                ("number", "0"),
                ("loaded", "0"),
                ("progtypes", "0"),
                ("func", "0"),
                ("proto", "0"),
                ("made", "0"),
            ]
            .map(|(field, value)| format!("{table}\t-1\t{field}\t{value}\n"))
        })
        .collect();
    let mut full = live::lib();
    for (name, bytes) in &mut full.0 {
        if name == "tinyworld.obj" {
            let text = String::from_utf8(bytes.clone()).unwrap();
            let sword = text.strip_suffix("$~\n").unwrap();
            let (_, sword) = sword.split_once("#5\n").unwrap();
            // Two are there. The table has room for 1500, and then for 50 more.
            let more: String = (6..6 + 1_548).map(|n| format!("#{n}\n{sword}")).collect();
            *bytes = text.replace("$~\n", &(more + "$~\n")).into_bytes();
        }
    }
    for lib in [copy_of_shipped(), write(&live::lib()), write(&full)] {
        let ran = run(Build::Sanitize, &lib, &["none".into()], 100);
        delete(lib);
        assert!(!ran.log.contains("AddressSanitizer"), "{}", ran.log);
        let (_, said) = ran.out.rsplit_once("\nnone\n").unwrap();
        assert_eq!(said, expected);
    }
}

/// What the C++ server does about a damaged file.
#[derive(Debug, PartialEq)]
enum Does {
    /// Reads or writes memory that is not its own, or that it gave back.
    WrongMemory,
    /// Never comes to an end.
    NeverEnds,
    /// Ends, or crashes.
    Ends,
    /// Reports this problem and exits with an error.
    Refuses(&'static str),
    /// Starts with whatever it has by then.
    GoesOn,
}

/// Damaged world files. Check each outcome of the C++ server, including its refusal of an
/// impossible direction. Rust must report the location and cause in every case.
#[test]
fn what_the_original_cannot_read_is_an_error_that_says_where() {
    let cases: &[(&str, &str, &str, &str, Does)] = &[
        (
            "tinyworld.wld",
            "#2\n",
            "#20\n",
            "10, room 20: it is behind the last zone",
            Does::GoesOn,
        ),
        (
            "tinyworld.wld",
            "D0",
            "D6",
            "5, room 1: a direction cannot be 6",
            Does::Refuses("room 1: a direction cannot be 6"),
        ),
        // The file breaks off in a text, and in a room.
        (
            "tinyworld.wld",
            "B~\n~\n0 0 0\nS\n$~\n",
            "B",
            "11, room 2: the file ends in a text",
            Does::GoesOn,
        ),
        (
            "tinyworld.wld",
            "B~\n~\n0 0 0\nS\n$~\n",
            "B~\n~\n0 0 0\n",
            "14, room 2: the file ends in a room",
            Does::GoesOn,
        ),
        (
            "tinyworld.wld",
            "B~\n~\n0 0 0\n",
            "B~\n~\n0 0\n",
            "13, room 2: no number for the sector",
            Does::GoesOn,
        ),
        // A zone without its S, a command without its last number, a zone without one, and none.
        (
            "tinyworld.zon",
            "M 0 3 2 1\nS\n$~\n",
            "M 0 3 2 1\n",
            "5, zone 0: the file ends in the commands of a zone",
            Does::WrongMemory,
        ),
        (
            "tinyworld.zon",
            "M 0 3 2 1\n",
            "M 0 3 2\n",
            "4, zone 0: no number for the third number of a command",
            Does::WrongMemory,
        ),
        (
            "tinyworld.zon",
            "9 30 2\n",
            "9 30\n",
            "3, zone 0: no number for the reset mode",
            Does::GoesOn,
        ),
        (
            "tinyworld.zon",
            "#1\nTown~\n9 30 2\nM 0 3 2 1\nS\n",
            "",
            "1: a zone should be here",
            Does::GoesOn,
        ),
        // A kind of record that does not exist, and dice without a d.
        (
            "tinyworld.mob",
            "0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n#4",
            "0 0 0 Q\n#4",
            "8, monster 3: one of the letters S, A, B, N and L should be here",
            Does::GoesOn,
        ),
        (
            "tinyworld.mob",
            "1d1+4 1d2+0\n10 50\n8 8 0\n#4",
            "1 1d2+0\n10 50\n8 8 0\n#4",
            "9, monster 3: a d should be here",
            Does::GoesOn,
        ),
        // The next item is taken for the last line of this one.
        (
            "tinyworld.obj",
            "0 0 0\n#5",
            "#5",
            "9, item 1: no number for the level",
            Does::GoesOn,
        ),
        // The number of what is no kind of item, in a save and in the game.
        (
            "tinyworld.obj",
            "#5\n",
            "#-1\n",
            "10, item -1: the number of a kind cannot be -1",
            Does::GoesOn,
        ),
        (
            "tinyworld.mob",
            "#4\n",
            "#-4\n",
            "12, monster -4: the number of a kind cannot be -4",
            Does::GoesOn,
        ),
        // Shops without an end.
        (
            "tinyworld.shp",
            "$~\n",
            "",
            "1: the file ends in a text",
            Does::NeverEnds,
        ),
        (
            "mobprogs/mobprog.ini",
            "3 none",
            "wolf none",
            "1: no number for the monster with a program",
            Does::NeverEnds,
        ),
    ];
    let mut wrong = Vec::new();
    for (file, from, to, message, does) in cases {
        let mut lib = live::lib();
        let (_, bytes) = lib.0.iter_mut().find(|(name, _)| name == file).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert_eq!(
            text.matches(from).count(),
            1,
            "{file}: {from:?} in {text:?}"
        );
        *bytes = text.replace(from, to).into_bytes();
        let error = match template::load(&files(&lib)) {
            Ok(_) => "a world".to_owned(),
            Err(error) => error.to_string(),
        };
        let dir = write(&lib);
        let cpp = original(Build::Sanitize, &dir, &[], 20);
        let did = if cpp.never_ended {
            Does::NeverEnds
        } else if ["AddressSanitizer", "out of bounds"]
            .iter()
            .any(|what| cpp.log.contains(what))
        {
            Does::WrongMemory
        } else if cpp.world.is_none() {
            match *does {
                Does::Refuses(reason)
                    if cpp.status.code() == Some(1) && cpp.log.contains(reason) =>
                {
                    Does::Refuses(reason)
                }
                _ => Does::Ends,
            }
        } else {
            Does::GoesOn
        };
        delete(dir);
        if error != format!("{file}:{message}") || did != *does {
            let log: Vec<&str> = cpp.log.lines().filter(|line| !line.is_empty()).collect();
            let log = log[..log.len().min(12)].join("\n");
            wrong.push(format!(
                "{file}, {from:?} to {to:?}: {error:?}, {did:?}\n{log}"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
