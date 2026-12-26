//! The lists of heroes and gods: `game::fame` must say of the same saves what the server's own hero.c
//! says of them.

use std::fs;
use std::path::Path;

use conformance::playable::plain_character;
use conformance::save::Save;
use conformance::scratch_for_process;
use conformance::session::Game;
use conformance::telling::PLR_CONTINUOUS;
use conformance::world::NOW;

use super::looking::{does, shown};
use super::*;
use crate::shapes::takes_shape;

const LISTS: [&str; 3] = ["herolist", "wizlist", "listwiz"];

const DAY: i64 = 24 * 60 * 60;
/// The first that only gods have.
const TOO_HIGH: u8 = 126;
/// How many heroes there can be.
const HEROES: usize = 20;

const TIE: &str = "two with the same points";
const FULL: &str = "more than there is room for";
const NOBODY: &str = "nobody is a hero";
const AWAY: &str = "a day later they would have less";
const ONLY_AWAY: &str = "a hero no more, since they stay away";
const ONLY_WORKS: &str = "a god whom nobody trusts";
const ONLY_TRUSTED: &str = "a god without a position";
const SEVERAL: &str = "a god of several positions";
const HIGH: &str = "a mortal of too high a level";
/// Whoever does not read all at once gets so many lines.
const PAGE: (&str, usize) = ("more than a page", 22);

const SEEN: [(&str, &str); 5] = [
    ("of several classes", "/"),
    ("days are shown", " days] "),
    ("no god of a kind is alone", "s ("),
    ("a race without a name", " the UNDEFINED "),
    ("no gods", "Total Immortals: 0"),
];

#[derive(Clone, Debug)]
struct Case {
    saves: Vec<Save>,
    scene: Scene,
}

/// Letters in both sizes, and no two that differ only in that.
fn some_names(g: &mut Source, many: usize) -> Vec<String> {
    let mut names = std::collections::BTreeMap::new();
    while names.len() < many {
        let letters = (0..g.int(2..=12)).map(|_| {
            let letter = char::from(g.int(b'a'..=b'z'));
            if g.bool_with(0.1) {
                letter.to_ascii_uppercase()
            } else {
                letter
            }
        });
        let name: String = letters.collect();
        names.insert(name.to_lowercase(), name);
    }
    names.into_values().collect()
}

fn some_save(g: &mut Source, name: &str, gods: f64) -> Save {
    let mut save = plain_character(name);
    save.name = name.into();
    save.level = [0; _];
    for _ in 0..*g.pick(&[1, 1, 2, 3]) {
        save.level[g.int(0..11)] = *g.pick(&[1, 7, 8, 50, 125, 125, TOO_HIGH]);
    }
    save.race = *g.pick(&[1, 1, 2, 30, 59, 60, -1]);
    save.alignment = *g.pick(&[-1_000, -99, 0, 0, 99, 100, 1_000]);
    save.abilities[6] = g.int(3..=25);
    save.points.gold = *g.pick(&[0, 0, 199_999_999, 200_000_000, 599_999_999, i32::MAX, -5]);
    save.points.bank = *g.pick(&[0, 0, 1, i32::MAX]);
    save.points.hero = *g.pick(&[-30, 0, 0, 0, 1, 2, 40]);
    let days = *g.pick(&[0, 0, 44, 45, 89, 90, 400, 4_000]);
    let since = NOW.0 - days * DAY - *g.pick(&[0, 1, DAY - 1]);
    save.logon = since.try_into().unwrap();
    (save.trust, save.god_info[0]) = (0, 0);
    if g.bool_with(gods) {
        if g.bool_with(0.8) {
            save.trust = g.int(1..=10);
        }
        save.god_info[0] = match g.int(0..5) {
            0 => 0,
            1 | 2 => 1 << g.int(0..12),
            // The last two have no line of their own.
            3 => 1 << g.int(12..14),
            _ => g.int(0..1 << 14),
        };
    }
    save
}

