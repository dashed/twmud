//! Texts that somebody only reads, and the same for everybody: the news and the help, `do_news` to
//! `do_twstory`, `do_help`, `do_helptopics` and `do_zones` in act.info.c, and `do_read_motd` in
//! act.wizard.c.

use std::fmt::Display;

use crate::commands::{first_that_counts, says_nothing, without_space};
use crate::find::{is_named, whole_number};
use crate::telling::{Pages, Telling};
use crate::world::live::{CharacterId, Kind};
use crate::world::template::{Guide, Topic};
use crate::world::text::Text;

/// Shows one of the [`Writings`](crate::world::template::Writings).
pub fn read(game: &mut impl Pages, who: CharacterId, text: &Text) {
    game.page(who, text.as_bytes());
}

/// What there is help on, found by its words: `help_index`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Help {
    /// For whoever asks for nothing.
    page: Text,
    /// In the order of their words, and those with the same word in that of the file.
    entries: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    /// In small letters. It is more than one word where the file has them between quotes.
    word: Vec<u8>,
    text: Text,
}

impl Help {
    pub fn new(page: &Text, topics: &[Topic]) -> Help {
        let mut entries = Vec::new();
        for topic in topics {
            let mut rest = topic.words.as_bytes();
            loop {
                let (word, behind) = next_word(rest);
                if word.is_empty() {
                    break;
                }
                rest = behind;
                if !says_nothing(&word) {
                    let text = topic.text.clone();
                    entries.push(Entry { word, text });
                }
            }
        }
        entries.sort_by(|a, b| a.word.cmp(&b.word));
        let page = page.clone();
        Help { page, entries }
    }

    /// Those with this word. If there are none, those with a word that begins like that. Whether
    /// letters are capital makes no difference.
    fn on(&self, asked: &[u8]) -> &[Entry] {
        let asked = asked.to_ascii_lowercase();
        let first = self.entries.partition_point(|entry| entry.word < asked);
        let from = &self.entries[first..];
        let same = from.partition_point(|entry| entry.word == asked);
        let begin = from.partition_point(|entry| entry.word.starts_with(&asked));
        &from[..if same > 0 { same } else { begin }]
    }
}

/// The next word of a line of them, or what stands between the next quotes, in small letters:
/// `one_word` in modify.c. What is no ASCII ends it.
fn next_word(line: &[u8]) -> (Vec<u8>, &[u8]) {
    let line = without_space(line);
    let (first, line) = match line.strip_prefix(b"\"") {
        Some(quoted) => (b' ', quoted),
        None => (b'!', line),
    };
    let is_quoted = first == b' ';
    let ends = |byte: &u8| !(first..0x80).contains(byte) || is_quoted && *byte == b'"';
    let (word, rest) = line.split_at(line.iter().position(ends).unwrap_or(line.len()));
    let rest = rest
        .strip_prefix(b"\"")
        .filter(|_| is_quoted)
        .unwrap_or(rest);
    (word.to_ascii_lowercase(), rest)
}

