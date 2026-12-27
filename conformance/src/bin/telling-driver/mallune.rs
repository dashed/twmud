//! Give things to the avatar in both games and let Spock see what is left in hand.
//! Every step compares replies, the items in order (including which of two combs
//! went) and what the avatar took. Only counts and the outcome go back to Spock.

use conformance::land::{Character, Land, Room};
use conformance::movement::flag::ACT_ISNPC;
use conformance::shops::{Goods, Ware};
use conformance::telling::{Event, Ours, Scene, Server};
use conformance::{scratch_for_process, steps};
use game::commands::CommandNumber;
use game::monsters::mallune;
use serde_json::{Value, json};

const STONE: i32 = 1;
const COMB: i32 = 18504;
const MIRROR: i32 = 18507;
const MANTLE: i32 = 18510;
const BOOK: i32 = 18522;

fn goods(has_mantle: bool) -> Goods {
    let kinds = [
        (STONE, "stone"),
        (COMB, "comb"),
        (MIRROR, "mirror"),
        (MANTLE, "mantle"),
        (BOOK, "book"),
    ];
    let write = |(number, word)| {
        format!("#{number}\n{word}~\na {word}~\nA {word}.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n")
    };
    Goods {
        items: kinds
            .into_iter()
            .filter(|(number, _)| has_mantle || *number != MANTLE)
            .map(write)
            .collect(),
        shops: String::new(),
    }
}

fn scene() -> Scene {
    let person = |name: &str, body| Character {
        room: Some(0),
        name: name.into(),
        words: name.into(),
        level: 1,
        position: 8,
        body,
        ..Character::default()
    };
    let mut land = Land {
        rooms: vec![Room::default()],
        characters: vec![person("Ann", 0), person("Avatar", ACT_ISNPC)],
        ..Land::default()
    };
    land.ask_monsters();
    Scene {
        land,
        connections: vec![Some(0)],
        ..Scene::default()
    }
}

fn bring(cpp: &mut Server, rust: &mut Ours<'_>, number: i32, cost: i32) {
    let one = Ware {
        number,
        cost,
        weight: 1,
        kind: 12,
        level: 0,
        flags: 0,
        values: [0; 4],
    };
    cpp.carries(0, &one);
    rust.carries(0, &one);
}

fn give(cpp: &mut Server, rust: &mut Ours<'_>, what: &str) -> Vec<Event> {
    let (words, took) = cpp.offers(1, 0, 72, what.as_bytes());
    assert!(took);
    let [who, avatar] = [0, 1].map(|i| rust.land.characters[i]);
    assert!(mallune::command(
        rust,
        avatar,
        who,
        CommandNumber(72),
        what.as_bytes()
    ));
    assert_eq!(rust.happened(), words);
    words
}

fn offer(cpp: &mut Server, rust: &mut Ours<'_>, what: &str) -> &'static str {
    let words = give(cpp, rust, what);
    let Some(Event::Read(0, last)) = words.last() else {
        panic!("no answer to the giver")
    };
    let text = String::from_utf8_lossy(last.as_bytes());
    if text.contains("thank you") {
        "Paid"
    } else if text.contains("you keep it") {
        "Wrong"
    } else if text.contains("everything that I asked") {
        "Incomplete"
    } else {
        assert_eq!(text, "You do not have that item.");
        "Missing"
    }
}

fn ready<'a>(cpp: &mut Server, scene: &'a Scene, goods: &Goods, dir: &std::path::Path) -> Ours<'a> {
    cpp.lay_out(scene);
    cpp.stocks(goods, dir);
    let mut rust = Ours::with_goods(scene, goods);
    for (who, coins) in [(0, 17), (1, 23)] {
        cpp.has_coins(who, coins);
        rust.has_coins(who, coins);
    }
    rust
}

/// She has all three in front of her, but cannot give the mantle.
fn without_a_mantle(cpp: &mut Server, scene: &Scene, dir: &std::path::Path) {
    let fewer = goods(false);
    let mut rust = ready(cpp, scene, &fewer, dir);
    for kind in [BOOK, MIRROR, COMB] {
        bring(cpp, &mut rust, kind, 1);
    }
    let before = cpp.wares();
    let carried: Vec<_> = before[0].1.iter().map(|one| one.number).collect();
    assert_eq!(carried, [COMB, MIRROR, BOOK]);
    assert_eq!(rust.wares(), before);
    let words = give(cpp, &mut rust, "comb avatar");
    assert_eq!(cpp.wares(), before);
    assert_eq!(rust.wares(), before);
    assert_eq!(
        words,
        [Event::Log(
            "Object (V) 18510 does not exist in database.".into()
        )]
    );
}

pub(super) fn serve() {
    let path = std::env::var_os("TELLING").expect("TELLING is not set");
    let mut cpp = Server::new(path.as_ref());
    let dir = scratch_for_process("mallune");
    let scene = scene();
    without_a_mantle(&mut cpp, &scene, &dir);
    let goods = goods(true);
    let mut rust = Ours::with_goods(&scene, &goods);
    let mut seen = Value::Null;
    let mut found = false;
    steps::serve(|request| {
        let answer = match request.map(|(name, _)| name) {
            None => {
                rust = ready(&mut cpp, &scene, &goods, &dir);
                cpp.chances(1);
                rust.chances(1);
                for (n, kind) in [COMB, MIRROR, BOOK, MIRROR, COMB, STONE]
                    .into_iter()
                    .enumerate()
                {
                    bring(&mut cpp, &mut rust, kind, n as i32 + 1);
                }
                found = false;
                "Waiting"
            }
            Some("find_book") => {
                if found || seen["books"] != 0 {
                    return (false, seen.clone());
                }
                bring(&mut cpp, &mut rust, BOOK, 7);
                found = true;
                "Waiting"
            }
            Some("offer_stone") => offer(&mut cpp, &mut rust, "stone avatar"),
            Some("offer_comb") => offer(&mut cpp, &mut rust, "the comb to ann"),
            Some("offer_second") => offer(&mut cpp, &mut rust, "2.comb avatar"),
            Some(other) => panic!("no such offer: {other}"),
        };
        let hands = cpp.wares();
        assert_eq!(rust.wares(), hands);
        let count = |kind| hands[0].1.iter().filter(|item| item.number == kind).count();
        seen = json!({
            "combs": count(COMB), "mirrors": count(MIRROR), "books": count(BOOK),
            "mantles": count(MANTLE), "stones": count(STONE), "found": found, "answer": answer
        });
        (true, seen.clone())
    });
}