/// They read of the others, and are not among them.
fn readers(flags: impl FnMut() -> i64) -> Scene {
    let mut flags = flags;
    let mut characters: Vec<_> = [("Ann", 0), ("Gee", 9), ("Ben", 0), ("Wolf", 0)]
        .map(|(name, trust)| Character {
            trust,
            flags: flags(),
            ..somebody(name)
        })
        .into();
    characters[3].body = ACT_ISNPC;
    takes_shape(&mut characters, 2, 3, None);
    let mut scene = scene(characters);
    scene.connections = [0, 1, 3].map(Some).to_vec();
    scene
}

fn some_case(g: &mut Source) -> Case {
    let many = *g.pick(&[0, 1, 4, 12, 40]);
    let gods = *g.pick(&[0.0, 0.2, 0.7]);
    let names = some_names(g, many);
    let saves = names.iter().map(|name| some_save(g, name, gods));
    Case {
        saves: saves.collect(),
        scene: readers(|| some_of(g, &[PLR_COLOR, PLR_CONTINUOUS], 0.7)),
    }
}

pub fn lay_out(lib: &Path, saves: &[Save]) {
    let players = lib.join("players.d");
    let _ = fs::remove_dir_all(&players);
    for letter in 'a'..='z' {
        fs::create_dir_all(players.join(letter.to_string())).unwrap();
    }
    for save in saves {
        let name = String::from_utf8(save.name.to_ascii_lowercase()).unwrap();
        fs::write(players.join(&name[..1]).join(&name), save.encode()).unwrap();
    }
}

/// How many points somebody has who is no god, without the days away and with them: the rule of
/// `assign_hero_status`, to say what a case is about.
fn note(saves: &[Save]) {
    let is_god = |save: &Save| save.trust > 0 || save.god_info[0] > 0;
    let highest = |save: &Save| *save.level.iter().max().unwrap();
    let gods = || saves.iter().filter(|save| is_god(save));
    cover(gods().any(|god| god.trust == 0), ONLY_WORKS);
    cover(gods().any(|god| god.god_info[0] == 0), ONLY_TRUSTED);
    let does = |god: &Save| (god.god_info[0] & 0xfff).count_ones();
    cover(gods().any(|god| does(god) > 1), SEVERAL);
    let mortals = || saves.iter().filter(|save| !is_god(save));
    cover(mortals().any(|save| highest(save) >= TOO_HIGH), HIGH);
    let days = |save: &Save| (NOW.0 - i64::from(save.logon)) / DAY;
    let points = |save: &Save| {
        let gold = i64::from(save.points.gold) + i64::from(save.points.bank);
        let rich = match gold.max(1) {
            gold @ ..600_000_000 => gold / 200_000_000,
            gold => 2 + gold / 500_000_000,
        };
        let is = i64::from(highest(save) / 8 + save.abilities[6] / 3);
        is + i64::from(save.alignment / 100) + rich + i64::from(save.points.hero)
    };
    let left = |save: &Save| points(save) - days(save) / 45;
    let known = mortals().filter(|save| highest(save) < TOO_HIGH);
    let known: Vec<_> = known.collect();
    let is_out = |save: &&Save| points(save) > 0 && left(save) <= 0;
    cover(known.iter().any(is_out), ONLY_AWAY);
    let mut heroes: Vec<_> = known.into_iter().filter(|save| left(save) > 0).collect();
    cover(heroes.is_empty(), NOBODY);
    cover(heroes.len() > HEROES, FULL);
    let about_to = |save: &&&Save| days(save) % 45 == 44;
    cover(heroes.iter().any(|save| about_to(&save)), AWAY);
    heroes.sort_by_key(|save| left(save));
    cover(
        heroes.windows(2).any(|two| left(two[0]) == left(two[1])),
        TIE,
    );
}

