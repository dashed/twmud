//! What is read of the texts that players only look at, such as the news and the help: `boot_db` in
//! db.c, `build_help_index` in modify.c and db.zonehelp.c.

use super::super::text::Text;
use super::Files;
use super::reader::{Findings, Reader, TEXT};
use super::report::{LoadError, Note, Oddity, Problem, Record};
use super::table::starts;

const NEWS: &str = Notice::News.file();
const POLICY: &str = "policy";
const CREDITS: &str = "credits";
const TODAY: &str = Notice::Today.file();
const TODAY_FOR_GODS: &str = Notice::TodayForGods.file();
const INFO: &str = "info";
const STORY: &str = "twstory";
const BACKGROUND: &str = "story";
const HELP: &str = "help";
pub(super) const TOPICS: &str = "help_table";
const GUIDES: &str = "tinyworld.hlp";
const FILES: [&str; 11] = [
    NEWS,
    POLICY,
    CREDITS,
    TODAY,
    TODAY_FOR_GODS,
    INFO,
    STORY,
    BACKGROUND,
    HELP,
    TOPICS,
    GUIDES,
];

pub(super) fn is_wanted(name: &str) -> bool {
    let number = name
        .strip_prefix("greeting/")
        .and_then(|number| number.parse().ok());
    FILES.contains(&name) || number.is_some_and(|number| greeting(number) == name)
}

/// There can be any number of them, from 1 on, up to the first that is missing.
fn greeting(number: usize) -> String {
    format!("greeting/{number}")
}

/// Those that gods change while the server runs: [`notices`](crate::notices).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    News,
    /// The message of the day.
    Today,
    TodayForGods,
}

impl Notice {
    pub const ALL: [Notice; 3] = [Notice::News, Notice::Today, Notice::TodayForGods];

    pub const fn file(self) -> &'static str {
        match self {
            Notice::News => "news",
            Notice::Today => "motd",
            Notice::TodayForGods => "imotd",
        }
    }
}

/// A page that a god can read again from its file, with `file_to_string`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Notice(Notice),
    Policy,
    Credits,
    Info,
    Story,
    Help,
}

impl Page {
    pub(super) const fn file(self) -> &'static str {
        match self {
            Self::Notice(one) => one.file(),
            Self::Policy => POLICY,
            Self::Credits => CREDITS,
            Self::Info => INFO,
            Self::Story => STORY,
            Self::Help => HELP,
        }
    }

    /// The room for it in db.c, including the end.
    fn capacity(self) -> usize {
        match self {
            Self::Notice(Notice::News) => TEXT * 4,
            Self::Story => TEXT * 8,
            _ => TEXT,
        }
    }

    /// `file_to_string` clears the page even if the file is missing, and stops before
    /// the first line that has no room. A long line comes in pieces of TEXT - 1 bytes.
    pub(super) fn reread(self, writings: &mut Writings, bytes: &[u8]) -> super::Reloaded {
        let mut text = Vec::new();
        let mut length = super::Reloaded::Whole;
        let lines = bytes.split_inclusive(|byte| *byte == b'\n');
        for line in lines.flat_map(|line| line.chunks(TEXT - 1)) {
            let end = line
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(line.len());
            if !add_if_it_fits(&mut text, &line[..end], self.capacity()) {
                length = super::Reloaded::Short;
                break;
            }
        }
        let page = match self {
            Self::Notice(notice) => writings.of_notice(notice),
            Self::Policy => &mut writings.policy,
            Self::Credits => &mut writings.credits,
            Self::Info => &mut writings.info,
            Self::Story => &mut writings.story,
            Self::Help => &mut writings.help,
        };
        *page = text.into();
        length
    }
}

fn enough(used: usize, more: usize, room: usize) -> bool {
    room.saturating_sub(used).saturating_sub(more) >= 2
}

fn add_if_it_fits(text: &mut Vec<u8>, line: &[u8], room: usize) -> bool {
    if !enough(text.len(), line.len(), room) {
        return false;
    }
    add_line(text, line);
    true
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A page grows by a whole line and the carriage return, leaving room for the end.
    #[kani::proof]
    #[kani::unwind(6)]
    fn a_line_goes_in_whole_or_stays_out() {
        let (used, more, size): (usize, usize, usize) = kani::any();
        let wanted = used.checked_add(more).and_then(|n| n.checked_add(2));
        assert_eq!(enough(used, more, size), wanted.is_some_and(|n| n <= size));
        kani::cover!(wanted.is_none());
        kani::cover!(more == 4095 && enough(used, more, size));

        let old: [u8; 2] = kani::any();
        let next: [u8; 2] = kani::any();
        let length: usize = kani::any_where(|n| *n <= next.len());
        let next = &next[..length];
        let room: usize = kani::any();
        let mut text = old.to_vec();
        let fits = add_if_it_fits(&mut text, next, room);
        assert!(fits == (old.len() + next.len() + 2 <= room));
        assert!(text[..old.len()] == old);
        if fits {
            assert!(text.len() < room);
            assert!(text[old.len()..text.len() - 1] == *next);
            assert!(text.last() == Some(&b'\r'));
            kani::cover!(text.len() + 1 == room, "just enough");
        } else {
            assert!(text == old);
            kani::cover!(old.len() + next.len() + 1 == room, "no room for the end");
        }
    }
}

