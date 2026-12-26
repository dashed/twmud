//! What everybody reads in the same words, such as the news and the help: `game::reading` must show
//! what the server's own act.info.c shows, of the shipped files and of small ones.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use conformance::movement::flag::ACT_POLYSELF;
use conformance::telling::PLR_CONTINUOUS;
use conformance::{repo, scratch, world};
use game::world::template::{Files, Oddity, Problem, Record, Topic, Writings};

use super::looking::{does as asks, shown};
use super::*;

const TEXTS: [&str; 7] = [
    "news", "policy", "credits", "info", "motd", "imotd", "twstory",
];

/// One who reads all at once, one who reads page by page, and one in the shape of a monster.
const READERS: [usize; 3] = [0, 1, 3];

/// The [`READERS`], and the own body of the last one, which waits somewhere.
fn readers() -> Scene {
    let whole = Character {
        flags: PLR_CONTINUOUS,
        ..somebody("Alia")
    };
    let waits = Character {
        room: None,
        ..somebody("Cale")
    };
    let shape = Character {
        body: ACT_ISNPC | ACT_POLYSELF,
        shape_of: Some(2),
        ..somebody("the wolf")
    };
    let mut scene = scene(vec![whole, somebody("Borin"), waits, shape]);
    scene.connections = READERS.map(Some).to_vec();
    scene
}

fn texts(events: &[Event]) -> String {
    let texts = events.iter().filter_map(|event| match event {
        Event::Read(_, text) => Some(String::from_utf8_lossy(text.as_bytes())),
        _ => None,
    });
    texts.collect()
}

/// The words of a topic as they stand in the file: only small words such as "at" are none.
fn words_of(topic: &Topic) -> Vec<String> {
    let line = String::from_utf8_lossy(topic.words.as_bytes()).to_lowercase();
    let parts = line.trim_end().split('"');
    let (between, quoted): (Vec<_>, Vec<_>) = parts.enumerate().partition(|(n, _)| n % 2 == 0);
    let plain = between.iter().flat_map(|(_, part)| part.split_whitespace());
    let quoted = quoted.iter().map(|(_, part)| *part);
    plain
        .chain(quoted)
        .filter(|word| *word != "at")
        .map(str::to_string)
        .collect()
}

/// Every text. For every word of every topic `help` shows all texts that have it, and nothing else;
/// `helptopics` lists each of them, and every beginning of up to three letters is asked for, too.
#[test]
fn the_shipped_texts_are_the_servers() {
    let lib = repo().join("lib");
    let writings = Writings::load(&world::files(&lib)).unwrap_or_else(|e| panic!("{e}"));
    // The Undercaves lack a text.
    let odd: Vec<_> = writings
        .notes
        .iter()
        .map(|note| (&note.place.record, &note.oddity))
        .collect();
    assert_eq!(odd, [(&Some(Record::Guide(69)), &Oddity::TakenFromTheNext)]);
    let mut server = Server::new(program());
    server.read_texts(&lib);
    let scene = readers();
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    ours.writings = Some(&writings);
    for command in TEXTS.iter().chain(&["help", "helptopics"]) {
        for who in READERS {
            shown(&mut server, &mut ours, &asks(who, command, ""));
        }
    }

    // Which files `viewfile` knows, by whoever types it. Those of the notes are empty here.
    let names = [
        "",
        "motd",
        "imotd",
        "twstory",
        " motd",
        "MOTD",
        "motd now",
        "prof",
        "wizreport",
    ];
    for (who, name) in READERS
        .iter()
        .flat_map(|who| names.map(|name| (*who, name)))
    {
        shown(&mut server, &mut ours, &asks(who, "viewfile", name));
    }

    let mut on: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut words = Vec::new();
    for topic in &writings.topics {
        for word in words_of(topic) {
            let text = on.entry(word.clone()).or_default();
            text.extend_from_slice(topic.text.as_bytes());
            words.push(word);
        }
    }
    words.sort();
    let list = texts(&shown(&mut server, &mut ours, &asks(0, "helptopics", "")));
    let list = list.split_once("\n\r\n\r").expect("a list").1;
    let list = list.split_once("\n\rTotal").expect("a number").0;
    let listed = list.split("\n\r").flat_map(|row| {
        let cells = row.as_bytes().chunks(25);
        cells.map(|cell| String::from_utf8_lossy(cell).trim_end().to_string())
    });
    let listed: Vec<String> = listed.filter(|word| !word.is_empty()).collect();
    assert_eq!(listed, words);
    assert_eq!((words.len(), on.len()), (571, 561));

    for (word, text) in &on {
        let events = shown(&mut server, &mut ours, &asks(0, "help", word));
        let read = texts(&events);
        assert_eq!(read, String::from_utf8_lossy(text), "{word}");
    }
    let begins = on.keys().flat_map(|word| {
        let ends = (1..=3).filter(|end| *end < word.len());
        ends.map(|end| word[..end].to_string())
    });
    let begins: BTreeSet<String> = begins.collect();
    for begin in &begins {
        shown(&mut server, &mut ours, &asks(0, "help", begin));
    }
}

