//! What is read of socials, poses and blows: `game` must have the texts of `lib/actions`,
//! `lib/poses` and `lib/messages` that the C++ server has.

use std::fs;

use conformance::compile::{Build, driver};
use conformance::deeds::{describe, read_by_the_server};
use conformance::land::{Character, Land, Room};
use conformance::scratch;
use conformance::telling::{Does, Event, Say, Scene, Server};
use ephyra::Source;
use game::commands::{Command, CommandNumber};
use game::reading::Answer;
use game::world::template::{Deeds, Note, Oddity, Page, Reloaded, TextFile};
use server::files::Files;
use server::texts::Texts;

use super::small::{Lib, damage};
use super::{delete, files, says_where, shipped, world, write};
use crate::{cover, reaches};

#[test]
fn the_shipped_deeds_are_the_servers() {
    let ours = Deeds::load(&world::files(&shipped())).unwrap_or_else(|e| panic!("{e}"));
    let theirs = read_by_the_server(&driver("telling", Build::Normal), &shipped());
    assert_eq!(Some(describe(&ours)), theirs);
    let counts = [
        ours.socials.len(),
        ours.poses.len(),
        ours.blows.len(),
        ours.notes.len(),
    ];
    assert_eq!(counts, [188, 18, 45, 1], "{:?}", ours.notes);
    // "beg", whose third number is missing.
    assert_eq!(ours.notes[0].oddity, Oddity::PositionOfTheLast(0));
}

/// A line of a text: most are short, and some look like something else.
fn some_line(g: &mut Source) -> String {
    let odd = [
        "", " ", "#", "#n", " #", "7", "-1", "$", "~", "M", "\u{e9}", "a\tb", "x ",
    ];
    match g.bool_with(0.4) {
        true => g.pick(&odd).to_string(),
        false => g
            .pick(&["$n smiles.", "You smile at $N.", "$CRred", "x"])
            .to_string(),
    }
}

fn some_deeds(g: &mut Source) -> Lib {
    let lines = |g: &mut Source, count: usize| -> String {
        (0..count).map(|_| some_line(g) + "\n").collect()
    };
    let mut socials = String::new();
    // Most are in order, as they have to be for the server to find them.
    let mut command = 0;
    for _ in 0..g.int(0..=6) {
        command = match g.bool_with(0.85) {
            true => command + g.int(1..=9),
            false => g.int(0..=20),
        };
        let gap = g.pick(&[" ", " ", "\n", "  \n"]);
        let (hide, position) = (g.int(-1..=2), g.int(0..=9));
        socials += &match g.bool_with(0.1) {
            true => format!("{command} {hide}\n"),
            false => format!("{command}{gap}{hide} {position}\n"),
        };
        socials += &lines(g, 2);
        match g.bool_with(0.3) {
            true => socials += "#\n",
            false => socials += &lines(g, 6),
        }
        if g.bool_with(0.7) {
            socials += "\n";
        }
    }
    let mut poses = String::new();
    let most = if g.bool_with(0.1) { 61 } else { 3 };
    for level in 0..g.int(0..=most) {
        poses += &format!("{level}\n");
        poses += &lines(g, 8);
    }
    let mut blows = String::new();
    let most = if g.bool_with(0.1) { 61 } else { 3 };
    for _ in 0..g.int(0..=most) {
        blows += &format!("{}\n{}\n", g.pick(&["M", "M", "Mx"]), g.int(-5..=300));
        for _ in 0..12 {
            for _ in 0..g.int(0..=2) {
                blows += &(some_line(g).replace('~', "-") + "\n");
            }
            blows += g.pick(&["~\n", "~\n", "end~\n", "end ~\n"]);
        }
    }
    let end = *g.pick(&["$", "~$\n", "x\n", "$~\n"]);
    let file = |name: &str, text: String| (name.to_string(), text.into_bytes());
    Lib(vec![
        file("actions", socials + "-1\n"),
        file("poses", poses + "-1\n"),
        file("messages", blows + end),
    ])
}

/// Files of all kinds, and half of them with a damage. Either there is an error that says where,
/// or both have the same.
#[test]
fn small_files_of_deeds_are_the_servers() {
    let program = driver("telling", Build::Normal);
    let some = |g: &mut Source| {
        let mut lib = some_deeds(g);
        let damage = g.bool_with(0.5).then(|| damage(g, &mut lib));
        (lib, damage)
    };
    let outcomes = [
        "compared",
        "a social is never found",
        "no position of its own",
        "damaged and compared",
        "refused",
    ];
    reaches(&outcomes, 250, some, |(lib, damage)| {
        let ours = match Deeds::load(&files(&lib)) {
            Ok(ours) => ours,
            Err(error) => {
                cover(true, "refused");
                if let Some(damage) = damage {
                    says_where(&lib, &damage, &error);
                }
                return;
            }
        };
        let dir = write(&lib);
        let theirs = read_by_the_server(&program, &dir);
        assert_eq!(Some(describe(&ours)), theirs);
        delete(dir);
        cover(true, "compared");
        cover(damage.is_some(), "damaged and compared");
        let lost = ours
            .notes
            .iter()
            .any(|note| note.oddity == Oddity::NeverFound);
        cover(lost, "a social is never found");
        let kept = |note: &Note| matches!(note.oddity, Oddity::PositionOfTheLast(_));
        cover(ours.notes.iter().any(kept), "no position of its own");
    });
}

