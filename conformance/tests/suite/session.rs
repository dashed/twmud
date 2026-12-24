//! What a connection is in the middle of, from the greeting to the menu and back, and who
//! controls which body.

use conformance::compile::Build;
use conformance::session::{Client, Game, PASSWORD, hex, state, unhex};

/// What the server sends before every answer to a line that is not a command.
const ECHO_ON: &[u8] = b"\xff\xfc\x01\r\n\0";

/// Somebody at the menu begins a description of themselves.
fn describing(game: &mut Game) -> u32 {
    game.start_again(1);
    let client = game.make("zorbane");
    assert_eq!(game.types(client, "2").state, Some(state::DESCRIBING));
    client
}

/// Somebody in the game writes a text of at most so many bytes.
fn writing(game: &mut Game, most: usize) -> u32 {
    game.start_again(1);
    let client = game.make("zorbane");
    assert_eq!(game.types(client, "1").state, Some(state::PLAYING));
    game.see(&format!("write zorbane {most}"));
    client
}

// ---- compat/0100 ----

/// Each of these ended the server, or used memory that was not its own.
#[test]
fn nobody_crashes_the_game_from_the_line_editor() {
    let mut game = Game::start(Build::Sanitize);
    let before = game.sanitizer_reports();

    // compat/0101: the paper that somebody writes on is gone.
    game.start_again(1);
    let client = game.make("zorbane");
    game.types(client, "1");
    game.see("give zorbane 16"); // a quill
    game.see("give zorbane 18"); // a parchment
    game.types(client, "write parchment with quill");
    assert_eq!(game.types(client, "dear").text(), "02] ");
    game.see(&format!("do zorbane {}", hex(b"junk parchment")));
    let answer = game.types(client, "friend").text();
    assert!(
        answer.contains("You have nothing left to write on."),
        "{answer}"
    );

    let client = describing(&mut game);
    let answer = game.types(client, ".m").text();
    assert!(answer.contains("Used: [0]"), "{answer}");

    let client = describing(&mut game);
    for line in ["one", "two", "three", "four", "five"] {
        game.types(client, line);
    }
    let answer = game.types(client, ".d 5 2").text();
    assert_eq!(answer, "\n\r0 line(s) deleted.\n\r06] ");

    let client = describing(&mut game);
    game.types(client, "a");
    let long = "x".repeat(60);
    let mut answers = (0..6).map(|_| game.types(client, &format!(".i 1 {long}")).text());
    assert_eq!(answers.next().unwrap(), "\n\rLine inserted...\n\r03] ");
    assert_eq!(answers.last().unwrap(), "\n\rString too long.\n\r05] ");
    // 3 lines of 62 and one of 3: 51 are left.
    let answer = game.types(client, &format!(".r 4 {}", &long[..53])).text();
    assert_eq!(answer, "\n\rString too long.\n\r05] ");
    let answer = game.types(client, &format!(".r 4 {}", &long[..52])).text();
    assert_eq!(answer, "\n\r1 line(s) replaced.\n\r05] ");
    let answer = game.types(client, "b").text();
    assert!(
        answer.starts_with("String too long - Truncated.\n\r"),
        "{answer}"
    );

    let client = writing(&mut game, 2048);
    for _ in 0..600 {
        game.types(client, "");
    }
    let answer = game.types(client, ".l 598").text();
    assert!(answer.contains("598] \n\r"), "{answer}");
    game.types(client, ".i 1 first");
    let answer = game.types(client, ".d 600 601").text();
    assert!(answer.contains("2 line(s) deleted."), "{answer}");

    // A page, and the one after it; and a page of more than 4096 bytes.
    let client = writing(&mut game, 10_000);
    let line = "y".repeat(254);
    for _ in 0..30 {
        game.types(client, &line);
    }
    let answer = game.types(client, ".v 7").text();
    assert_eq!(answer.matches(&line).count(), 1, "{answer}");
    let mut pages = game.types(client, ".p").text();
    for _ in 0..2 {
        pages += &game.types(client, "").text();
    }
    let lines = pages.matches(&line[..200]).count();
    assert!((29..=31).contains(&lines), "{lines} of 30 lines: {pages}");

    assert_eq!(game.sanitizer_reports(), before);
    game.end();
}

