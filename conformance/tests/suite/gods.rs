//! What gods set: `@set` in the whole C++ server, and the table of its fields in both.

use std::collections::BTreeMap;

use conformance::compile::{Build, lines};
use conformance::session::{Game, hex};
use game::gods::whom::{DEEDS, Whom};
use game::gods::{Field, Number, Refused};

use crate::ends::{ROOM, god, mortal};
use crate::sweep::KNOWN_UNDEFINED;

/// What the sanitizers have found that nobody knows yet.
fn found(game: &Game) -> Vec<String> {
    let mut reports = game.sanitizer_reports();
    reports.retain(|report| !KNOWN_UNDEFINED.iter().any(|file| report.starts_with(file)));
    reports
}

/// A monster in the room of the others.
fn sailor(game: &mut Game) {
    game.see(&format!("comes sailor 3007 {ROOM}"));
}

fn fields(game: &mut Game, who: &str) -> BTreeMap<String, i64> {
    let lines = game.ask(&format!("fields {who}"));
    let field = |line: &String| {
        let (name, number) = line.split_once(' ').unwrap();
        (name.to_owned(), number.parse().unwrap())
    };
    lines.iter().map(field).collect()
}

/// These come before the fields of somebody, and name nobody.
fn is_for_everybody(field: Field) -> bool {
    use Field::*;
    [
        Chaos,
        PlayersKill,
        FountainLevel,
        FountainGold,
        Groups,
        DeadlyAreas,
        Disaster,
        Pirates,
        CasinoBank,
    ]
    .contains(&field)
}

fn line(field: Field, who: &str, typed: &str) -> String {
    let name = field.name();
    match field {
        _ if is_for_everybody(field) => format!("@set {name} {typed}"),
        Field::Level => format!("@set level {who} {typed} all"),
        _ => format!("@set {name} {who} {typed}"),
    }
}

/// What it is for the Rust server, for somebody whose fields are these.
fn reads(field: Field, typed: &str, was: &BTreeMap<String, i64>) -> Result<Number, Refused> {
    match field {
        Field::Age => field.added(typed.as_bytes(), was["age"]),
        _ => field.number(typed.as_bytes()),
    }
}

/// The numbers next to the bounds of a field, and what is no number.
fn words(field: Field, was: &BTreeMap<String, i64>) -> Vec<String> {
    let has = if field == Field::Age { was["age"] } else { 0 };
    let bounds = field.bounds();
    let (least, most) = (
        i64::from(*bounds.start()) - has,
        i64::from(*bounds.end()) - has,
    );
    let numbers = [least - 1, least, least + 1, 0, 1, most - 1, most, most + 1];
    let far = [1 << 31, -(1 << 31) - 1, i64::MAX, i64::MIN];
    let mut words = Vec::from_iter(numbers.into_iter().chain(far).map(|n| n.to_string()));
    let odd = [
        "x",
        "5x",
        "x5",
        "-",
        "+",
        "+1",
        "--1",
        "0x1",
        "1.5",
        "1e0",
        "0001",
        "99999999999999999999999",
        "-99999999999999999999999",
    ];
    words.extend(odd.map(str::to_owned));
    // Without a number, "all" would be the number.
    if field != Field::Level {
        words.push(String::new());
    }
    words
}

#[test]
fn both_have_the_same_bounds() {
    let mut game = Game::start(Build::Normal);
    let bounds = |field: &Field| {
        let bounds = field.bounds();
        format!("{} {} {}", field.name(), bounds.start(), bounds.end())
    };
    assert_eq!(
        game.ask("bounds"),
        Vec::from_iter(Field::ALL.iter().map(bounds))
    );
    game.end();
}

