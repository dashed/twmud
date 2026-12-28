//! What somebody writes on a board, in the whole game: `board.c`, and what ends a text.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use conformance::compile::{self, Build};
use conformance::session::{Game, hex};
use conformance::spock::{agrees, differs};

use crate::spock_test;
use crate::sweep::KNOWN_UNDEFINED;

mod forced;
mod said;

const ROOM: i64 = 373;
const FILE: &str = "3096.messages";
/// A shape in which somebody can write.
const WOLF: u32 = 60;
const OTHER: &str = "propanna";
const NONE: &str = "That message exists only in your imagination";
const NO_PEN: &str = "Sorry, but someone has stolen the pen";

/// A headline without the time and the name of who wrote it, and the text.
type Message = (String, String);

const FIRST: [(&str, &str); 3] = [
    ("/one/", "Text one.\n\r"),
    ("/two/", "Text two.\n\r"),
    ("/three/", "Text three.\n\r"),
];

/// The file of a board, as the server writes it.
fn file(messages: &[(&str, &str)]) -> Vec<u8> {
    let part = |text: &str| {
        let length = (text.len() + 1) as i32;
        [&length.to_le_bytes(), text.as_bytes(), b"\0"].concat()
    };
    let count = (messages.len() as i32).to_le_bytes().to_vec();
    let parts = messages
        .iter()
        .flat_map(|(head, text)| [part(head), part(text)]);
    std::iter::once(count).chain(parts).flatten().collect()
}

/// A board with three messages, and a god and two players in front of it.
struct Play {
    game: Game,
    god: u32,
    mira: u32,
    other: u32,
}

impl Play {
    fn start(build: Build) -> Play {
        let mut game = Game::start(build);
        fs::write(game.lib().join(FILE), file(&FIRST)).unwrap();
        let [god, mira, other] = come(&mut game);
        Play {
            game,
            god,
            mira,
            other,
        }
    }

    /// Everybody is somebody new. The board is as it was.
    fn come_again(&mut self) {
        [self.god, self.mira, self.other] = come(&mut self.game);
    }

    fn says(&mut self, who: u32, line: &str) -> String {
        self.answer(who, line, "")
    }

    /// What they read, also if they had to wait before the server took the line. It has this in it: what
    /// others do can give them another prompt before.
    fn answer(&mut self, who: u32, line: &str, with: &str) -> String {
        // What they have still to read of what others did.
        self.game.see("pulse");
        self.game.send(who, line);
        let mut others = String::new();
        for _ in 0..40 {
            let mut seen = self.game.see("pulse");
            let text = seen.clients.remove(&who).expect("connected").text();
            if !text.trim().is_empty() && text.contains(with) {
                return text;
            }
            others.push_str(&text);
        }
        panic!("no answer to {line}, but {others:?}");
    }

    /// All messages, as the other player reads them.
    fn board(&mut self) -> Vec<Message> {
        let list = self.answer(self.other, "look at board", "board");
        let headlines = list.lines().filter_map(|line| line.split_once(" : "));
        let headlines: Vec<_> = headlines
            .map(|(_, head)| head.trim_end().to_owned())
            .collect();
        let mut messages = Vec::new();
        for (n, head) in headlines.into_iter().enumerate() {
            let read = self.answer(self.other, &format!("read {}", n + 1), "\n\r\n\r");
            let (first, text) = read.split_once("\n\r\n\r").expect("it has this");
            assert_eq!(first.trim_start(), format!("Message {} : {head}", n + 1));
            let text = text.rsplit_once("\n\r> ").map_or(text, |(text, _)| text);
            messages.push((head, text.to_owned()));
        }
        messages
    }

    fn is_in_the_file(&self, messages: &[Message]) {
        let messages: Vec<_> = messages
            .iter()
            .map(|(head, text)| (&head[..], &text[..]))
            .collect();
        let written = fs::read(self.game.lib().join(FILE)).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&written),
            String::from_utf8_lossy(&file(&messages))
        );
    }

    fn end(self) {
        let mut reports = self.game.sanitizer_reports();
        reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
        assert_eq!(reports, Vec::<String>::new());
        self.game.end();
    }
}