/// `help lineeditor`, command by command.
#[test]
fn the_line_editor_does_what_its_help_says() {
    let mut game = Game::start(Build::Normal);
    let deleted = "\n\r1 line(s) deleted.\n\r";
    let replaced = "\n\r1 line(s) replaced.\n\r";
    let inserted = "\n\rLine inserted...\n\r";
    let all = "one\n\rtwo\n\rthree\n\rfour\n\r";
    for (command, answer, text) in [
        (".l", " 1] one\n\r 2] two\n\r 3] three\n\r 4] four\n\r", all),
        (".l 2", " 2] two\n\r", all),
        (".l 2 3", " 2] two\n\r 3] three\n\r", all),
        (".l 3 9", " 3] three\n\r 4] four\n\r", all),
        (".l 3 2", "", all),
        (".v 4", "four\n\r", all),
        (".v 2 3", "two\n\rthree\n\r", all),
        (".p 4", "four\n\r", all),
        (".p 2 3", "two\n\rthree\n\r", all),
        (".d", deleted, "one\n\rtwo\n\rthree\n\r"),
        (".d 2", deleted, "one\n\rthree\n\rfour\n\r"),
        (".d 2 3", "\n\r2 line(s) deleted.\n\r", "one\n\rfour\n\r"),
        (
            ".i 3 x y",
            inserted,
            "one\n\rtwo\n\rx y\n\rthree\n\rfour\n\r",
        ),
        (".i x y", inserted, "one\n\rtwo\n\rthree\n\rx y\n\rfour\n\r"),
        (
            ".i 2 3 x",
            inserted,
            "one\n\r3 x\n\rtwo\n\rthree\n\rfour\n\r",
        ),
        (".i 2", inserted, "one\n\r\n\rtwo\n\rthree\n\rfour\n\r"),
        (".r 3 x y", replaced, "one\n\rtwo\n\rx y\n\rfour\n\r"),
        (".r x y", replaced, "one\n\rtwo\n\rthree\n\rx y\n\r"),
        (".r 2 3 x", replaced, "one\n\r3 x\n\rthree\n\rfour\n\r"),
        (".r 2", replaced, "one\n\r\n\rthree\n\rfour\n\r"),
    ] {
        let client = describing(&mut game);
        for line in ["one", "two", "three", "four"] {
            game.types(client, line);
        }
        let said = game.types(client, command).text();
        let prompt = format!("{:02}] ", text.matches("\n\r").count() + 1);
        assert_eq!(said, format!("{answer}{prompt}"), "{command}");
        let shown = game.types(client, ".v").text();
        assert_eq!(shown, format!("{text}{prompt}"), "{command}");
    }
    game.end();
}

// ---- compat/0101 ----

const BOARD: i64 = 399;

#[test]
fn who_dies_while_writing_or_reading_is_done_with_it() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let story = unhex(game.ask("texts")[2].strip_prefix("story ").unwrap());

    let writer = game.make("zorbane");
    game.types(writer, "1");
    game.see(&format!("place zorbane {BOARD}"));
    game.types(writer, "write hello");
    assert_eq!(game.types(writer, "line").text(), "02] ");
    game.see("kill zorbane");
    game.see("pulse");
    let menu = game.types(writer, "3");
    assert_eq!(menu.state, Some(state::MENU));
    assert!(menu.got == [ECHO_ON, &story].concat(), "{}", menu.text());

    let other = game.make("melkorin");
    game.types(other, "1");
    game.see(&format!("place melkorin {BOARD}"));
    let answer = game.types(other, "write foo").text();
    assert!(answer.contains("Write your message."), "{answer}");
    game.types(other, "@");
    let answer = game.types(other, "read 1").text();
    assert!(
        answer.contains("line\n\r"),
        "what was written stays: {answer}"
    );
    assert!(!answer.contains("3\n\r"), "{answer}");

    // The same for whoever has more pages to read.
    game.types(writer, "1");
    game.see(&format!(
        "page zorbane {}",
        hex("a line\n\r".repeat(50).as_bytes())
    ));
    game.see("kill zorbane");
    game.types(writer, "1");
    let answer = game.types(writer, "say hi").text();
    assert!(answer.contains("You say 'hi'"), "{answer}");
    game.end();
}

// ---- compat/0102 ----

/// Somebody connects and types this name and password.
fn log_in(game: &mut Game, name: &str) -> (u32, Client) {
    let (client, _) = game.connect("10.0.0.2");
    game.see("pulse");
    game.types(client, name);
    (client, game.types(client, PASSWORD))
}

