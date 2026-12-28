//! Properties of the telnet parsers in the game and `tw connect`.

// ephyra passes a reference to the generated type, which is a Vec here.
#![allow(clippy::ptr_arg)]

use ephyra::prelude::*;
use ephyra::{BoxGen, Source, check_shrinker, gens};
use tw::telnet::{Parser, encode_input};

use crate::{cover, reaches};

const IAC: u8 = 255;

/// One thing a server can send, encoded by [`wire`]. Generating these instead of raw bytes
/// keeps every stream well formed, so the expected text is known without a second parser.
#[derive(Clone, Debug, PartialEq)]
enum Item {
    /// Bytes other than IAC and NUL.
    Text(Vec<u8>),
    /// A literal 0xFF, sent doubled (RFC 854).
    EscapedIac,
    /// Padding after CR in the network virtual terminal, never shown.
    Nul,
    /// WILL 251, WONT 252, DO 253, DONT 254, with an option.
    Negotiate(u8, u8),
    /// A two-byte command such as GA or NOP.
    Command(u8),
    /// `IAC SB <option> <data> IAC SE`, with IAC doubled in the data.
    Sub(u8, Vec<u8>),
}

fn wire(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Text(t) => out.extend(t),
            Item::EscapedIac => out.extend([IAC, IAC]),
            Item::Nul => out.push(0),
            Item::Negotiate(verb, option) => out.extend([IAC, *verb, *option]),
            Item::Command(c) => out.extend([IAC, *c]),
            Item::Sub(option, data) => {
                out.extend([IAC, 250, *option]);
                for &b in data {
                    out.push(b);
                    if b == IAC {
                        out.push(IAC);
                    }
                }
                out.extend([IAC, 240]);
            }
        }
    }
    out
}

/// What a terminal should show for `items`.
fn text(items: &[Item]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        match item {
            Item::Text(t) => out.extend(t),
            Item::EscapedIac => out.push(IAC),
            _ => {}
        }
    }
    out
}

fn valid(items: &Vec<Item>) -> bool {
    items.iter().all(|i| match i {
        Item::Text(t) => t.iter().all(|&b| b != IAC && b != 0),
        Item::Negotiate(verb, _) => (251..=254).contains(verb),
        Item::Command(c) => (241..=249).contains(c),
        _ => true,
    })
}

fn item(g: &mut Source) -> Item {
    match g.int(0u8..=9) {
        0..=3 => {
            let len = g.int(1usize..=12);
            Item::Text(
                (0..len)
                    .map(|_| {
                        if g.bool_with(0.8) {
                            g.int(1u8..=126)
                        } else {
                            g.int(1u8..=254)
                        }
                    })
                    .collect(),
            )
        }
        4 => Item::EscapedIac,
        5 => Item::Nul,
        6 | 7 => {
            // ECHO (1) is the option the server really uses.
            let option = if g.bool() { 1 } else { g.int(0u8..=255) };
            Item::Negotiate(g.int(251u8..=254), option)
        }
        8 => Item::Command(g.int(241u8..=249)),
        _ => {
            let len = g.int(0usize..=8);
            Item::Sub(
                g.int(0u8..=255),
                (0..len).map(|_| *g.pick(&[0, 1, 240, IAC, b'x'])).collect(),
            )
        }
    }
}

fn weight(items: &Vec<Item>) -> u64 {
    items
        .iter()
        .map(|i| match i {
            Item::Text(t) | Item::Sub(_, t) => 1 + t.len() as u64,
            _ => 1,
        })
        .sum()
}

#[ephyra::shrinker]
fn shrink_items(items: &Vec<Item>) -> Vec<Vec<Item>> {
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut fewer = items.clone();
        fewer.remove(i);
        out.push(fewer);
    }
    for i in 0..items.len() {
        if let Item::Text(t) = &items[i]
            && t.len() > 1
        {
            let mut shorter = items.clone();
            shorter[i] = Item::Text(t[..t.len() / 2].to_vec());
            out.push(shorter);
        }
    }
    out
}