/// What there is on something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// To be read page by page.
    Long(Vec<u8>),
    Short(&'static str),
    /// Nothing is on it, which somebody should write: this is for the log.
    Unknown(&'static str, Vec<u8>),
}

/// Somebody types `help` and this behind it.
pub fn help(game: &mut impl Pages, who: CharacterId, argument: &[u8], help: &Help) {
    match help.answer(argument) {
        Answer::Long(text) => game.page(who, &text),
        Answer::Short(text) => game.tell(who, text),
        Answer::Unknown(text, line) => {
            game.log(&line);
            game.tell(who, text);
        }
    }
}

impl Help {
    /// The help on what the argument says, or on what begins like that.
    pub fn answer(&self, argument: &[u8]) -> Answer {
        let asked = without_space(argument);
        if asked.is_empty() {
            return Answer::Long(self.page.as_bytes().to_vec());
        }
        // The file ends the topics with a #.
        if asked == b"#" || self.entries.is_empty() {
            return Answer::Short("No help available.\n\r");
        }
        let found = self.on(asked);
        let (Some(first), Some(last)) = (found.first(), found.last()) else {
            let line = [b"No help on: ", asked].concat();
            return Answer::Unknown("\r\nNo help on that topic.\r\n", line);
        };
        let mut text = Vec::new();
        if first.word == last.word {
            for entry in found {
                text.extend_from_slice(entry.text.as_bytes());
            }
        } else {
            text.extend_from_slice(b"\r\nThe help topics matching that string are:\r\n");
            for entry in found {
                text.extend_from_slice(&entry.word);
                text.extend_from_slice(b"\r\n");
            }
        }
        Answer::Long(text)
    }
}

/// All that there is help on. Whoever is in the body of a monster reads nothing.
pub fn topics(game: &mut impl Pages, who: CharacterId, help: &Help) {
    let is = game.world().character(who).map(|is| is.kind());
    if is != Some(Kind::Player) {
        return;
    }
    let mut text = b"The following help topics are available to you:\n\r\n\r".to_vec();
    for (which, entry) in help.entries.iter().enumerate() {
        text.extend_from_slice(&entry.word);
        text.resize(text.len() + 25usize.saturating_sub(entry.word.len()), b' ');
        if which % 3 == 2 {
            text.extend_from_slice(b"\n\r");
        }
    }
    let total = help.entries.len();
    let total = format!("\n\rTotal number of help topics on system: {total}\n\r");
    text.extend_from_slice(total.as_bytes());
    game.page(who, &text);
}

/// What there is to say about a zone, or about all of them, or those for a level: `do_zones`.
pub fn zones(game: &mut impl Pages, who: CharacterId, argument: &[u8], guides: &[Guide]) {
    let (asked, _) = first_that_counts(argument);
    if asked.is_empty() {
        return list(game, who, guides, |_| true);
    }
    // "l" alone is for level 0.
    if let Some(level) = asked.strip_prefix(b"l").and_then(number) {
        let is_for_it = |guide: &Guide| (guide.lowest..=guide.highest).contains(&level);
        return list(game, who, guides, is_for_it);
    }
    let found = match number(&asked) {
        Some(place) => usize::try_from(place)
            .ok()
            .and_then(|place| guides.get(place)),
        None => guides
            .iter()
            .rfind(|guide| is_named(&asked, guide.name.as_bytes())),
    };
    let Some(guide) = found else {
        return game.tell(who, "That zone does not seem to exist.\n\r");
    };
    let levels = format!("\n\rLevels {} through {}", guide.lowest, guide.highest);
    let text = [
        b"\n\r",
        guide.name.as_bytes(),
        b" by ",
        guide.creator.as_bytes(),
        b" ",
        guide.created.as_bytes(),
        levels.as_bytes(),
        b"\n\r\n\rDirections:\n\r",
        guide.directions.as_bytes(),
        b"\n\r\n\rOverview:\n\r",
        guide.overview.as_bytes(),
        b"\n\r\n\rUpdate info:\n\r",
        guide.news.as_bytes(),
        b"\n\r",
    ];
    game.page(who, &text.concat());
}

/// A digit or more, or none for 0, and maybe a dot with more of them, which say nothing: what
/// `is_number` lets through to `atoi`.
fn number(word: &[u8]) -> Option<i32> {
    let mut parts = word.split(|byte| *byte == b'.');
    let whole = whole_number(parts.next()?);
    let behind = parts.next().unwrap_or_default();
    match parts.next() {
        Some(_) => None,
        None => whole_number(behind).and(whole),
    }
}

/// Those that are shown, with the number by which one asks for more.
fn list(
    game: &mut impl Pages,
    who: CharacterId,
    guides: &[Guide],
    is_shown: impl Fn(&Guide) -> bool,
) {
    let mut text = b"\n\r".to_vec();
    row(
        &mut text,
        ["Num", "Min", "Max"],
        [b"Name", b"Creator", b"Updated"],
    );
    text.extend_from_slice(b"\n\r");
    text.resize(text.len() + 77, b'-');
    for (place, guide) in guides.iter().enumerate() {
        if is_shown(guide) {
            text.extend_from_slice(b"\n\r");
            let numbers = [place as i32, guide.lowest, guide.highest];
            let texts = [&guide.name, &guide.creator, &guide.updated];
            row(&mut text, numbers, texts.map(Text::as_bytes));
        }
    }
    text.extend_from_slice(b"\n\r");
    game.page(who, &text);
}

fn row(text: &mut Vec<u8>, numbers: [impl Display; 3], texts: [&[u8]; 3]) {
    let ([place, lowest, highest], [name, creator, updated]) = (numbers, texts);
    text.extend_from_slice(format!("  {place:>3}  ").as_bytes());
    cell(text, name, 25);
    text.extend_from_slice(format!("   {lowest:>3}  {highest:>3}  ").as_bytes());
    cell(text, creator, 16);
    text.extend_from_slice(b"  ");
    cell(text, updated, 9);
}

/// So many bytes of a text, or spaces where there are fewer.
fn cell(row: &mut Vec<u8>, text: &[u8], width: usize) {
    let end = row.len() + width;
    row.extend_from_slice(&text[..text.len().min(width)]);
    row.resize(end, b' ');
}