/// Each field takes a number that fits. A monster cannot be made a god.
#[test]
fn what_does_not_go_there_changes_nothing() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see("set zorbane trust 10");
    mortal(&mut game);
    sailor(&mut game);
    let (mut taken, mut refused) = (0, 0);
    for who in ["mira", "sailor"] {
        for field in Field::ALL {
            // With less strength, nobody has more on top of it.
            game.types(god, &format!("@set str {who} 18"));
            let was = fields(&mut game, who);
            for typed in words(field, &was) {
                let before = fields(&mut game, who);
                let line = line(field, who, &typed);
                let read = game.types(god, &line).text();
                let mut then = before.clone();
                match reads(field, &typed, &before) {
                    Ok(number) => {
                        assert!(!read.contains(" goes from "), "{line}: {read:?}");
                        let typed = i64::from(number.number());
                        let number = match field {
                            Field::Age => typed + before["age"],
                            Field::Trust if who == "sailor" => {
                                assert!(read.contains("Only a player"), "{line}: {read:?}");
                                before["trust"]
                            }
                            _ => typed,
                        };
                        then.insert(field.name().to_owned(), number);
                        match field {
                            Field::Mana => drop(then.insert("maxmana".to_owned(), number)),
                            Field::Strength => drop(then.insert("stradd".to_owned(), 0)),
                            _ => {}
                        }
                        taken += 1;
                    }
                    Err(refusal) => {
                        assert!(read.contains(&refusal.to_string()), "{line}: {read:?}");
                        refused += 1;
                    }
                }
                assert_eq!(fields(&mut game, who), then, "{line}: {read:?}");
            }
        }
    }
    println!("{taken} taken, {refused} refused");
    assert!(taken > 500 && refused > 1000);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// Each number that goes into a field does no harm there. A mortal and a monster have it, are looked
/// at, fight and get older, the hour comes for everybody, and the mortal is saved and read again.
fn goes_on_with(numbers: impl Fn(Field) -> i32) {
    let mut found_with = Vec::new();
    let mut game = Game::start(Build::Sanitize);
    for field in Field::ALL {
        let god = god(&mut game);
        game.see("set zorbane trust 10");
        let mira = mortal(&mut game);
        let number = numbers(field);
        sailor(&mut game);
        for line in [
            "@set level mira 10 warrior",
            "@set mhitpts mira 100",
            "@set hitpts mira 100",
        ] {
            game.types(god, line);
        }
        let known = found(&game).len();
        for who in ["mira", "sailor"] {
            let has = if field == Field::Age {
                fields(&mut game, who)["age"]
            } else {
                0
            };
            let typed = (i64::from(number) - has).to_string();
            let read = game.types(god, &line(field, who, &typed)).text();
            assert!(!read.contains(" goes from "), "{read:?}");
            for look in ["stat", "consider", "look"] {
                game.types(god, &format!("{look} {who}"));
            }
        }
        for line in [
            "score",
            "attribute",
            "look sailor",
            "consider sailor",
            "who",
            "kill sailor",
        ] {
            game.types(mira, line);
        }
        for request in ["run 60", "hour"] {
            game.see(request);
        }
        // Whoever died of it is in the menu, and has a save, too.
        game.types(mira, "save");
        let saved = game.ask("saved mira");
        assert!(!saved.is_empty(), "{field:?} {number}");
        for report in &found(&game)[known..] {
            found_with.push(format!("{} {number}: {report}", field.name()));
        }
    }
    assert_eq!(found_with, Vec::<String>::new());
    game.end();
}

#[test]
fn whoever_has_the_least_of_something_goes_on() {
    goes_on_with(|field| *field.bounds().start());
}

#[test]
fn whoever_has_the_most_of_something_goes_on() {
    goes_on_with(|field| *field.bounds().end());
}