fn streams() -> BoxGen<Vec<Item>> {
    (|g: &mut Source| {
        let n = g.int(0usize..=20);
        (0..n).map(|_| item(g)).collect::<Vec<_>>()
    })
    .with_shrink(shrink_items)
    .boxed()
}

/// A stream, and the lengths of the reads it arrives in.
fn split_streams() -> BoxGen<(Vec<Item>, Vec<usize>)> {
    (streams(), gens::vec(gens::int(0usize..=5)).len(0..=60)).boxed()
}

#[derive(Default, Debug, PartialEq)]
struct Seen {
    data: Vec<u8>,
    reply: Vec<u8>,
    /// The echo state after everything has arrived, starting from the terminal's own echo.
    echo: Option<bool>,
}

fn receive<'a>(reads: impl IntoIterator<Item = &'a [u8]>) -> Seen {
    let mut parser = Parser::new();
    let mut seen = Seen::default();
    for read in reads {
        let out = parser.feed(read);
        seen.data.extend(out.data);
        seen.reply.extend(out.reply);
        seen.echo = out.local_echo.or(seen.echo);
    }
    seen
}

#[test]
fn generator_and_shrinker_hold() {
    check_shrinker(
        &Config::default().tests(3_000).name("telnet_shrinker"),
        streams(),
        valid,
        weight,
    )
    .assert_passed();
}

/// The other end of the line. Observe the actual replies as well as the option
/// left in force when the last piece has arrived.
fn at_server<'a>(reads: impl IntoIterator<Item = &'a [u8]>) -> (Vec<u8>, Vec<[u8; 3]>, bool) {
    let mut terminal = game::session::gmcp::Terminal::default();
    let mut data = Vec::new();
    let mut replies = Vec::new();
    let mut client = game::client::Client::new();
    for read in reads {
        data.extend(client.hears_from_terminal(&mut terminal, read.to_vec()));
        let count = client.unread().len();
        for reply in client.unread().chunks(3) {
            replies.push(reply.try_into().expect("a whole option reply"));
        }
        assert_eq!(client.took(count), 0);
    }
    (data, replies, terminal.enabled())
}

/// TCP does not keep message boundaries, so the result cannot depend on them.
#[test]
fn splitting_reads_changes_nothing() {
    // The first DO accepts the offer. Only the changes of mind get replies.
    let changes = [IAC, 253, 201, IAC, 254, 201, b'a', IAC, 253, 201];
    let expected = (vec![b'a'], vec![[IAC, 252, 201], [IAC, 251, 201]], true);
    assert_eq!(at_server([changes.as_slice()]), expected);
    assert_eq!(at_server(changes.chunks(1)), expected);
    let outcomes = ["a command arrives in parts"];
    reaches(&outcomes, 30_000, split_streams(), |(items, lens)| {
        receive_in_parts(&items, &lens);
    });
}

fn receive_in_parts(items: &[Item], lens: &[usize]) {
    let bytes = wire(items);
    let mut reads = Vec::new();
    let mut rest = &bytes[..];
    for len in lens {
        let (read, tail) = rest.split_at(*len.min(&rest.len()));
        reads.push(read);
        rest = tail;
    }
    let in_parts = !rest.is_empty() && reads.iter().any(|read| read.last() == Some(&IAC));
    reads.push(rest);
    cover(in_parts, "a command arrives in parts");
    let complete = at_server([bytes.as_slice()]);
    assert_eq!(complete.0, text(items));
    assert_eq!(at_server(reads.iter().copied()), complete);
    assert_eq!(receive(reads), receive([&bytes[..]]));
}

/// RFC 854: commands are not text, a doubled IAC is one 0xFF, and NUL is padding.
#[test]
fn only_text_reaches_the_terminal() {
    reaches(&[], 30_000, streams(), |items: Vec<Item>| {
        assert_eq!(receive([&wire(&items)[..]]).data, text(&items));
    });
}