fn come(game: &mut Game) -> [u32; 3] {
    game.start_again(1);
    let all = ["zorbane", "mira", OTHER].map(|name| {
        let who = game.make(name);
        game.types(who, "1");
        game.see(&format!("place {name} {ROOM}"));
        who
    });
    // They read a long list at once.
    game.types(all[2], "more");
    game.see("set zorbane trust 9");
    game.see("give zorbane 3096");
    game.types(all[0], "drop board");
    all
}

/// How a text ends that somebody writes, and what of it comes after the first two lines.
type End = (&'static str, fn(&mut Play), &'static str);

const ENDS: [End; 9] = [
    ("the last line", |play| end_it(play), "Three."),
    (
        "it is full",
        |play| {
            // As much as the server takes of a line. The last one ends it.
            let line = "x".repeat(250);
            let is_full = |play: &mut Play| play.says(play.mira, &line).contains("too long");
            assert!((0..20).any(|_| is_full(play)));
        },
        "x",
    ),
    ("the link is lost", |play| does(play, "hangup 2"), ""),
    ("they quit", |play| acts(play, "quit"), ""),
    ("they die", |play| does(play, "kill mira"), ""),
    (
        "a god purges them",
        |play| does(play, "ends mira purge"),
        "",
    ),
    ("they are gone", |play| does(play, "gone mira"), ""),
    (
        "they are pulled into the void",
        |play| {
            for _ in 0..12 {
                play.game.send(play.other, "stand");
                play.game.see("hour");
            }
        },
        "",
    ),
    (
        "they are back from a shape",
        |play| {
            acts(play, "return");
            end_it(play);
        },
        "Three.",
    ),
];

fn does(play: &mut Play, request: &str) {
    play.game.see(request);
    play.game.see("run 40");
}

/// Whatever body they are in, and whether or not they write.
fn acts(play: &mut Play, line: &str) {
    does(play, &format!("do mira {}", hex(line.as_bytes())));
}

fn end_it(play: &mut Play) {
    play.says(play.mira, "Three.@");
}

/// However a text ends, it is a message then, whole and in the file, and somebody else can write.
#[test]
fn a_text_is_a_message_when_it_ends() {
    let mut play = Play::start(Build::Sanitize);
    let mut messages = play.board();
    assert_eq!(messages.len(), FIRST.len());
    for (way, end, last) in ENDS {
        play.come_again();
        if way.contains("shape") {
            does(&mut play, &format!("shape mira {WOLF}"));
        }
        for line in [&*format!("write {way}"), "One.", "Two."] {
            play.says(play.mira, line);
        }
        // Until then it is none, and is in nobody's way but that of a writer.
        assert_eq!(play.board(), messages, "{way}");
        let next = format!("read {}", messages.len() + 1);
        for (line, answer) in [(&next[..], NONE), ("write too early", NO_PEN)] {
            let read = play.says(play.other, line);
            assert!(read.contains(answer), "{way}: {read}");
        }

        end(&mut play);
        let now = play.board();
        let (new, old) = now.split_last().expect("a new message");
        assert_eq!(old, messages, "{way}");
        assert!(new.0.ends_with(&format!(" - Mira/  {way}")), "{new:?}");
        let text = new.1.strip_prefix("One.\n\rTwo.\n\r").expect(way);
        let but_x = |text: &str| text.replace(['x', '\n', '\r'], "");
        assert_eq!(but_x(text), but_x(last), "{way}");
        messages = now;
        play.is_in_the_file(&messages);
        for line in ["write by another", "Another.", "@"] {
            play.says(play.other, line);
        }
        let now = play.board();
        let (new, old) = now.split_last().unwrap();
        assert_eq!(new.1.trim_end(), "Another.", "{way}");
        assert_eq!(old, messages, "{way}");
        messages = now;
    }
    play.end();
}

/// Somebody who writes is not disturbed by what others do with the messages, nor by what somebody
/// makes them do, and nobody gets the lines of another.
#[test]
fn a_text_is_apart_from_the_messages() {
    let mut play = Play::start(Build::Sanitize);
    does(&mut play, &format!("shape mira {WOLF}"));
    for line in ["write mine", "One."] {
        play.says(play.mira, line);
    }
    play.says(play.god, "remove 1");
    acts(&mut play, "smile");
    play.says(play.mira, "Two.");
    acts(&mut play, "return");
    let read = play.says(play.other, "write another");
    assert!(read.contains(NO_PEN), "{read}");
    play.says(play.god, "remove 2");
    play.says(play.mira, "Three.@");
    for line in ["write another", "Another.", "@"] {
        play.says(play.other, line);
    }
    let messages = play.board();
    let texts: Vec<_> = messages.iter().map(|(_, text)| text.trim_end()).collect();
    assert_eq!(texts, ["Text two.", "One.\n\rTwo.\n\rThree.", "Another."]);
    play.is_in_the_file(&messages);
    play.end();
}

