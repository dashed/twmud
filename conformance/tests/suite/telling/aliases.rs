//! Somebody gives words a line of their own, and takes them back: `game::aliases` must answer and keep what
//! the server's own `do_alias` and `do_unalias` do.

use game::save::Aliases;

use super::looking::{both, does, shown};
use super::*;
use crate::shapes::takes_shape;

/// Two players, a third in the shape of a wolf, and a god who has borrowed a dog.
const ANN: usize = 0;
const BEN: usize = 1;
const OWN: usize = 2;
const WOLF: usize = 3;
const LENDER: usize = 4;
const DOG: usize = 5;

const WORDS: [&str; 12] = [
    "g", "G", "gg", "Gg", "k", "x", "!", "!g", "\tk", "alias", "with", "$n",
];
const LINES: [&str; 8] = [
    "get all",
    "  look",
    "say %s and $n  ",
    "!",
    "",
    " ",
    "alias k x",
    "a line that is as long as somebody likes, of which nothing is lost before it is as long as this",
];

const SEEN: [(&str, &str); 7] = [
    ("a list of all", "(20/20)"),
    ("no monster", "can not be used by monsters"),
    ("no place", "you have to remove another"),
    ("no such alias", "have that alias defined"),
    ("no word begins so", "cannot begin with an !"),
    ("none", "(0/20)"),
    ("nothing to stand for", "Use unalias <alias>"),
];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    /// Each has so many before that.
    had: usize,
    types: Vec<(usize, &'static str, String)>,
}

fn some_case(g: &mut Source) -> Case {
    let monster = |name: &str| Character {
        words: name.into(),
        body: ACT_ISNPC,
        ..somebody(&format!("a {name}"))
    };
    let mut characters = vec![
        somebody("Ann"),
        somebody("Ben"),
        somebody("Cid"),
        monster("wolf"),
        somebody("Dee"),
        monster("dog"),
    ];
    takes_shape(&mut characters, OWN, WOLF, None);
    characters[DOG].shape_of = Some(LENDER);
    let mut scene = scene(characters);
    scene.connections = [ANN, BEN, WOLF, DOG].map(Some).to_vec();
    let types = (0..30).map(|_| {
        let who = *g.pick(&[ANN, ANN, BEN, WOLF, WOLF, DOG]);
        let word = match g.bool_with(0.3) {
            true => format!("w{}", g.int(0..Aliases::MOST)),
            false => (*g.pick(&WORDS)).to_owned(),
        };
        match g.bool_with(0.6) {
            true => (who, "alias", format!(" {word} {}", g.pick(&LINES))),
            false => (who, "unalias", format!("  {word} now")),
        }
    });
    Case {
        types: types.collect(),
        had: *g.pick(&[0, 3, 17, 20]),
        scene,
    }
}

/// After each line they read all that they have, in the order of the places.
#[test]
fn aliases_are_given_and_taken_as_the_server_does() {
    let mut server = Server::new(program());
    let outcomes = SEEN.map(|(outcome, _)| outcome);
    let more = ["a place in between", "written as it was"];
    reaches(&[&outcomes[..], &more].concat(), 300, some_case, |case| {
        let mut ours = both(&mut server, &case.scene, 1);
        let mut says = |who: usize, command: &str, argument: &str| {
            let read = shown(&mut server, &mut ours, &does(who, command, argument));
            let texts = read.iter().map(|event| match event {
                Event::Read(_, text) => String::from_utf8_lossy(text.as_bytes()).into_owned(),
                other => panic!("{other:?}"),
            });
            let text = texts.collect::<String>().replace('\r', "");
            for (outcome, words) in SEEN {
                cover(text.contains(words), outcome);
            }
            text
        };
        for who in [ANN, BEN, WOLF] {
            says(who, "alias", "");
            for n in 0..case.had {
                says(who, "alias", &format!("w{n} look {n}"));
            }
        }
        for (who, command, argument) in &case.types {
            let had = says(*who, "alias", "");
            says(*who, command, argument);
            let has = says(*who, "alias", "");
            let [before, after] = [&had, &has].map(|all| all.lines().collect::<Vec<_>>());
            let last = |all: &[&str]| all.iter().rev().nth(1).map(|line| (*line).to_owned());
            cover(
                after.len() > before.len() && last(&before) == last(&after),
                more[0],
            );
            let word = argument.split_whitespace().next().unwrap_or_default();
            let is_other = |line: &&&str| {
                let old = line.split(": ").next().unwrap_or_default();
                old != word && old.eq_ignore_ascii_case(word)
            };
            cover(
                before.len() == after.len()
                    && before != after
                    && after.iter().any(|line| is_other(&line)),
                more[1],
            );
        }
    });
}