/// 255 is the highest level that somebody can have, and most tables have 255 lines, from level 0.
#[test]
fn the_highest_level_has_its_line_in_each_table() {
    let mut game = Game::start(Build::Sanitize);
    for class in [
        "mage", "cleric", "warrior", "thief", "knight", "druid", "psionist", "ranger", "shifter",
        "monk", "bard",
    ] {
        let god = god(&mut game);
        let mira = mortal(&mut game);
        let known = found(&game).len();
        game.see("set mira stabbing 100");
        sailor(&mut game);
        for line in [
            "@set mhitpts mira 10000",
            "@set hitpts mira 10000",
            "@set level mira 0 all",
            &format!("@set level mira 255 {class}"),
            // One less than what takes somebody to the next level, whom the server has a title for.
            "@set experience mira 999999999",
            "load obj 3020",
            "give dagger mira",
        ] {
            game.types(god, line);
        }
        assert_eq!(fields(&mut game, "mira")["experience"], 999_999_999);
        game.types(mira, "wield dagger");
        let mut read = game.types(mira, "backstab sailor").text();
        game.see("run 60");
        game.types(god, "@set hitpts sailor 1");
        read += &game.types(mira, "kill sailor").text();
        for _ in 0..20 {
            read += &game.see("run 12").clients[&mira].text();
        }
        // They have to save themselves from this one.
        game.types(god, "cast 'fireball' mira");
        assert!(
            read.contains("received enough exp to be"),
            "{class}: {read}"
        );
        assert_eq!(found(&game)[known..], Vec::<String>::new(), "{class}");
    }
    game.end();
}