/// The files that were put aside, with what is in them.
fn aside(play: &Play) -> Vec<(String, Vec<u8>)> {
    let entries = fs::read_dir(play.game.lib()).unwrap();
    let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
    let mut names: Vec<_> = names
        .filter(|name| name.starts_with("3096.messages."))
        .collect();
    names.sort();
    let read = |name: String| (name.clone(), fs::read(play.game.lib().join(name)).unwrap());
    names.into_iter().map(read).collect()
}

/// Whatever is wrong with the file of a board, the messages before the damage are there, nobody loses
/// the file, and the board goes on. Bytes behind the last message are no damage: the server left them
/// there for years.
#[test]
fn a_damaged_file_costs_what_is_damaged() {
    let whole = file(&FIRST);
    let part = |n: usize| file(&FIRST[..n]);
    let with = |at: usize, value: i32| {
        let mut file = whole.clone();
        file[at..at + 4].copy_from_slice(&value.to_le_bytes());
        file
    };
    // Where the number of bytes of the second headline and of the second text are.
    let head = part(1).len();
    let text = head + 4 + FIRST[1].0.len() + 1;
    let no_end = {
        let mut file = whole.clone();
        file[text - 1] = b'x';
        file
    };
    let files = [
        ("whole", whole.clone(), 3, false),
        (
            "old bytes",
            [&whole[..], b"\0\x07old bytes"].concat(),
            3,
            false,
        ),
        ("nobody has written", Vec::new(), 0, false),
        ("no message", 0_i32.to_le_bytes().to_vec(), 0, false),
        ("a part of the number", whole[..3].to_vec(), 0, true),
        ("fewer than none", with(0, -5), 0, true),
        ("more than it holds", with(0, 71), 0, true),
        ("more than there are", with(0, 4), 3, true),
        ("a headline below none", with(head, -1), 1, true),
        ("a headline of nothing", with(head, 0), 1, true),
        ("a text beyond the file", with(text, i32::MAX), 1, true),
        ("a text that ends early", with(text, 3), 1, true),
        ("a headline without an end", no_end, 1, true),
        ("cut in a text", whole[..whole.len() - 1].to_vec(), 2, true),
    ];
    let mut play = Play::start(Build::Sanitize);
    let mut kept = Vec::new();
    for (why, file, messages, damaged) in files {
        fs::write(play.game.lib().join(FILE), &file).unwrap();
        play.game.crash();
        play.come_again();
        let now = play.board();
        let texts: Vec<_> = now.iter().map(|(_, text)| &text[..]).collect();
        assert_eq!(texts, FIRST.map(|(_, text)| text)[..messages], "{why}");
        if damaged {
            kept.push((format!("{FILE}.damaged.{}", kept.len() + 1), file.clone()));
            let line = format!("{FILE} is damaged: {messages} of ");
            assert!(play.game.log().contains(&line), "{why}");
        }
        kept.sort();
        assert!(aside(&play) == kept, "{why}: {:?}", aside(&play));
        let left = fs::read(play.game.lib().join(FILE)).unwrap();
        let expected = if damaged { part(messages) } else { file };
        assert!(left == expected, "{why}");
        for line in ["write another", "Another.", "@"] {
            play.says(play.mira, line);
        }
        let now = play.board();
        assert_eq!(now.len(), messages + 1, "{why}");
        play.is_in_the_file(&now);
    }

    // There is place for ten. The next one stays where it is, and whoever writes is told that it is not saved.
    let damaged = with(0, -5);
    fs::write(play.game.lib().join(FILE), &damaged).unwrap();
    play.game.crash();
    play.come_again();
    for line in ["write another", "Another."] {
        play.says(play.mira, line);
    }
    let told = play.says(play.mira, "@");
    assert!(told.contains("could not be saved"), "{told}");
    assert_eq!(play.board().len(), 1);
    assert!(aside(&play) == kept);
    assert!(fs::read(play.game.lib().join(FILE)).unwrap() == damaged);
    play.end();
}

