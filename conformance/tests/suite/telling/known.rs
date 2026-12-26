//! The end of the spell and song lists in the C++ server.

use conformance::telling::PLR_CONTINUOUS;
use game::skills::Skill;

use super::looking::{does, in_one};
use super::*;

fn read(server: &mut Server, who: usize, command: &str) -> String {
    let say = does(who, command, "");
    let events = in_one(server.say(&say));
    let [Event::Read(reader, text)] = events.as_slice() else {
        panic!("{command} should give one reply");
    };
    assert_eq!(*reader, who, "{command} reached the wrong reader");
    String::from_utf8_lossy(text.as_bytes()).into_owned()
}

/// The same skills, with one more byte of stars in the second list. Only the first fits in full.
fn last_line(server: &mut Server) {
    for (first, rows) in [([116, 131], 227), ([231, 100], 226)] {
        let levels = first.into_iter().chain(std::iter::repeat(100));
        let scene = scene(vec![Character {
            trust: 1,
            flags: PLR_CONTINUOUS,
            knows: Skill::ALL.iter().copied().take(227).zip(levels).collect(),
            ..somebody("Alia")
        }]);
        server.lay_out(&scene);
        for command in ["spells", "songs"] {
            let text = read(server, 0, command);
            let warning = format!("You just know too many {command}...\n\r");
            assert!(text.ends_with("\n\r\n\r"), "{command} ends early");
            assert_eq!(text.matches("  Mana: ").count(), rows, "{command} rows");
            assert_eq!(text.starts_with(&warning), rows < 227, "{command} warning");
        }
    }
}

#[test]
fn everybody_reads_the_same_lists() {
    let mut server = Server::new(program());
    last_line(&mut server);
}