/// A god loads each of the files while the game runs. Of a damaged one the server takes nothing, says
/// why, and goes on with the old texts. Ask the same of the running game and the Rust reader.
#[test]
fn no_damaged_file_ends_a_running_server() {
    let lib = scratch("deeds");
    let read = |name: &str| fs::read(shipped().join(name)).unwrap();
    let names = ["actions", "poses", "messages"];
    for name in names {
        fs::write(lib.join(name), read(name)).unwrap();
    }
    let mut server = Server::new(&driver("telling", Build::Normal));
    server.read_deeds(&lib);
    let mut rust = Texts::load(&world::files(&shipped())).unwrap();
    let disk = Files::of(&lib);
    let read_again = |texts: &mut Texts, file| texts.reread(file, &disk.text(file));
    let god = Character {
        room: Some(0),
        words: "nobody".into(),
        name: "Alia".into(),
        level: 40,
        position: 8,
        trust: 10,
        ..Character::default()
    };
    server.lay_out(&Scene {
        connections: vec![Some(0)],
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![god],
            ..Land::default()
        },
        ..Scene::default()
    });
    let mut types = |command: &str, argument: &str| -> String {
        let named = |is: &Command| is.name() == command;
        let does = Does {
            who: 0,
            command: Command::all().find(named).expect("a command"),
            argument: argument.into(),
        };
        let events = server.say(&Say::Do(does)).into_iter();
        let texts = events.filter_map(|event| match event {
            Event::Read(_, text) => Some(String::from_utf8_lossy(text.as_bytes()).into_owned()),
            _ => None,
        });
        texts.collect()
    };

    let smile = types("smile", "");
    assert!(smile.contains("smile"), "{smile}");
    for (name, word, file) in [
        ("actions", "actions", TextFile::Actions),
        ("poses", "poses", TextFile::Poses),
        ("messages", "message", TextFile::Messages),
    ] {
        let whole = read(name);
        let half = whole[..whole.len() / 2].to_vec();
        // As many as the server has room for, and one more.
        let filled = |more: usize| {
            let filled = match name {
                "poses" => "1\n".to_string() + &"text\n".repeat(8),
                "messages" => "M\n1\n".to_string() + &"text~\n".repeat(12),
                _ => return whole.clone(),
            };
            let (most, end) = if name == "poses" {
                (59, "-1\n")
            } else {
                (60, "$\n")
            };
            (filled.repeat(most + more) + end).into_bytes()
        };
        let damages = [
            Some(half),
            Some(Vec::new()),
            Some(b"x\n".to_vec()),
            Some(filled(0)),
            Some(filled(1)),
            None,
        ];
        for damage in damages {
            match &damage {
                Some(bytes) => fs::write(lib.join(name), bytes).unwrap(),
                None => fs::remove_file(lib.join(name)).unwrap(),
            }
            let mut files = files(&Lib(Vec::new()));
            for name in names {
                if let Ok(bytes) = fs::read(lib.join(name)) {
                    files.insert(name, bytes);
                }
            }
            let answer = types("load", &format!(" file {word}"));
            let is_refused =
                answer.contains("was not loaded") && answer.contains("The old texts stay");
            assert_eq!(is_refused, Deeds::load(&files).is_err(), "{name}: {answer}");
            let before = rust.deeds.clone();
            let got = read_again(&mut rust, file);
            assert_eq!(got.is_err(), is_refused, "{name}: {answer}");
            if let Err(why) = got {
                let why = file.why(&why);
                assert!(answer.contains(&why), "{name}: {answer:?} lacks {why}");
                assert_eq!(rust.deeds, before);
            } else {
                assert_eq!(rust.deeds, Deeds::load(&files).unwrap());
            }
            assert_eq!(types("smile", ""), smile);
            fs::write(lib.join(name), &whole).unwrap();
        }
        assert!(types("load", &format!(" file {word}")).contains("re-loaded"));
        assert_eq!(read_again(&mut rust, file), Ok(Reloaded::Whole));
    }

    // The marker takes at most 99 bytes. The number can be right behind it.
    // The first byte of the next word ends the file, however long that word is.
    let marker = "M".to_string() + &"x".repeat(98);
    let messages = marker + "73\n" + &"text~\n".repeat(12) + &"x".repeat(100);
    fs::write(lib.join("messages"), messages).unwrap();
    assert!(types("load", " file message").contains("re-loaded."));
    assert_eq!(
        read_again(&mut rust, TextFile::Messages),
        Ok(Reloaded::Whole)
    );
    assert_eq!(rust.deeds.blows.len(), 1);
    assert_eq!(rust.deeds.blows[0].attack, 73);
    assert_eq!(
        Some(describe(&rust.deeds)),
        read_by_the_server(&driver("telling", Build::Normal), &lib)
    );

    // The topics of the help stay, too, when their file is gone.
    let topics = lib.join("help_table");
    let load = " file helptable";
    let topic = |texts: &Texts, what: &str| {
        let expected = format!("sword\n\rA sword is {what}.\n\r");
        assert_eq!(
            texts.help.answer(b"sword"),
            Answer::Long(expected.into_bytes())
        );
    };
    fs::write(&topics, "sword\nA sword is sharp.\n#~\n").unwrap();
    assert!(types("load", load).contains("Reloaded"));
    assert_eq!(read_again(&mut rust, TextFile::Topics), Ok(Reloaded::Whole));
    fs::remove_file(&topics).unwrap();
    for _ in 0..2 {
        assert!(types("load", load).contains("The old texts stay"));
        assert!(types("help", " sword").contains("A sword is sharp."));
        let why = read_again(&mut rust, TextFile::Topics).unwrap_err();
        assert_eq!(TextFile::Topics.why(&why), "it cannot be opened");
        topic(&rust, "sharp");
    }
    fs::write(&topics, "sword\nA sword is long.\n#~\n").unwrap();
    assert!(types("load", load).contains("Reloaded"));
    assert!(types("help", " sword").contains("A sword is long."));
    assert_eq!(read_again(&mut rust, TextFile::Topics), Ok(Reloaded::Whole));
    topic(&rust, "long");
    // A final topic can go up to the end of the file.
    fs::write(&topics, "sword\nA sword is heavy.\n").unwrap();
    assert!(types("load", load).contains("Reloaded"));
    assert!(types("help", " sword").contains("A sword is heavy."));
    assert_eq!(read_again(&mut rust, TextFile::Topics), Ok(Reloaded::Whole));
    topic(&rust, "heavy");

    // The main page can change without disturbing any of the topics.
    let help = TextFile::Page(Page::Help);
    let page = lib.join("help");
    for (line, result) in [
        ("Turn the page.\n".to_owned(), Reloaded::Whole),
        (
            "Only this.\n".to_owned() + &"x".repeat(4090),
            Reloaded::Short,
        ),
    ] {
        fs::write(&page, line).unwrap();
        assert!(types("load", " file help").contains("Help re-loaded."));
        assert_eq!(read_again(&mut rust, help), Ok(result));
        let shown = types("help", "");
        assert_eq!(rust.help.answer(b""), Answer::Long(shown.into_bytes()));
        topic(&rust, "heavy");
    }

    // A good file counts at once, and as often as it is loaded.
    const SMILE: CommandNumber = CommandNumber::of("smile");
    for text in ["You beam", "You grin a little", "You show your teeth"] {
        let old = String::from_utf8_lossy(&read("actions")).replace(smile.trim_end(), text);
        fs::write(lib.join("actions"), old).unwrap();
        types("load", " file actions");
        assert!(types("smile", "").starts_with(text));
        assert_eq!(
            read_again(&mut rust, TextFile::Actions),
            Ok(Reloaded::Whole)
        );
        let ours = rust.deeds.socials.find(i32::from(SMILE.0)).unwrap();
        assert_eq!(ours.alone.actor.as_bytes(), text.as_bytes());
    }

    // With no previous position to keep, the first social starts at zero.
    // On Linux (glibc), a failed `%d` still consumes a leading sign; BSD libc
    // pushes it back, so macOS checks Rust's sign handling and then compares
    // the unsigned form against the local C++ server.
    let first = format!("{} 0\n+You wave.\n$n waves.\n#\n-1\n", SMILE.0);
    fs::write(lib.join("actions"), first).unwrap();
    assert!(types("load", " file actions").contains("re-loaded."));
    let expected = if cfg!(target_os = "macos") {
        "+You wave."
    } else {
        "You wave."
    };
    assert!(types("smile", "").starts_with(expected));
    assert_eq!(
        read_again(&mut rust, TextFile::Actions),
        Ok(Reloaded::Whole)
    );
    let ours = rust.deeds.socials.find(i32::from(SMILE.0)).unwrap();
    assert_eq!(ours.alone.actor.as_bytes(), b"You wave.");
    if cfg!(target_os = "macos") {
        let first = format!("{} 0\nYou wave.\n$n waves.\n#\n-1\n", SMILE.0);
        fs::write(lib.join("actions"), first).unwrap();
        assert!(types("load", " file actions").contains("re-loaded."));
        assert!(types("smile", "").starts_with("You wave."));
        assert_eq!(
            read_again(&mut rust, TextFile::Actions),
            Ok(Reloaded::Whole)
        );
    }

    // A full buffer ends one text. The next starts even before the newline.
    let pose = "1\n".to_string() + &"x".repeat(4095) + &"pose\n".repeat(7) + "-1\n";
    fs::write(lib.join("poses"), pose).unwrap();
    assert!(types("load", " file poses").contains("re-loaded."));
    assert_eq!(read_again(&mut rust, TextFile::Poses), Ok(Reloaded::Whole));
    assert_eq!(
        Some(describe(&rust.deeds)),
        read_by_the_server(&driver("telling", Build::Normal), &lib)
    );
    fs::remove_dir_all(lib).unwrap();
}