/// A new file takes the place of the old one, which stays if there is no new one. Whoever has changed
/// the board is told so, and the next change brings all of it into the file.
#[test]
fn a_board_is_saved_as_a_whole_or_somebody_is_told() {
    let mut play = Play::start(Build::Normal);
    let path = play.game.lib().join(FILE);
    let is_file = |path: &Path| fs::metadata(path).unwrap().ino();
    let first = play.board();
    let before = is_file(&path);
    for line in ["write one more", "One more."] {
        play.says(play.mira, line);
    }
    let told = play.says(play.mira, "@");
    assert!(!told.contains("saved"), "{told}");
    assert_ne!(
        is_file(&path),
        before,
        "the file was written over in its place"
    );
    let four = play.board();
    assert_eq!(four[..3], first);
    play.is_in_the_file(&four);

    // No new file can be there.
    let in_the_way = path.with_extension("messages.tmp");
    fs::create_dir(&in_the_way).unwrap();
    for line in ["write is it there", "Is it?"] {
        play.says(play.mira, line);
    }
    let told = play.says(play.mira, "@");
    assert!(told.contains("The board could not be saved"), "{told}");
    let told = play.says(play.god, "remove 1");
    assert!(told.contains("The board could not be saved"), "{told}");
    assert_eq!(play.board().len(), 4);
    play.is_in_the_file(&four);
    assert!(play.game.log().contains("Can't create 3096.messages.tmp"));

    fs::remove_dir(&in_the_way).unwrap();
    let told = play.says(play.god, "remove 1");
    assert!(
        told.contains("removed") && !told.contains("saved"),
        "{told}"
    );
    let now = play.board();
    assert_eq!(now[..2], four[2..]);
    assert_eq!(now[2].1.trim_end(), "Is it?");
    play.is_in_the_file(&now);
    play.end();
}

/// A headline and a text can have any length in the file. They were written into buffers on the stack.
#[test]
fn a_long_message_can_be_read() {
    let mut play = Play::start(Build::Sanitize);
    let (head, text) = ("$".repeat(3_000), "A long line. ".repeat(800));
    fs::write(play.game.lib().join(FILE), file(&[(&head, &text)])).unwrap();
    play.game.crash();
    play.come_again();
    play.game.send(play.mira, "read 1");
    let seen = play.game.see("run 40").clients;
    assert!(seen[&play.mira].text().contains(&head[..1_000]));
    let others = seen[&play.other].text();
    assert!(
        others.contains("Mira reads message 1 titled : $$$"),
        "{others}"
    );
    play.end();
}

/// Both servers do what spec/boards.spock says, whatever two people do at a board, whether or not the
/// file can be written, and whenever the server is killed.
fn check_board(at: usize, server: &str) {
    let walks = spock_test("spec/boards.spock")
        .driver("boards-driver", env!("CARGO_BIN_EXE_boards-driver"))
        .env("SESSION", compile::driver("session", Build::Normal))
        .gives_one(&[agrees("board_cpp"), agrees("board_rust")], at);
    let steps = [
        "takes_shape",
        "is_back",
        "gets",
        "ends",
        "idles",
        "writes_elsewhere",
        "leaves_a_text",
        "removes",
        "stops",
        "stops_while_it_saves",
    ];
    assert_eq!(walks.count(server), [20, 200][at]);
    walks.assert_often(server, 20, &steps);
}

#[test]
fn a_board_conforms_to_its_model_in_cpp() {
    check_board(0, "--cpp");
}

#[test]
fn a_board_conforms_to_its_model_in_rust() {
    check_board(1, "--rust");
}

/// The text of a door is visible while somebody edits it. Retargeting
/// that exit keeps its description. Replacing it ends the old text.
#[test]
fn the_room_keeps_only_the_current_writer() {
    let walks = spock_test("spec/room_edit.spock")
        .driver("boards-driver", env!("CARGO_BIN_EXE_boards-driver"))
        .env("SESSION", compile::driver("session", Build::Normal))
        .gives(&[
            agrees("field_cpp"),
            agrees("field_rust"),
            differs(
                "replaces_just_the_number",
                "Field::replace",
                &["writes", "told"],
            ),
        ]);
    for server in ["--field-cpp", "--field-rust"] {
        walks.assert_often(
            server,
            10,
            &[
                "allow", "begin", "leave", "replace", "line", "memory", "retarget",
            ],
        );
    }
}