/// RFC 861 gives option 255 (Extended-Options-List) its own subnegotiation, so the byte
/// after SB is an option even when it is 255.
#[test]
fn subnegotiation_of_option_255_ends() {
    let items = [Item::Sub(255, vec![IAC]), Item::Text(b"shown".to_vec())];
    assert_eq!(receive([&wire(&items)[..]]).data, b"shown");
}

/// Every reply refuses or answers an option: `IAC DO|DONT|WONT <option>`, and accepts only
/// ECHO. Each request that changes nothing gets no reply, so the two sides cannot loop.
#[test]
fn replies_are_refusals_or_echo() {
    let outcomes = ["a refusal", "echo accepted", "no reply"];
    reaches(&outcomes, 30_000, streams(), |items| check_replies(&items));
}

fn check_replies(items: &[Item]) {
    let reply = receive([&wire(items)[..]]).reply;
    let accepted = |command: &[u8]| command[1] == 253;
    cover(reply.chunks(3).any(|c| !accepted(c)), "a refusal");
    cover(reply.chunks(3).any(accepted), "echo accepted");
    cover(reply.is_empty(), "no reply");
    let requests = items
        .iter()
        .filter(|i| matches!(i, Item::Negotiate(..)))
        .count();
    assert_eq!(reply.len() % 3, 0, "a partial reply: {reply:?}");
    assert!(
        reply.len() / 3 <= requests,
        "more replies than requests: {reply:?}"
    );
    for command in reply.chunks(3) {
        assert_eq!(command[0], IAC);
        assert!(
            (252..=254).contains(&command[1]),
            "never offers WILL: {command:?}"
        );
        assert!(
            command[1] != 253 || command[2] == 1,
            "accepts an option other than ECHO: {command:?}"
        );
    }
}

/// The last ECHO command decides whether typed passwords are hidden.
#[test]
fn echo_follows_the_last_command() {
    let outcomes = ["hidden", "shown again", "no command"];
    reaches(&outcomes, 30_000, streams(), |items| {
        let expected = items.iter().rev().find_map(|i| match i {
            Item::Negotiate(251, 1) => Some(false),
            Item::Negotiate(252, 1) => Some(true),
            _ => None,
        });
        cover(expected == Some(false), "hidden");
        cover(expected == Some(true), "shown again");
        cover(expected.is_none(), "no command");
        assert_eq!(receive([&wire(&items)[..]]).echo, expected);
    });
}

/// Any bytes at all, well formed or not, are read without a panic or a stray command byte
/// being invented: the output is never longer than the input.
#[test]
fn arbitrary_bytes_are_safe() {
    reaches(
        &[],
        30_000,
        gens::vec(gens::int(0u8..=255)).len(0..=200),
        |bytes: Vec<u8>| {
            assert!(receive([&bytes[..]]).data.len() <= bytes.len());
        },
    );
}

/// Typed input survives the trip: undoing CR LF and IAC doubling gives back what was typed.
#[test]
fn typed_input_round_trips() {
    reaches(
        &[],
        30_000,
        gens::vec(gens::int(0u8..=255)).len(0..=80),
        |typed: Vec<u8>| {
            // A typed CR is sent as it is, and the server treats it as a line end like LF
            // (ISNEWL in src/comm.c), so it is left out here.
            let typed: Vec<u8> = typed.into_iter().filter(|&b| b != b'\r').collect();
            let sent = encode_input(&typed);
            let mut back = Vec::new();
            let mut bytes = sent.iter().copied().peekable();
            while let Some(b) = bytes.next() {
                match b {
                    IAC => assert_eq!(bytes.next(), Some(IAC), "a lone IAC in {sent:?}"),
                    b'\r' => {
                        assert_eq!(bytes.next(), Some(b'\n'), "CR without LF in {sent:?}");
                        back.push(b'\n');
                        continue;
                    }
                    _ => {}
                }
                back.push(b);
            }
            assert_eq!(back, typed);
        },
    );
}