/// Whoever has the most points comes first, and everybody reads the same, a page at a time or all at once.
#[test]
fn the_lists_say_what_the_saves_have() {
    let mut server = Server::new(program());
    let lib = scratch_for_process("fame");
    let seen = SEEN.map(|(outcome, _)| outcome);
    let known = [
        TIE,
        FULL,
        NOBODY,
        AWAY,
        ONLY_AWAY,
        ONLY_WORKS,
        ONLY_TRUSTED,
        SEVERAL,
        HIGH,
        PAGE.0,
    ];
    reaches(&[&seen[..], &known].concat(), 300, some_case, |case| {
        let Case { saves, scene } = &case;
        note(saves);
        lay_out(&lib, saves);
        server.lay_out(scene);
        server.knows_everybody_in(&lib);
        let mut ours = Ours::new(scene);
        ours.knows_everybody(saves);
        for who in scene.connections.iter().flatten() {
            let has_pages = scene.land.characters[*who].flags & PLR_CONTINUOUS == 0;
            for list in LISTS {
                let events = shown(&mut server, &mut ours, &does(*who, list, ""));
                let read = events.iter().filter_map(|event| match event {
                    Event::Read(_, text) => Some(String::from_utf8_lossy(text.as_bytes())),
                    _ => None,
                });
                let read = read.collect::<String>();
                let is_page = has_pages && read.matches('\n').count() == PAGE.1;
                cover(is_page, PAGE.0);
                for (outcome, words) in SEEN {
                    cover(read.contains(words), outcome);
                }
            }
        }
    });
}

/// The server wrote them into 8,192 bytes, however many gods there were, and left out all but 20 for each
/// level and position.
#[test]
fn there_is_room_for_all_gods() {
    let mut server = Server::new(program());
    let lib = scratch_for_process("many-gods");
    let gods: Vec<_> = (0..200)
        .map(|n: u8| {
            let mut god = plain_character("God");
            let letters = [n / 26 + b'a', n % 26 + b'a'].map(char::from);
            god.name = format!("Propgod{}{}", letters[0], letters[1]).into();
            god.trust = n % 10 + 1;
            god.god_info[0] = 0xfff;
            god
        })
        .collect();
    let scene = readers(|| PLR_CONTINUOUS);
    lay_out(&lib, &gods);
    server.lay_out(&scene);
    server.knows_everybody_in(&lib);
    let mut ours = Ours::new(&scene);
    ours.knows_everybody(&gods);
    for (list, times) in [("wizlist", 12), ("listwiz", 1)] {
        let events = shown(&mut server, &mut ours, &does(1, list, ""));
        let [Event::Read(1, text)] = &events[..] else {
            panic!("{events:?}");
        };
        let text = String::from_utf8_lossy(text.as_bytes());
        assert_eq!(text.matches("Propgod").count(), 200 * times, "{list}");
        assert!(text.len() > 8_192);
    }
}

/// Whatever somebody gains is in the list as soon as they are saved, and whoever is deleted is not in it any
/// more. Before, a hero who kept their place kept what they were when they took it, and those who were
/// deleted stayed until the next start.
#[test]
fn a_save_is_in_the_lists_at_once() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let [god, ann] = ["zorbane", "mirabel"].map(|name| {
        let client = game.make(name);
        game.types(client, "1");
        client
    });
    game.see("set zorbane trust 10");
    game.types(god, "save");
    let hero = |game: &mut Game| {
        let read = game.types(god, "herolist").text();
        assert!(read.contains("HEROES OF THIEVES WORLD"), "{read:?}");
        let mut lines = read.lines().map(str::to_owned);
        lines.find(|line| line.contains("Mirabel")).ok_or(read)
    };
    // They are as evil as can be, which takes ten points.
    for level in [80, 120] {
        game.see(&format!("set mirabel level {level}"));
        game.types(ann, "save");
        let is = hero(&mut game).unwrap();
        assert!(is.contains(&format!("[{level:3}]")), "{is}");
    }
    game.types(god, "meteor mirabel");
    let is = hero(&mut game);
    assert!(is.is_err(), "{is:?}");
    game.end();
}
