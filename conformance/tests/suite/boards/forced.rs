//! Somebody who writes is made to begin something else, by `force` of a god or `mpforce` of a script:
//! the text that they were writing ends first, and is what it would be at any other end.

use std::fs;

use conformance::compile::Build;

use super::{NO_PEN, OTHER, Play, ROOM, acts, does, end_it, file};

/// Here is another board.
const OTHER_ROOM: i64 = 374;
const OTHER_BOARD: u32 = 3092;
/// Here is none.
const NO_BOARD: i64 = 370;
const PARCHMENT: u32 = 18;
const PEN: u32 = 16;

/// Mira writes a message that begins like this.
fn writes(play: &mut Play, lines: &[&str]) {
    play.says(play.mira, "write mine");
    for line in lines {
        play.says(play.mira, line);
    }
}

/// Mira is in this room now, and the god makes them do this.
fn is_made_to(play: &mut Play, room: i64, line: &str) {
    does(play, &format!("place mira {room}"));
    play.answer(play.god, &format!("force mira {line}"), "Ok.");
}

/// The texts of a board, from its file.
fn texts(play: &Play, board: u32) -> Vec<String> {
    let file = fs::read(play.game.lib().join(format!("{board}.messages"))).unwrap_or_default();
    let mut rest = file.get(4..).unwrap_or_default();
    let mut parts = Vec::new();
    while let Some((length, after)) = rest.split_first_chunk() {
        let (part, after) = after.split_at(i32::from_le_bytes(*length) as usize);
        parts.push(String::from_utf8_lossy(&part[..part.len() - 1]).into_owned());
        rest = after;
    }
    parts.into_iter().skip(1).step_by(2).collect()
}

fn start(messages: usize) -> Play {
    let mut play = Play::start(Build::Sanitize);
    let many = vec![("/one/", "Text one.\n\r"); messages];
    fs::write(play.game.lib().join(super::FILE), file(&many)).unwrap();
    fs::write(
        play.game.lib().join(format!("{OTHER_BOARD}.messages")),
        file(&[]),
    )
    .unwrap();
    // The server has read the first one already.
    play.game.crash();
    play.come_again();
    does(&mut play, &format!("give zorbane {OTHER_BOARD}"));
    does(&mut play, &format!("place zorbane {OTHER_ROOM}"));
    play.says(play.god, "drop board");
    play
}

/// It is a message at once, and in the file, so it is there after a crash too.
#[test]
fn a_text_ends_when_another_board_gets_one() {
    let mut play = start(3);
    writes(&mut play, &["One."]);
    is_made_to(&mut play, OTHER_ROOM, "write other");
    let first = texts(&play, 3096);
    play.says(play.mira, "Two.@");
    let second = texts(&play, OTHER_BOARD);
    // Somebody else can write there.
    let read = play.says(play.other, "write more");
    play.says(play.other, "More.@");
    let more = texts(&play, 3096);
    play.end();
    assert_eq!(first[3..], ["One.\n\r"]);
    assert_eq!(second, ["Two."]);
    assert!(!read.contains(NO_PEN), "{read}");
    assert_eq!(more[3..], ["One.\n\r", "More."]);
}

/// The place that was kept for it is taken then, and nobody gets one behind the last.
#[test]
fn a_full_board_gets_no_more() {
    let mut play = start(69);
    writes(&mut play, &["One."]);
    is_made_to(&mut play, OTHER_ROOM, "write other");
    let read = play.says(play.other, "write too many");
    play.says(play.other, "Many.@");
    end_it(&mut play);
    let texts = texts(&play, 3096);
    play.end();
    assert!(read.contains("The board is full already."), "{read}");
    assert_eq!(texts.len(), 70);
    assert_eq!(texts[69], "One.\n\r");
}

/// Paper has room for 1,000 bytes, and a board for 2,048. What was on the board does not count for it.
#[test]
fn a_long_text_does_not_go_on_on_paper() {
    let mut play = start(3);
    does(&mut play, &format!("give mira {PARCHMENT}"));
    does(&mut play, &format!("give mira {PEN}"));
    let line = "x".repeat(250);
    writes(&mut play, &[&line[..]; 5]);
    is_made_to(&mut play, NO_BOARD, "write parchment quill");
    play.says(play.mira, "On paper.");
    play.says(play.mira, "@");
    let read = play.says(play.mira, "look at parchment");
    let texts = texts(&play, 3096);
    play.end();
    assert!(read.contains("On paper."), "{read}");
    assert_eq!(texts[3..], [format!("{line}\n\r").repeat(5)]);
}

/// A text that comes with the command is no text that somebody writes, and one without is another.
#[test]
fn what_a_god_changes_is_not_on_the_board() {
    let mut play = start(3);
    does(&mut play, &format!("place zorbane {ROOM}"));
    let does = |play: &mut Play, line: &str| {
        does(
            play,
            &format!("do zorbane {}", conformance::session::hex(line.as_bytes())),
        );
    };
    for line in ["write mine", "One."] {
        play.says(play.god, line);
    }
    does(&mut play, "string obj board long A new board is here.");
    does(&mut play, "edit name A new room");
    play.says(play.god, "Two.");
    let before = texts(&play, 3096);
    does(&mut play, "edit description");
    let after = texts(&play, 3096);
    play.says(play.god, "It is new.");
    play.says(play.god, "@");
    let room = play.answer(play.other, "look", "new");
    play.end();
    assert_eq!(before.len(), 3);
    assert_eq!(after[3..], ["One.\n\rTwo.\n\r"]);
    for is in ["A new room", "It is new.", "A new board is here."] {
        assert!(room.contains(is), "{room}");
    }
}

/// The news is one text for all gods. Until whoever writes it is done, no other begins it anew.
#[test]
fn nobody_takes_the_news_from_a_god_who_writes_it() {
    const TAKEN: &str = "Someone is currently writing a message.";
    let mut play = start(3);
    does(&mut play, &format!("set {OTHER} trust 9"));
    play.says(play.god, "fedit news");
    play.says(play.god, "One.");
    does(
        &mut play,
        &format!("do zorbane {}", conformance::session::hex(b"smile")),
    );
    let while_written = play.says(play.other, "fedit news");
    play.says(play.god, "@");
    let then = play.says(play.other, "fedit news");
    play.says(play.other, "@");
    play.end();
    assert!(while_written.contains(TAKEN), "{while_written}");
    assert!(then.contains("Writing news."), "{then}");
}

/// Somebody who has lost their link is in the game, and nobody types a text for them.
#[test]
fn whoever_has_no_link_begins_no_text() {
    let mut play = start(3);
    does(&mut play, &format!("place zorbane {ROOM}"));
    does(&mut play, "hangup 1");
    let mut survives = Vec::new();
    for line in [
        "fedit news",
        "string obj board long",
        "edit name",
        "write mine",
    ] {
        let request = format!("do zorbane {}", conformance::session::hex(line.as_bytes()));
        survives.push((line, play.game.survives(&request)));
    }
    assert!(
        survives.iter().all(|(_, survives)| *survives),
        "{survives:?}"
    );
    acts(&mut play, "look");
    play.end();
}