/// Texts that are shown as they stand in their files, with a `\r` behind each line.
///
/// The C++ server has a buffer of a fixed size for each, and shows nothing of a file behind the
/// line that has no room in it. At startup there is room for all here. A god who reads a
/// page anew gets the old limit and warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Writings {
    pub news: Text,
    pub policy: Text,
    pub credits: Text,
    /// The message of the day.
    pub today: Text,
    pub today_for_gods: Text,
    pub info: Text,
    pub story: Text,
    /// The story that the menu offers before the game: `story` in db.c.
    pub background: Text,
    /// What `help` shows to whoever asks for nothing.
    pub help: Text,
    /// What somebody reads who connects, one after the other: `load_next_greet` in db.c. There can be
    /// none.
    pub greetings: Vec<Text>,
    /// In the order of the file.
    pub topics: Vec<Topic>,
    /// What there is to say about the zones, in the order of the file.
    pub guides: Vec<Guide>,
    pub notes: Vec<Note>,
}

impl Writings {
    /// Reads all of the files, or says where one is wrong.
    pub fn load(files: &Files) -> Result<Writings, LoadError> {
        let mut findings = Findings::default();
        let mut whole = |name: &str| {
            let mut file = Reader::open(files, name, &mut findings)?;
            let mut text = Vec::new();
            while let Some(line) = file.next_line(usize::MAX) {
                add_line(&mut text, line);
            }
            Ok(file.read(text))
        };
        let news = whole(NEWS)?;
        let policy = whole(POLICY)?;
        let credits = whole(CREDITS)?;
        let today = whole(TODAY)?;
        let today_for_gods = whole(TODAY_FOR_GODS)?;
        let info = whole(INFO)?;
        let story = whole(STORY)?;
        let background = whole(BACKGROUND)?;
        let help = whole(HELP)?;
        let mut greetings = Vec::new();
        while files.get(&greeting(greetings.len() + 1)).is_some() {
            greetings.push(whole(&greeting(greetings.len() + 1))?);
        }
        let topics = topics(&mut Reader::open(files, TOPICS, &mut findings)?, At::Start)?;
        let guides = guides(&mut Reader::open(files, GUIDES, &mut findings)?)?;
        Ok(Writings {
            news,
            policy,
            credits,
            today,
            today_for_gods,
            info,
            story,
            background,
            help,
            greetings,
            topics,
            guides,
            notes: findings.notes,
        })
    }

    /// This is in the file of this one now.
    pub fn publish(&mut self, notice: Notice, file: &[u8]) {
        let mut text = Vec::new();
        for line in file.split_inclusive(|byte| *byte == b'\n') {
            add_line(&mut text, line);
        }
        *self.of_notice(notice) = text.into();
    }

    fn of_notice(&mut self, notice: Notice) -> &mut Text {
        match notice {
            Notice::News => &mut self.news,
            Notice::Today => &mut self.today,
            Notice::TodayForGods => &mut self.today_for_gods,
        }
    }
}

fn add_line(text: &mut Vec<u8>, line: &[u8]) {
    text.extend_from_slice(line);
    text.push(b'\r');
}

/// What `help` shows for some words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topic {
    /// The line with the words, as it stands in the file. It is the first of the text, too.
    pub words: Text,
    pub text: Text,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum At {
    Start,
    Reload,
}

/// A topic goes up to a line that begins with a `#`, and the last up to `#~` or to a `#` on the last
/// line of the file.
pub(super) fn topics(file: &mut Reader, at: At) -> Result<Vec<Topic>, LoadError> {
    let limit = if at == At::Start { usize::MAX } else { TEXT };
    let mut topics = Vec::new();
    while let Some(words) = file.next_line(limit) {
        let mut text = Vec::new();
        add_line(&mut text, words);
        let end = loop {
            let Some(line) = file.next_line(limit) else {
                // build_help_index also accepts a final topic up to the end of the file.
                if at == At::Reload {
                    break &[][..];
                }
                return Err(file.error(Problem::EndsIn("the help on something")));
            };
            if line.starts_with(b"#") {
                break line;
            }
            add_line(&mut text, line);
        };
        // The server shows a topic up to the first # at the beginning of a line, and this is one.
        if words.starts_with(b"#") {
            text.clear();
        }
        // build_help_index drops the last byte even on an unfinished line.
        let words = match at {
            At::Reload if !words.ends_with(b"\n") => &words[..words.len() - 1],
            _ => words,
        };
        let words = words.into();
        let text = file.read(text);
        topics.push(Topic { words, text });
        if end.starts_with(b"#~") {
            break;
        }
    }
    Ok(topics)
}

/// What the help says about a zone. Its number in the file is not that of the zone, and nobody is
/// shown it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guide {
    pub name: Text,
    /// The levels for which it is meant.
    pub lowest: i32,
    pub highest: i32,
    pub creator: Text,
    pub created: Text,
    pub updated: Text,
    pub directions: Text,
    pub overview: Text,
    pub news: Text,
}

/// Behind the last of them stands a number that only ends the file. Where one lacks a text, the
/// server takes the first of the next for it, as for the Undercaves in the shipped file.
fn guides(file: &mut Reader) -> Result<Vec<Guide>, LoadError> {
    let starts = starts(file, |number| (number, Record::Guide(number)))?;
    let mut guides = Vec::new();
    for pair in starts.windows(2) {
        let [guide, next] = pair else {
            unreachable!("two");
        };
        file.record = Some(Record::Guide(guide.number));
        file.go_to(guide.at);
        guides.push(Guide {
            name: file.text()?,
            lowest: file.scan("the lowest level of a zone")?,
            highest: file.scan("the highest level of a zone")?,
            creator: file.text()?,
            created: file.text()?,
            updated: file.text()?,
            directions: file.text()?,
            overview: file.text()?,
            news: file.text()?,
        });
        if file.position() > next.at {
            file.note(Oddity::TakenFromTheNext);
        }
    }
    file.record = None;
    Ok(guides)
}