/// Without a number of their own, a god gave away what the memory held.
#[test]
fn exp_gives_what_was_typed() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    mortal(&mut game);
    game.see("set mira exp 100");
    for (line, answer, then) in [
        ("exp mira 50", "Done", 150),
        ("exp mira -150", "Done", 0),
        ("exp mira -1", "exp goes from 0 to 2147483647.", 0),
        ("exp mira x", "exp goes from 0 to", 0),
        ("exp mira 5x", "exp goes from 0 to", 0),
        ("exp mira 100001", "Value is too high.", 0),
        ("exp auth x", "experience goes from 0 to", 0),
        ("exp auth 2147483647", "Max exp reimb set to 2147483647.", 0),
        ("exp amount", "Max exp reimb is 2147483647.", 0),
        ("exp mira 100001", "Done", 100_001),
    ] {
        let read = game.types(god, line).text();
        assert!(read.contains(answer), "{line}: {read:?}");
        assert_eq!(fields(&mut game, "mira")["experience"], then, "{line}");
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The fountain adds up the lines of all levels before this one.
#[test]
fn a_fountain_gives_the_most_that_a_god_can_set() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let mira = mortal(&mut game);
    for line in [
        "@set fountlev 255",
        "@set fountgold 2147483647",
        "@set level mira 1 all",
    ] {
        game.types(god, line);
    }
    game.see("place mira 3005");
    let read = game.types(mira, "beg").text();
    assert!(read.contains("The gods take pity"), "{read:?}");
    let has = fields(&mut game, "mira");
    assert!(has["experience"] == i64::from(i32::MAX), "{has:?}");
    assert_eq!(has["gold"], i64::from(i32::MAX));
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The bank of the casino has nearly the most that it can hold, and gets more.
#[test]
fn the_bank_of_the_casino_stays_full() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let full = *Field::CasinoBank.bounds().end();
    game.types(god, &format!("@set casino {}", full - 150_001));
    for then in [full - 1, full, full] {
        game.see("casino 150000");
        assert_eq!(fields(&mut game, "zorbane")["casino"], i64::from(then));
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
    // Nothing else puts anything there.
    let adds = |(_, line): &(String, String)| {
        let line: String = line.split_whitespace().collect();
        line.contains("CASINO_BANK+=") || line.contains("=CASINO_BANK+")
    };
    let mut lines = lines(Build::Normal);
    lines.retain(adds);
    assert_eq!(lines, Vec::<(String, String)>::new());
}

/// A monster has its numbers from a file, and not from a god: no kind that comes with the server has
/// more or less than a god could give it.
#[test]
fn each_monster_has_what_a_god_could_give_it() {
    let mut game = Game::start(Build::Normal);
    let (mut kinds, mut kind, mut beyond) = (0, String::new(), Vec::new());
    for line in game.ask("kinds") {
        let (name, number) = line.split_once(' ').unwrap();
        if name == "kind" {
            (kinds, kind) = (kinds + 1, number.to_owned());
            continue;
        }
        let field = Field::ALL.into_iter().find(|field| field.name() == name);
        let number: i64 = number.parse().unwrap();
        // It is -1 for a level that is not the same in all classes.
        let is_level = field == Some(Field::Level);
        if let Some(field) = field.filter(|field| !is_level && !is_for_everybody(*field)) {
            let bounds = field.bounds();
            // Some kinds have none, and `hit_limit` makes 1 of that for all who ask.
            let least = match field {
                Field::MostHitPoints => 0,
                _ => i64::from(*bounds.start()),
            };
            if !(least..=i64::from(*bounds.end())).contains(&number) {
                beyond.push(format!("{kind}: {name} {number}"));
            }
        }
    }
    assert!(kinds > 1000, "only {kinds} kinds of monsters");
    assert_eq!(beyond, Vec::<String>::new());
    game.end();
}

/// A shape has as many hit points as whoever is in it, up to the most that a god can set. Its most are
/// theirs with what their age adds.
#[test]
fn a_shape_has_all_hit_points_of_its_player() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    let mira = mortal(&mut game);
    let most = i64::from(*Field::HitPoints.bounds().end());
    for hits in [32_767, 32_768, 100_000, most] {
        for field in ["mhitpts", "hitpts"] {
            game.types(god, &format!("@set {field} mira {hits}"));
        }
        game.see("shape mira 3007");
        // They can do nothing for a while.
        game.see("run 40");
        let has = fields(&mut game, "mira");
        assert_eq!(has["hitpts"], hits);
        let for_age = has["mhitpts"] - hits;
        assert!((2..=17).contains(&for_age), "{hits}: {for_age}");
        game.types(mira, "return");
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// What it costs to explode depends on the level. A god can make their own 0, and a shape has the
/// levels of whoever is in it.
#[test]
fn a_god_of_level_0_explodes() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see("set zorbane trust 10");
    game.see("set zorbane exploding 100");
    game.types(god, "@set level zorbane 0 all");
    game.see("shape zorbane 3007");
    game.see("run 40");
    assert_eq!(fields(&mut game, "zorbane")["level"], 0);
    sailor(&mut game);
    let read = game.types(god, "explode").text();
    assert!(
        read.contains("You are hurt from the effort of exploding yourself."),
        "{read:?}"
    );
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// `mpset state` of a program can divide, and leaves the number as it is when told to divide by 0.
#[test]
fn a_program_does_not_divide_by_nothing() {
    let mut game = Game::start(Build::Sanitize);
    god(&mut game);
    mortal(&mut game);
    sailor(&mut game);
    for (value, then) in [
        ("7", 7),
        ("/0", 7),
        ("/x", 7),
        ("/2", 3),
        ("4294967303ticks", 7),
        ("+ 4ticks", 11),
        ("-1", 10),
        ("2147483647", i64::from(i32::MAX)),
        ("+1", i64::from(i32::MAX)),
        ("*2", i64::from(i32::MAX)),
        ("0", 0),
        ("+-2147483648", i64::from(i32::MIN)),
        ("-1", i64::from(i32::MIN)),
        ("/-1", i64::from(i32::MIN)),
    ] {
        let line = format!("mpset state mira {value}");
        game.see(&format!("does sailor {}", hex(line.as_bytes())));
        assert_eq!(fields(&mut game, "mira")["mpstate"], then, "{line}");
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// Another one like a monster has each of its levels, however many come at once.
#[test]
fn a_monster_like_another_has_its_levels() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    // A name different from that of the prototype. The descriptions are shared.
    game.see(&format!("comes shipmate 3007 {ROOM}"));
    game.types(god, "@set level shipmate 37 all");
    let strong = |game: &mut Game| {
        // Inspect the next copy that purge will take, not the original.
        let has = fields(game, "shipmate newest");
        ["level", "mhitpts"].map(|field| has[field])
    };
    let owners = |game: &mut Game| {
        let counts: [String; 5] = game.ask("owners shipmate").try_into().unwrap();
        counts.map(|count| count.parse::<u32>().unwrap())
    };
    let before = owners(&mut game);
    assert!(before.iter().all(|count| *count > 0));
    let one = strong(&mut game);
    assert_eq!(one[0], 37);
    let read = game.types(god, "duplicate shipmate 20").text();
    assert!(read.contains("Copies made."), "{read:?}");
    let copied = owners(&mut game);
    for _ in 0..20 {
        assert_eq!(strong(&mut game), one);
        game.types(god, "purge shipmate");
    }
    let mut during = before;
    // The prototype keeps its own name. Each new monster owns the four live texts once.
    for count in &mut during[1..] {
        *count += 20;
    }
    assert_eq!([copied, owners(&mut game)], [during, before]);
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// Whoever is purged is gone in every body, and the next command finds nobody. So is a room.
#[test]
fn whoever_is_purged_is_quite_gone() {
    use crate::save_trace::SAVE;
    use conformance::movement::flag::{ACT_ISNPC, ACT_POLYSELF};

    for linked in [false, true] {
        for body in [0, ACT_ISNPC, ACT_ISNPC | ACT_POLYSELF] {
            while_the_save_waits(linked, body);
        }
    }

    when_the_same_room_number_returns();
    while_the_store_is_empty();
    when_a_forest_goes();

    for (action, message, spell) in [
        ("cast 'enforest'", "convert every room", 343),
        ("pulse", "a rather large pulse", 337),
        ("aura fire", "You create a fire aura", 339),
    ] {
        while_magic_lasts(action, message, spell);
    }

    let mut game = Game::recorded(Build::Sanitize, "mira");
    let god = god(&mut game);
    game.see("set zorbane trust 10");
    let mira = mortal(&mut game);
    game.see("set mira gold 47");
    for step in [2, SAVE.len()] {
        let (refused, seen) = game.refused(step as u64, |game| {
            game.send(god, "purge mira");
            game.see("pulse")
        });
        assert!(refused.is_some());
        let read = seen.clients[&god].text();
        let failed = read.contains("SAVE FAILED") && !read.contains("Ok.");
        assert!(failed, "{read}");
        let playing = conformance::session::state::PLAYING;
        assert_eq!(seen.clients[&mira].state, Some(playing));
        assert!(!seen.clients[&mira].text().contains("molecules"));
        assert_eq!(fields(&mut game, "mira")["gold"], 47);
    }
    let before = game.operations().len();
    let read = game.types(god, "purge mira").text();
    assert!(read.contains("Ok."), "{read}");
    let writes = game.operations();
    let steps = writes[before..]
        .iter()
        .map(|one| one["op"].as_str().unwrap());
    assert_eq!(steps.collect::<Vec<_>>(), SAVE);
    let read = game.types(god, "purge mira").text();
    assert!(read.contains("I don't see that here."), "{read:?}");
    // Nobody hears it any more.
    game.send(mira, "say hello");
    // Neither does anybody come through these rooms of the city, nor what their zone brings.
    game.types(god, "purge room 3100 3120");
    let there = [3098, 3100, 3120, 3121].map(|room| game.ask(&format!("room {room}"))[0] == "1");
    assert_eq!(there, [true, false, false, true]);
    for _ in 0..3 {
        game.see("hour");
    }
    sailor(&mut game);
    game.types(god, "switch sailor");
    game.types(god, "return");
    game.types(god, "purge zorbane");
    game.see("run 40");
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// A druid waits in the original room. The number can be used again
/// before the next pulse, but the new room does not inherit the spell.
fn when_the_same_room_number_returns() {
    let mut game = Game::start(Build::Sanitize);
    let _ = god(&mut game);
    game.see("set zorbane trust 0");
    game.see("place zorbane 1531");
    game.see("enforest zorbane");
    game.see("run 3");
    assert_eq!(game.ask("magic zorbane"), ["343 1"]);
    game.see("place zorbane 1530");
    game.see("raze 1531");
    assert_eq!(game.ask("room 1531"), ["0"]);
    game.see("rebuild 1531");
    assert_eq!(game.ask("room 1531"), ["1"]);
    game.see("place zorbane 1531");
    assert_eq!(game.ask("magic zorbane"), ["343 0"]);
    game.see("run 3");
    assert_eq!(game.ask("magic zorbane"), Vec::<String>::new());
    game.end();
}

/// The Rust room can be put back under the same number. It is itself again and no
/// timer of the old room can reach it. The druid's own timer still runs.
fn when_a_forest_goes() {
    use conformance::land::{Character, Land, Ours, Room};
    use conformance::world::NOW;
    use game::pulse::{Event, Heart};
    use game::world::code::Sector;
    use game::world::live::Timer;

    let land = Land {
        rooms: vec![Room::default(); 2],
        characters: vec![Character {
            name: "Jan".into(),
            room: Some(0),
            ..Character::default()
        }],
        ..Land::default()
    };
    let mut ours = Ours::new(&land);
    let world = &mut ours.world;
    let (here, there) = (ours.rooms[0], ours.rooms[1]);
    let jan = ours.characters[0];
    let own = world.room(here).unwrap().sector;
    let forest = Sector::Forest.into();
    assert_ne!(own, forest);
    let mut heart = Heart::start(NOW);
    let mut pulses = |world: &mut game::world::live::World| {
        heart.begin(NOW);
        let mut went_off = 0;
        while let Some(due) = heart.next(world) {
            if let Event::Timer {
                what: Timer::Rite(rite),
                ..
            } = due
            {
                went_off += 1;
                assert_eq!(world.rite_goes_on(rite), None);
            }
        }
        went_off
    };
    world.spreads_forests(jan, 12);
    assert_eq!(pulses(world), 1);
    assert_eq!(world.room(here).unwrap().sector, forest);
    assert!(world.remove_room(here).is_err());
    assert_eq!(world.room(here).unwrap().sector, forest);
    assert_eq!(world.leave(jan), Some(here));
    let _ = world.enter(jan, there).unwrap();
    let room = world.remove_room(here).unwrap();
    assert_eq!(room.sector, own);
    let new = world.enter_room(room).unwrap();
    assert_ne!(here, new);
    assert_eq!(pulses(world), 1);
    assert_eq!(world.room(new).unwrap().sector, own);
    assert_eq!(world.room(there).unwrap().sector, forest);
    assert_eq!(world.end_rites(jan), [there]);
    assert_eq!(pulses(world), 0);

    // Preparation survives until the normal check, which knows the old room by identity.
    let spell = game::skills::Skill::Enforest;
    world.waits_for_others(jan, spell, 0);
    assert_eq!(pulses(world), 1);
    assert_eq!(world.takes_part(jan, spell), Some(0));
    assert_eq!(world.leave(jan), Some(there));
    let room = world.remove_room(there).unwrap();
    let replacement = world.enter_room(room).unwrap();
    assert_ne!(replacement, there);
    let _ = world.enter(jan, replacement).unwrap();
    assert_eq!(world.takes_part(jan, spell), Some(0));
    assert_eq!(pulses(world), 1);
    assert_eq!(world.takes_part(jan, spell), None);
    assert_eq!(pulses(world), 0);
}

/// The room disappears with a spell still on it. The druid can keep making forests, the
/// pulse ends, and an aura stays with its caster until the next check of the zone.
fn while_magic_lasts(action: &str, message: &str, spell: i32) {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    for line in [
        "place zorbane 1531",
        "set zorbane aura 100",
        "set zorbane scrying 100",
        "learns zorbane 337 100",
        "learns zorbane 343 100",
    ] {
        game.see(line);
    }
    game.see("set zorbane mana 1000");
    game.see(&format!("do zorbane {}", hex(action.as_bytes())));
    let read = game.see("pulse").clients[&god].text();
    assert!(read.contains(message), "{action}: {read}");
    game.see("run 3");
    let before = game.ask("magic zorbane");
    assert!(before.contains(&format!("{spell} 1")), "{before:?}");
    game.see("place zorbane 1530");
    game.see("raze 1531");
    assert_eq!(game.ask("room 1531")[0], "0");
    let remaining = match spell {
        343 => vec!["343 0"],
        339 => vec!["339 0"],
        _ => vec![],
    };
    assert_eq!(game.ask("magic zorbane"), remaining);
    game.see("set zorbane trust 0");
    game.see("clock 5");
    let read = game.see("run 28").clients[&god].text();
    if spell == 339 {
        assert!(
            read.contains("Your fire aura has been extinguished."),
            "{read}"
        );
    }
    let left = game.ask("magic zorbane");
    if spell == 343 {
        assert!(left.contains(&"343 1".to_owned()), "{left:?}");
    } else {
        assert!(left.is_empty(), "{left:?}");
    }
    game.see("clock 5");
    game.see("run 28");
    game.see("ends zorbane purge");
    game.see("run 20");
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// An empty list, no sale and the ordinary prayer from actions.
fn while_the_store_is_empty() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    game.see("set zorbane trust 10");
    game.see("set zorbane gold 1000000");
    for (shop, lines) in [
        (
            2631,
            &[
                ("list", "Available pets are:"),
                ("buy beagle", "There is no such pet!"),
            ][..],
        ),
        (
            3031,
            &[
                ("list", "currently storing"),
                ("buy somebody", "There is no such corpse!"),
            ],
        ),
        (
            3054,
            &[("pray", "You feel righteous, and maybe a little foolish.")],
        ),
    ] {
        game.see(&format!("place zorbane {shop}"));
        let store = shop + 1;
        let there = format!("room {store}");
        assert_eq!(game.ask(&there)[0], "1");
        let read = game.types(god, &format!("purge room {store}")).text();
        assert!(read.contains("Ok."), "{read}");
        assert_eq!(game.ask(&there)[0], "0");
        for &(action, message) in lines {
            let read = game.types(god, action).text();
            assert!(read.contains(message), "{read}");
            assert_eq!(fields(&mut game, "zorbane")["gold"], 1_000_000);
        }
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// The same, with files in memory, also without a link and when Mira is in another body.
fn while_the_save_waits(linked: bool, body: i64) {
    use conformance::land::{Character, Land, Room, Thing};
    use conformance::mail::save_of;
    use conformance::movement::flag::ACT_POLYSELF;
    use conformance::places::Place;
    use conformance::save::Save;
    use conformance::telling::{Event, Ours, Scene};
    use game::gods::purging::{How, purge};
    use game::save::InFile;
    use game::world::number::RoomNumber;

    let one = |name: &str| Character {
        room: Some(0),
        name: name.into(),
        words: name.into(),
        level: 40,
        position: 8,
        ..Character::default()
    };
    let god = Character {
        trust: 10,
        all_seeing: true,
        ..one("Zorbane")
    };
    let mut characters = vec![god, one("Mira"), one("Ben")];
    if body != 0 {
        characters.push(Character {
            body,
            shape_of: Some(1),
            ..one("fox")
        });
    }
    let has = if body & ACT_POLYSELF != 0 { 3 } else { 1 };
    let ring = Thing {
        place: Place::Carried(has),
        words: "ring".into(),
        name: "a ring".into(),
        of_a_kind: true,
        ..Thing::default()
    };
    let scene = Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters,
            items: vec![ring],
            ..Land::default()
        },
        connections: vec![Some(0), linked.then_some(1), Some(2)],
        ..Scene::default()
    };
    let warning = Event::Read(0, "!!! SAVE FAILED !!! They are still here.\n\r".into());
    if body == 0 {
        // A body in the store has no save of its own.
        let mut store = scene.clone();
        store.land.rooms_before = RoomNumber::STORAGE.0 - 1;
        let mut stored = Ours::new(&store);
        let [god, mira] = [0, 1].map(|n| stored.land.characters[n]);
        purge(&mut stored, god, b"mira", How::Purge);
        assert_eq!(stored.happened(), std::slice::from_ref(&warning));
        assert!(stored.mail.files.log.is_empty() && stored.mail.files.all.is_empty());
        assert_eq!(stored.land.world.room_of(mira), Some(stored.land.rooms[0]));
    }
    let mut game = Ours::new(&scene);
    let [god, mira] = [0, 1].map(|n| game.land.characters[n]);
    let acts = game.land.world.body_of(mira);
    let room = game.land.rooms[0];
    let ring = game.land.items[0];
    let name = save_of("mira");
    for which in [InFile::Last, InFile::This] {
        let before = game.mail.files.log.len();
        game.mail.cannot_save = Some(which);
        purge(&mut game, god, b"mira", How::Purge);
        assert_eq!(game.happened(), std::slice::from_ref(&warning));
        assert_eq!(game.mail.files.log.len(), before + 1);
        assert_eq!(
            game.mail.files.all.contains_key(&name),
            which == InFile::This
        );
        let world = &game.land.world;
        assert_eq!(world.room_of(mira), Some(room));
        assert_eq!(world.body_of(mira), acts);
        assert_eq!(
            world.place(ring),
            Some(game.land.place(Place::Carried(has)))
        );
    }

    game.mail.cannot_save = None;
    purge(&mut game, god, b"mira", How::Purge);
    let events = game.happened();
    let saved = Event::Saved(1, false);
    assert_eq!(events.first(), Some(&saved));
    let saves = events
        .iter()
        .filter(|event| matches!(event, Event::Saved(..)));
    assert_eq!(saves.count(), 1);
    assert!(events.ends_with(&[Event::Gone(1), Event::Read(0, "Ok.\n\r".into())]));
    let reads = |who, words: &str| {
        events.iter().any(|event| {
            matches!(event, Event::Read(reader, text)
                if *reader == who && String::from_utf8_lossy(text.as_bytes()).contains(words))
        })
    };
    // A borrowed monster stays where it was. A shape turns back into its owner in plain sight.
    assert_eq!(
        reads(1, "You return to your original form."),
        linked && body != 0
    );
    assert_eq!(reads(2, "turns liquid"), body & ACT_POLYSELF != 0);
    assert!(reads(2, "disintegrates"));
    assert_eq!(reads(2, "link."), linked);
    let world = &game.land.world;
    assert!(world.room(room).is_some());
    assert!(world.character(mira).is_none() && world.item(ring).is_none());
    assert_eq!(world.character(acts).is_some(), acts != mira && has == 1);
    let save = Save::decode(&game.mail.files.all[&name]).unwrap();
    assert_eq!(save.objects.len(), 1);
}

/// A thing that a god has fiddled with is still with whoever has it, and goes like any other.
#[test]
fn a_thing_with_other_numbers_can_go() {
    let mut game = Game::start(Build::Sanitize);
    let god = god(&mut game);
    for line in [
        "load obj 3022",
        "fiddle sword room 3001",
        "fiddle sword weight -5",
        "drop sword",
        "purge",
    ] {
        game.types(god, line);
    }
    assert_eq!(found(&game), Vec::<String>::new());
    game.end();
}

/// These ask nobody's trust, as in C++: compat/README.md leaves it to the owner. No other command may
/// get around the question like this.
#[test]
fn only_these_are_done_to_everybody() {
    let everybody = DEEDS.iter().filter(|(_, whom)| *whom == Whom::Everybody);
    let names: Vec<&str> = everybody.map(|(name, _)| *name).collect();
    assert_eq!(names, ["Scatter", "LogAll", "Allow", "Short", "Describe"]);
}
