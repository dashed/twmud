//! What is on its way to a client, in the whole game: it arrives whole and in order, however long it
//! is, and what waits for somebody who reads nothing does not grow without end.

use conformance::compile::Build;
use conformance::session::{Game, PASSWORD, Seen, hex};
use conformance::telling::PLR_COLOR;

/// `PLR_CONTINUOUS`: they read all of a text at once, and not page by page.
const PLR_CONTINUOUS: i64 = 1 << 1;
/// Where the players are, and nobody else.
const ROOM: i64 = 373;

fn player(game: &mut Game, name: &str) -> u32 {
    let player = game.make(name);
    game.types(player, "1");
    game.see(&format!("place {name} {ROOM}"));
    player
}

/// Each line of a list, without the colors. What comes below each page is not one, nor what the
/// command says below a list, which is on the first page.
fn lines(text: &str) -> Vec<String> {
    let mut parts = text.split('\x1b');
    let mut plain = parts.next().unwrap().to_owned();
    plain.extend(parts.map(|part| part.split_once('m').map_or("", |(_, rest)| rest)));
    let lines = plain.split(['\n', '\r']).map(str::trim_end);
    let below = ["***", "For a listing of", ">"];
    let of_the_list = |line: &&str| !line.is_empty() && !below.iter().any(|b| line.starts_with(b));
    lines.filter(of_the_list).map(str::to_owned).collect()
}

/// A piece of text had room for 4,096 letters on its way out. Page by page nobody noticed, but
/// whoever had typed "continuous" read only the beginning of a long list.
#[test]
fn all_at_once_is_as_much_as_page_by_page() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let player = player(&mut game, "mira");
    for (command, most) in [
        ("allspells", 60),
        ("allskills", 40),
        ("levels warrior", 10),
        ("commands", 20),
    ] {
        game.see("set mira flags 0");
        let mut pages = Vec::new();
        let mut page = lines(&game.types(player, command).text());
        for _ in 0..most {
            pages.append(&mut page);
            page = lines(&game.types(player, "").text());
        }
        for flags in [PLR_CONTINUOUS, PLR_CONTINUOUS | PLR_COLOR] {
            game.see(&format!("set mira flags {flags}"));
            let text = game.types(player, command).text();
            assert!(text.len() > 4096, "{command}: {} letters", text.len());
            assert_eq!(lines(&text), pages, "{command}");
        }
    }
    game.end();
}

/// With all codes for colors in it, a text had room for 32,768 letters, and ended the server.
#[test]
fn a_text_of_any_length_gets_its_colors() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let god = player(&mut game, "zorbane");
    game.see("set zorbane trust 9");
    for _ in 0..800 {
        game.see("give zorbane 10938");
    }
    game.types(god, "drop all");
    game.see(&format!("set zorbane flags {}", PLR_CONTINUOUS | PLR_COLOR));
    let text = game.types(god, "stat room").text();
    assert!(text.len() > 32_768, "{} letters", text.len());
    let boots = "gload boots spirit travel traveller travellers";
    assert_eq!(text.matches(boots).count(), 800);

    // And one that grows as much as a text can: a code has three letters, and becomes seven.
    let codes = "$Cw".repeat(8_000);
    game.see(&format!("page zorbane {}", hex(codes.as_bytes())));
    let text = game.see("pulse").clients[&god].text();
    assert_eq!(text.matches("\x1b[37;1m").count(), 8_000);
    game.end();
}

/// So much may wait: `MOST_WAITING` in comm.h, and `Client::MOST_UNREAD` in Rust.
const MOST: usize = game::client::Client::MOST_UNREAD;

/// Somebody who reads all of a text at once.
struct Reader {
    game: Game,
    client: u32,
    /// The bytes of the list that they ask for.
    list: usize,
}

impl Reader {
    fn new() -> Reader {
        let mut game = Game::start(Build::Normal);
        game.start_again(1);
        let client = player(&mut game, "mira");
        game.see(&format!("set mira flags {PLR_CONTINUOUS}"));
        // With a prompt, and an empty line before each.
        let list = game.types(client, "allspells").got.len();
        assert!((14_000..15_000).contains(&list), "{list} bytes");
        Reader { game, client, list }
    }

    /// From now on they read so many bytes in a pulse.
    fn reads(&mut self, most: usize) {
        self.game.see(&format!("reads {} {most}", self.client));
    }

    /// So many more lists wait for them, and a pulse goes by.
    fn lists(&mut self, count: usize) -> Seen {
        let line = hex(b"allspells");
        for _ in 0..count {
            self.game.see(&format!("do mira {line}"));
        }
        self.game.see("pulse")
    }

    fn has_a_link(&self, seen: &Seen) -> bool {
        seen.clients[&self.client].state.is_some()
    }
}

/// What waited for somebody who read nothing grew without end. They lose their link now, as somebody
/// does whose client speaks GMCP. Their character stays, and they can take it over again.
#[test]
fn whoever_reads_nothing_is_given_up() {
    let mut mira = Reader::new();
    let reads = player(&mut mira.game, "zorbane");
    mira.reads(0);
    // The system takes the first of it, and the connection is full.
    let seen = mira.lists(30);
    assert!(mira.has_a_link(&seen));
    let most = MOST / mira.list;
    let seen = mira.lists(most - 1);
    assert!(mira.has_a_link(&seen), "given up too early");
    let seen = mira.lists(3);
    assert!(!mira.has_a_link(&seen), "not given up");
    assert!(seen.clients[&reads].state.is_some());
    let body = |seen: &Seen| {
        let mut bodies = seen.bodies.iter().filter(|body| body.name == "Mira");
        let body = bodies.next().expect("still there");
        assert!(bodies.next().is_none());
        (body.by, body.room)
    };
    assert_eq!(body(&seen), (None, ROOM));

    let mut game = mira.game;
    let (again, _) = game.connect("10.0.0.1");
    game.see("pulse");
    game.types(again, "mira");
    let text = game.types(again, PASSWORD).text();
    assert!(text.contains("Reconnecting."), "{text}");
    assert_eq!(body(&game.see("pulse")), (Some(again), ROOM));
    assert!(lines(&game.types(again, "allspells").text()).len() > 100);
    game.end();
}

/// Whoever reads slowly keeps the link, also when a lot has gathered for them once.
#[test]
fn whoever_reads_slowly_keeps_the_link() {
    let mut mira = Reader::new();
    mira.reads(4_000);
    let mut read = 0;
    for pulse in 0..600 {
        // Nearly as much as can wait, twice, and then nothing.
        let count = match pulse {
            0 => 30,
            1 | 300 => MOST / mira.list - 1,
            _ => 0,
        };
        let seen = mira.lists(count);
        assert!(mira.has_a_link(&seen), "given up in pulse {pulse}");
        read += seen.clients[&mira.client].got.len();
    }
    assert!(read > 200_000, "{read} bytes");
    mira.reads(1 << 16);
    // What the system still had for them, and then a whole list.
    mira.lists(0);
    mira.lists(0);
    assert_eq!(
        mira.game.types(mira.client, "allspells").got.len(),
        mira.list
    );
    mira.game.end();
}