/// Every number and every name of the shipped file, and the list for every level. The number that a
/// list shows leads to the zone beside it.
#[test]
fn the_help_on_every_zone_is_the_servers() {
    let lib = repo().join("lib");
    let writings = Writings::load(&world::files(&lib)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(writings.guides.len(), 112);
    let mut server = Server::new(program());
    server.read_texts(&lib);
    let scene = readers();
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    ours.writings = Some(&writings);
    let mut ask = |argument: &str| {
        let events = shown(&mut server, &mut ours, &asks(0, "zonehelp", argument));
        texts(&events)
    };
    let levels = (0..=130).map(|level| format!("L{level}"));
    let lists: Vec<String> = std::iter::once(String::new()).chain(levels).collect();
    for list in &lists {
        let list = ask(list);
        for row in list.split("\n\r").skip(3).filter(|row| !row.is_empty()) {
            let (number, name) = (row[..5].trim(), row[7..32].trim());
            let found = ask(number);
            let title = found.trim_start().split(" by ").next().expect("a title");
            assert!(title.starts_with(name), "{number}: {name}, and not {title}");
        }
    }
    for guide in &writings.guides {
        ask(&String::from_utf8_lossy(guide.name.as_bytes()));
    }
    for argument in [
        "l",
        "112",
        "113",
        "-1",
        "$",
        ".",
        "3.5",
        "1.2.3",
        "omega",
        "4294967297",
    ] {
        ask(argument);
    }
}

/// Longer lines than the server's old buffers, and nothing is written over their beginning.
#[test]
fn a_long_line_stays_a_line() {
    let long = "x".repeat(300);
    let mut lib = Files::default();
    for name in TEXTS.iter().chain(&["help", "story"]) {
        lib.insert(*name, format!("{long}\n").into_bytes());
    }
    let topics = format!("\"LONG\"\n{long}\n#\n");
    lib.insert("help_table", topics.into_bytes());
    lib.insert("tinyworld.hlp", ZONES.into());
    let dir = scratch("texts");
    write(&lib, &dir);
    let writings = Writings::load(&lib).unwrap_or_else(|e| panic!("{e}"));
    let mut server = Server::new(program());
    server.read_texts(&dir);
    let scene = readers();
    server.lay_out(&scene);
    let mut ours = Ours::new(&scene);
    ours.writings = Some(&writings);
    let line = format!("{long}\n\r");
    for command in TEXTS.iter().chain(&["help"]) {
        let text = texts(&shown(&mut server, &mut ours, &asks(0, command, "")));
        assert_eq!(text, line, "{command}");
    }
    let text = texts(&shown(&mut server, &mut ours, &asks(0, "help", "long")));
    assert_eq!(text, format!("\"LONG\"\n\r{line}"));
    fs::remove_dir_all(dir).unwrap();
}

const FILES: [&str; 11] = [
    "news",
    "policy",
    "credits",
    "info",
    "motd",
    "imotd",
    "twstory",
    "story",
    "help",
    "help_table",
    "tinyworld.hlp",
];

const ZONES: &str = "#1\nGate~\n1 2\nx~\n~\n~\n~\n~\n~\n#999\n$~\n";

fn write(lib: &Files, dir: &Path) {
    for name in FILES {
        fs::write(dir.join(name), lib.get(name).expect("a file")).unwrap();
    }
}

#[derive(Clone, Debug)]
struct Case {
    news: String,
    topics: String,
    zones: String,
    asks: Vec<(usize, &'static str, String)>,
}

const WORDS: [&str; 14] = [
    "ex",
    "exp",
    "exp",
    "expert",
    "HOLD",
    "zz",
    "at",
    "\"the staff\"",
    "\"at\"",
    "a-b",
    "#",
    "caf\u{e9}",
    "\"to be",
    "\"\"",
];

fn some_case(g: &mut Source) -> Case {
    let line = |g: &mut Source| -> String {
        let long = "word ".repeat(g.int(15..=60));
        let line = *g.pick(&[
            "",
            "text",
            " # ",
            "$CRred$CN",
            "$n",
            "~",
            "tab\there",
            &long,
        ]);
        line.to_string() + "\n"
    };
    let lines = |g: &mut Source| -> String {
        let count = match g.bool_with(0.2) {
            true => g.int(20..=60),
            false => g.int(0..=5),
        };
        (0..count).map(|_| line(g)).collect()
    };
    let mut topics = String::new();
    for _ in 0..g.int(0..=12) {
        for _ in 0..g.int(1..=3) {
            topics += g.pick(&WORDS);
            topics += g.pick(&[" ", "  "]);
        }
        topics += "\n";
        topics += &lines(g);
        topics += "#\n";
    }
    match g.int(0..=9) {
        0 => topics += "#~\n",
        1 => topics = topics.trim_end_matches("#\n").into(),
        2 => topics += "zz\n#~\nnever\n#\n",
        _ => {}
    }
    let text = |g: &mut Source| -> String {
        let text = lines(g) + *g.pick(&["", "end", "50% off", "caf\u{e9}"]);
        // A line with a # would begin a zone.
        text.replace('~', "-") + "~\n"
    };
    let mut zones = String::new();
    for number in 0..g.int(1..=6) {
        let name = *g.pick(&[
            "Gate",
            "The Old Gate",
            "Old Troy",
            "A name of more than 25 letters",
            "",
        ]);
        let (from, to) = (g.int(-1..=20), g.int(-1..=130));
        zones += &format!("#{number}\n{name}~\n{from} {to}\n");
        zones += &(0..6).map(|_| text(g)).collect::<String>();
    }
    zones += "#999\n$~\n";
    let about_zones = |g: &mut Source| {
        let argument = *g.pick(&[
            "",
            " l",
            "L5",
            " l20",
            "l-1",
            "0",
            "1",
            "5",
            "6",
            "gate",
            " Old Gate",
            "the",
            "troy",
            "$",
            "%s",
        ]);
        (g.index(3), "zonehelp", argument.to_string())
    };
    let ask = |g: &mut Source| {
        if g.bool_with(0.3) {
            return about_zones(g);
        }
        let command = *g.pick(&["news", "help", "help", "help", "help", "helptopics"]);
        let argument = *g.pick(&[
            "",
            " ",
            "e",
            " EXP",
            " exp ",
            "exper",
            " z",
            " zz",
            "zzz",
            " #",
            "at",
            "the staff",
            " the",
            "hold",
            "%s",
            "caf",
            "caf\u{e9}",
            "\"to",
            " to be",
        ]);
        (*g.pick(&READERS), command, argument.to_string())
    };
    Case {
        news: lines(g),
        topics,
        zones,
        asks: (0..8).map(|_| ask(g)).collect(),
    }
}

/// Small files, in which words are twice, between quotes, or more than one for a topic, and what
/// anybody asks.
#[test]
fn small_files_of_texts_are_the_servers() {
    let mut server = Server::new(program());
    let outcomes = [
        "a list of topics",
        "a long line",
        "a page",
        "an end in a topic",
        "no help",
        "no help on that",
        "no such zone",
        "one topic",
        "one zone",
        "some zones",
        "two topics on a word",
    ];
    let dir = scratch("texts");
    reaches(&outcomes, 1000, some_case, |case| {
        let mut lib = Files::default();
        for name in FILES {
            let text = match name {
                "news" => &case.news,
                "help_table" => &case.topics,
                "tinyworld.hlp" => &case.zones,
                name => name,
            };
            lib.insert(name, text.as_bytes().to_vec());
        }
        let writings = match Writings::load(&lib) {
            Ok(writings) => writings,
            Err(error) => {
                assert_eq!(error.problem, Problem::EndsIn("the help on something"));
                assert_eq!(error.place.file, "help_table");
                return cover(true, "an end in a topic");
            }
        };
        write(&lib, &dir);
        server.read_texts(&dir);
        let scene = readers();
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        ours.writings = Some(&writings);
        cover(case.news.lines().any(|line| line.len() > 98), "a long line");
        for (who, command, argument) in &case.asks {
            let text = texts(&shown(
                &mut server,
                &mut ours,
                &asks(*who, command, argument),
            ));
            cover(text.lines().count() > 11, "a page");
            if *command == "zonehelp" {
                cover(text.contains("Creator"), "some zones");
                cover(text.contains("Directions"), "one zone");
                cover(text.contains("does not seem to exist"), "no such zone");
            }
            if *command != "help" || argument.trim().is_empty() {
                continue;
            }
            let is_list = text.contains("topics matching");
            let is_none = text.contains("No help");
            cover(is_list, "a list of topics");
            cover(text.contains("available"), "no help");
            cover(text.contains("on that topic"), "no help on that");
            cover(!is_list && !is_none, "one topic");
            let asked = argument.trim_start().to_lowercase();
            let on_it = writings.topics.iter().filter(|topic| {
                let words = String::from_utf8_lossy(topic.words.as_bytes()).to_lowercase();
                words.split_whitespace().any(|word| word == asked)
            });
            cover(on_it.count() > 1, "two topics on a word");
        }
    });
    fs::remove_dir_all(dir).unwrap();
}