#[test]
fn whom_a_god_turns_away_stays_away() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let victim = game.make("zorbane");
    game.types(victim, "1");
    let god = game.make("melkorin");
    game.types(god, "1");
    game.see("set melkorin trust 9");
    game.see("set melkorin level 60");

    game.send(god, "deny zorbane");
    let seen = game.see("pulse");
    assert_eq!(seen.clients[&victim].state, None);
    let answer = seen.clients[&victim].text();
    assert!(
        answer.contains("You have been Denied Access. Bye."),
        "{answer}"
    );
    let denied = "\n\rYou have been denied access.\n\r";
    let (_, answer) = log_in(&mut game, "zorbane");
    assert_eq!(
        (answer.state, answer.got),
        (None, [ECHO_ON, denied.as_bytes()].concat())
    );
    // Without a body it is the save that says so.
    game.see("gone zorbane");
    let (client, _) = log_in(&mut game, "zorbane");
    game.types(client, "");
    let answer = game.types(client, "1");
    assert_eq!(
        (answer.state, answer.got),
        (None, [ECHO_ON, denied.as_bytes()].concat())
    );

    let victim = game.make("korbath");
    game.types(victim, "1");
    game.types(god, "meteor korbath");
    let mut seen = game.see("pulse");
    for _ in 0..12 {
        seen = game.see("hour");
    }
    assert!(seen.bodies.iter().all(|body| body.name != "Korbath"));
    assert_eq!(game.saved("korbath").len(), 0);
    game.end();
}

// ---- compat/0103 ----

#[test]
fn nobody_is_led_into_a_dead_end_at_the_login() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    // A name of one letter, twice: to make it, and to come back.
    let client = game.make("q");
    assert_eq!(game.types(client, "1").state, Some(state::PLAYING));
    assert_eq!(
        game.saved("q")["hash"],
        game.ask("hash 736563726574 5151")[0]
    );
    game.see("hangup 1");
    game.see("pulse");
    let (client, answer) = log_in(&mut game, "q");
    assert_eq!(answer.state, Some(state::PLAYING));

    // Choice 6 is for whoever was saved in the world and not at an inn.
    game.see("gone q");
    game.types(client, "0");
    let elsewhere = |game: &mut Game| {
        let (client, _) = log_in(game, "q");
        game.types(client, "");
        game.types(client, "6");
        (client, game.types(client, "1"))
    };
    let (client, answer) = elsewhere(&mut game);
    assert_eq!(answer.state, Some(state::PLAYING), "{}", answer.text());
    game.see("place q 3008");
    game.see("pulse");
    assert_eq!(game.types(client, "rent").state, Some(state::MENU));
    game.types(client, "0");
    let (_, answer) = elsewhere(&mut game);
    assert_eq!(answer.state, Some(state::MENU));
    assert!(
        answer
            .text()
            .contains("only valid when you have been auto-saved")
    );

    // Who types a name that somebody is making a character with.
    let (client, _) = game.connect("10.0.0.1");
    game.see("pulse");
    game.types(client, "zorbane");
    for (password, told) in [
        ("foo", "Illegal password.  Please contact an imp.\n\r"),
        ("", "Sorry zero length password is illegal.\n\r"),
    ] {
        let (other, _) = game.connect("10.0.0.2");
        game.see("pulse");
        game.types(other, "zorbane");
        let answer = game.types(other, password);
        let got = [ECHO_ON, told.as_bytes()].concat();
        assert_eq!((answer.state, answer.got), (None, got));
    }

    // Who has asked the gods for the last time to be let in.
    game.ask("door newcomers 1");
    for line in ["y", PASSWORD, PASSWORD, "1", "m", "1", "1", "", "", ""] {
        assert!(game.types(client, line).state.is_some());
    }
    let answer = game.types(client, "");
    assert_eq!(answer.state, None);
    assert!(answer.text().ends_with("Goodbye."), "{}", answer.text());
    game.end();
}

/// Somebody takes over a character while another connection has no name: its player said no when
/// asked whether the name is right, or cannot come in, or waits to take over a character that
/// somebody is still making.
#[test]
fn whoever_takes_over_can_be_beside_somebody_without_a_name() {
    let mut game = Game::start(Build::Normal);
    for (seed, nameless) in ["says no", "is refused", "takes over"].iter().enumerate() {
        game.start_again(seed as u64);
        let old = game.make("zorbane");
        for client in [2, 3] {
            game.connect("10.0.0.2");
            game.see("pulse");
            match *nameless {
                "says no" => {
                    game.types(client, "korbath");
                    assert_eq!(game.types(client, "n").state, Some(state::NAME));
                }
                "is refused" => {
                    game.ask("door locked 1");
                    assert_eq!(game.types(client, "korbath").state, Some(state::REFUSED));
                }
                _ => {
                    game.types(client, "korbath");
                }
            }
        }
        let (client, _) = game.connect("10.0.0.3");
        game.see("pulse");
        game.types(client, "zorbane");
        game.send(client, &format!("{PASSWORD}\n"));
        let seen = game.see("pulse");
        assert_eq!(seen.clients[&client].state, Some(state::NEWS), "{nameless}");
        assert_eq!(seen.clients[&old].state, None, "{nameless}");
        for client in [2, 3] {
            assert!(seen.clients[&client].state.is_some(), "{nameless}");
        }
    }
    game.end();
}
