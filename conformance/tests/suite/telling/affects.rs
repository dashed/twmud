//! What `affects` shows of the flags and spells that somebody has. `game` does not show it yet: this
//! holds what was mended in the server.

use conformance::telling::Does;
use game::commands::Command;

use super::*;

/// APPLY_SPELL2, and AFF2_HASTE.
const HASTE: (i64, i64) = (48, 1);

pub fn answers(
    server: &mut Server,
    command: &str,
    argument: &str,
    who: usize,
) -> Vec<(usize, String)> {
    let named = |is: &Command| is.name() == command;
    let does = Does {
        who,
        command: Command::all().find(named).expect("a command"),
        argument: argument.into(),
    };
    let events = server.say(&Say::Do(does)).into_iter();
    let texts = events.filter_map(|event| match event {
        Event::Read(who, text) => {
            Some((who, String::from_utf8_lossy(text.as_bytes()).into_owned()))
        }
        _ => None,
    });
    texts.collect()
}

/// Whoever had only flags of the second kind read them behind what the one before them had read, and
/// that grew until the server ended, after 409 times.
#[test]
fn affects_begins_anew_each_time() {
    let mut server = Server::new(program());
    let called = |name: &str| Character {
        words: name.into(),
        ..somebody(name)
    };
    let mut scene = scene(vec![called("Alia"), called("Borin"), called("Cora")]);
    scene.land.characters[1].affected = AFF_INVISIBLE;
    scene.land.characters[2].trust = 10;
    scene.land.characters.push(Character {
        under: vec![9999],
        ..called("Dara")
    });
    scene.connections.push(Some(3));
    scene.land.items = vec![Thing {
        place: Place::Worn(0, 1),
        effects: vec![HASTE],
        ..thing("ring", "a ring")
    }];
    server.lay_out(&scene);

    let nothing = "You have nothing affecting you at this time.\n\r";
    let shows = |flags: &str| {
        let text = format!("\n\rAffects Summary:\n\r----------------\n\r{flags} \n\r\n\r{nothing}");
        text
    };
    let mut affects = |who| -> String {
        let read = answers(&mut server, "affects", "", who).into_iter();
        read.map(|(reader, text)| {
            assert_eq!(reader, who);
            text
        })
        .collect()
    };
    for _ in 0..500 {
        assert_eq!(affects(0), shows("HASTE"));
    }
    // Nor does anybody read what others have.
    assert_eq!(affects(1), shows("INVISIBLE"));
    assert_eq!(affects(0), shows("HASTE"));
    assert_eq!(affects(2), nothing);

    // An effect that no spell or skill has any more is one, too. It ended the server.
    let effects = "\n\rAffecting Spells/Skills:\n\r------------------------\n\r\
        Spell : 'Illegal Spell #9999'\n\r";
    assert_eq!(affects(3), effects);

    // Whom a god looks at reads nothing of it.
    let read = answers(&mut server, "player", " aff alia", 2);
    assert!(read.iter().all(|(who, _)| *who == 2), "{read:?}");
    assert!(read.iter().any(|(_, text)| text == nothing), "{read:?}");
}
