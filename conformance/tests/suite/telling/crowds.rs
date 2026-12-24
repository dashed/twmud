//! The lists of everybody who plays, when there are many of them. `game` does not show these lists
//! yet: this holds what was mended in the server.

use super::affects::answers;
use super::*;

/// They read all of a text at once, and not page by page.
const PLR_CONTINUOUS: i64 = 1 << 1;

/// So many as had no room anywhere, but with a text that whoever reads all at once still can read.
const MANY: usize = 200;

/// With the longest titles that one can choose.
fn crowd(many: usize) -> Scene {
    let player = |number: usize| Character {
        words: format!("Number{number}x").as_str().into(),
        classes: 1,
        flags: PLR_CONTINUOUS,
        title: "a title of 79 letters ".repeat(4)[..79].into(),
        ..somebody(&format!("Number{number}x"))
    };
    let mut scene = scene((0..many).map(player).collect());
    scene.land.characters[0].trust = 5;
    scene.land.characters[1].flags |= PLR_COLOR;
    scene
}

/// Whatever somebody reads after a command, and only they read something.
fn read(server: &mut Server, command: &str, argument: &str, who: usize) -> String {
    let read = answers(server, command, argument, who).into_iter();
    read.map(|(reader, text)| {
        assert_eq!(reader, who);
        text
    })
    .collect()
}

/// Everybody is there once, but for those who are not to be there at all.
fn assert_lists_all_but(missing: &[usize], many: usize, list: &str) {
    for number in 0..many {
        let times = list.matches(&format!("Number{number}x")).count();
        let expected = usize::from(!missing.contains(&number));
        assert_eq!(times, expected, "number {number} in\n{list}");
    }
}

/// `who` had room for 4,096 letters, and more ended the server: anybody could do that when enough
/// others played.
#[test]
fn everybody_fits_into_who() {
    let mut server = Server::new(program());
    server.lay_out(&crowd(MANY));
    for (who, argument) in [(0, ""), (0, " -h"), (1, ""), (2, "")] {
        let list = read(&mut server, "who", argument, who);
        assert_lists_all_but(&[], MANY, &list);
        assert!(list.contains(&MANY.to_string()), "{list}");
    }
    let list = read(&mut server, "whozone", "", 2);
    assert_lists_all_but(&[], MANY, &list);
}

#[test]
fn everybody_fits_into_users() {
    let mut server = Server::new(program());
    // More than the 256 for which it had room.
    let many = 300;
    let mut scene = crowd(many);
    // One who has not said yet who they are.
    scene.connections.push(None);
    server.lay_out(&scene);
    let list = read(&mut server, "users", "", 0);
    assert_lists_all_but(&[], many, &list);
    assert_eq!(list.matches("[UNKNOWN]").count(), 1);
    assert_eq!(
        list.lines().filter(|line| line.contains("] ")).count(),
        many + 1
    );
    let list = read(&mut server, "users", " Number299", 0);
    assert_eq!(list.matches("Number").count(), 1);
}

/// For each god whom they do not see, whoever asked read the line of the player before once more, or
/// what happened to be in memory if there was none.
#[test]
fn nobody_is_twice_in_where() {
    let mut server = Server::new(program());
    let mut scene = crowd(MANY);
    let unseen = [0, 7, 8, 9, MANY - 1];
    for god in unseen {
        scene.land.characters[god].invisible = 9;
    }
    scene.land.characters[3].trust = 5;
    server.lay_out(&scene);
    let list = read(&mut server, "where", "", 3);
    assert_lists_all_but(&unseen, MANY, &list);
    assert!(
        list.starts_with("Players:\n\r--------\n\rNumber198x "),
        "{list}"
    );
}
