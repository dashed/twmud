//! Whoever leaves the game in the middle of a blow, as programs and what somebody runs into can have
//! them do. What was going on ends for them, and goes on for all others.

use conformance::combat::number::{ACT_ISNPC, HOLD, ITEM_ARMOR, ITEM_WEAPON, WEAR_BODY, WIELD};
use conformance::combat::{Answer, Event, Server, Who};
use ephyra::Source;

use super::program;
use crate::{cover, reaches};

/// What other parts of the server do in a fight, in which somebody can leave the game.
const PARTS: [&str; 13] = [
    "flee",
    "kill2",
    "death1",
    "death2",
    "zone_death",
    "arena",
    "special",
    "health",
    "fight1",
    "fight2",
    "items",
    "spell",
    "move",
];

/// These come up less often than the others, so that a third of the fights are about them.
const RARE: [&str; 4] = ["arena", "flee", "death1", "spell"];

/// These look for themselves whether somebody is gone: the programs for a death, and the search
/// for somebody to hate.
const LOOK_THEMSELVES: [&str; 2] = ["death1", "death2"];

/// People who fight, and what comes last: a blow, something thrown, an arrow or a round. The first
/// of them does it to the second.
#[derive(Clone, Debug)]
struct Fight {
    requests: Vec<String>,
    last: String,
    /// Which one of the parts, and who it takes out of the game.
    part: usize,
    is_rare: bool,
    whose: usize,
    gone: Who,
}

/// What by itself comes about too seldom, so that some of the fights are made for it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Anything,
    /// The first of them leaves, as somebody who is weak flees from what they have shot or thrown.
    Shooter,
    /// The first of them leaves as their weapon lets out a spell on somebody who is strong.
    Weapon,
    /// The second leaves as they flee from a blow.
    Flight,
    /// The second leaves as a blow in an arena would have killed them.
    Arena,
}

fn fight(g: &mut Source) -> Fight {
    const ARENA: i64 = 1 << 15;
    const SPECIAL: i64 = 1 << 0;
    const SCAVENGER: i64 = 1 << 2;
    const WIMPY_MONSTER: i64 = 1 << 7;
    const WIMPY: i64 = 1 << 7;
    let is_about = *g.weighted(&[
        (3, About::Shooter),
        (5, About::Weapon),
        (2, About::Flight),
        (3, About::Arena),
        (14, About::Anything),
    ]);
    let people = g.int(2..=4_usize);
    let arena = match is_about {
        About::Arena => ARENA,
        _ => *g.pick(&[0, 0, ARENA]),
    };
    let mut requests: Vec<String> = vec!["new".to_owned(), format!("room {arena} 0")];
    requests.push("room 0 0".to_owned());
    let mut set = |request: String| requests.push(request);
    for who in 0..people {
        set("character 0".to_owned());
        let mut be = |what: &str, value: i64| set(format!("be {who} {what} {value}"));
        let is_weak = matches!(is_about, About::Shooter | About::Flight) && who == 1;
        let has_lost = is_about == About::Arena && who == 1;
        if g.bool() && !has_lost {
            let more = *g.pick(&[0, SPECIAL, SPECIAL | WIMPY_MONSTER, SCAVENGER]);
            let more = if is_weak { WIMPY_MONSTER } else { more };
            be("body", ACT_ISNPC | more);
        } else {
            be("connected", 1);
            let flags = *g.pick(&[if is_weak { WIMPY } else { 0 }, WIMPY]);
            be("flags", if has_lost { 0 } else { flags });
            be("dies", i64::from(g.int(0..3) == 0));
        }
        be("level_2", g.int(1..=60));
        be(
            "hit",
            match is_about {
                About::Shooter | About::Flight => g.int(20..=30),
                About::Weapon => 100,
                About::Arena if has_lost => 1,
                About::Arena | About::Anything => g.int(1..=30),
            },
        );
        be("max_hit", 100);
        be("experience", 1000);
        be("dice", 3);
        be("sides", 6);
        be("attacks", g.int(1..=3));
        be("to_hit", 100);
        be("wimpy", *g.pick(&[0, 20]));
        be("sees", g.int(0..=4));
        be("clear", 1);
    }
    let last = match is_about {
        About::Shooter => g.int(0..2),
        About::Weapon | About::Flight | About::Arena => 2,
        About::Anything => g.int(0..5),
    };
    for who in 0..people {
        let whom = g.index(people + 1);
        if whom < people {
            set(format!("hate {who} {whom}"));
        }
    }
    let has_bow = last == 0;
    let mut item = 0;
    if has_bow {
        // It is for arrows of no number, as this one is, and needs no strength.
        set(format!("item {ITEM_WEAPON} -1 0 0 0 0 0 1"));
        set(format!("wear {item} 0 {HOLD}"));
        set(format!("item {ITEM_WEAPON} 0 2 6 12 0 0 1"));
        set(format!("wear {} 0 {WIELD}", item + 1));
        item += 2;
    }
    for who in 0..people {
        let is_armed = g.bool() || is_about == About::Weapon && who == 0;
        if !(has_bow && who == 0) && is_armed {
            set(format!("item {ITEM_WEAPON} 0 2 6 6 0 0 1"));
            // APPLY_WEAPON_SPELL, twice
            set(format!("apply {item} 30 5"));
            set(format!("apply {item} 30 6"));
            set(format!("wear {item} {who} {WIELD}"));
            item += 1;
        }
        if g.bool() {
            set(format!("item {ITEM_ARMOR} 0 0 0 0 0 0 1"));
            set(format!("wear {item} {who} {WEAR_BODY}"));
            item += 1;
        }
    }
    set(format!("item {ITEM_WEAPON} 0 3 6 12 0 0 1"));
    for who in 0..people {
        if g.int(0..10) < 7 {
            set(format!("start {who} {}", (who + g.int(1..people)) % people));
        }
    }
    let choices = (0..60).map(|_| g.int(0..10_000_u32).to_string());
    set(format!("choices {}", choices.collect::<Vec<_>>().join(" ")));
    let last = match last {
        0 => "shoot 0 1".to_owned(),
        1 => format!("shot 0 1 {item} 1 1"),
        2 => "blow 0 1 -1".to_owned(),
        _ => "round".to_owned(),
    };
    Fight {
        requests,
        last,
        part: g.int(0..1_000),
        is_rare: is_about != About::Anything || g.int(0..3) == 0,
        whose: g.int(0..1_000),
        gone: match is_about {
            About::Anything => g.int(0..people),
            About::Shooter | About::Weapon => 0,
            About::Flight | About::Arena => 1,
        },
    }
}

/// The same fight each time, but that somebody leaves at an event of the last request.
fn fought(server: &mut Server, fight: &Fight, leaves: Option<(usize, Who)>) -> Answer {
    for request in &fight.requests {
        if request.starts_with("start") {
            server.does(request);
        } else {
            server.set(request);
        }
    }
    if let Some((event, who)) = leaves {
        server.set(format_args!("then {event} gone {who}"));
    }
    server.does(&fight.last)
}

/// Somebody weak flees from a blow that hits, and one of the two leaves the game on the way. Then
/// nobody fights any more, and whoever asked for the damage learns whether it is over for the one who
/// was struck. This is a scene of its own, so that it does not hang on what is generated.
#[test]
fn a_blow_ends_in_flight() {
    const WIMPY: i64 = 1 << 7;
    let mut server = Server::new(program());
    let mut scene = |last: &str, leaves: Option<(usize, Who)>| {
        for request in ["new", "room 0 0", "character 0", "character 0"] {
            server.set(request);
        }
        server.set("be 0 to_hit 1000");
        server.set(format_args!("be 1 flags {WIMPY}"));
        server.set("be 1 hit 15");
        // One that lets out spells, if the draw after the blow says so.
        server.set(format_args!("item {ITEM_WEAPON} 0 1 1 0 0 0 1"));
        server.set("apply 0 30 5");
        server.set("apply 0 30 6");
        server.set(format_args!("wear 0 0 {WIELD}"));
        server.set(format_args!("choices{}", " 0".repeat(40)));
        if let Some((event, who)) = leaves {
            server.set(format_args!("then {event} gone {who}"));
        }
        let logged = server.log().len();
        let answer = server.does(last);
        let log = server.log();
        // Whoever has left is asked to do nothing, or the server would write that it refuses.
        let tried = log[logged..]
            .lines()
            .find(|line| line.contains("has left the game, and"));
        assert_eq!(tried, None, "{last}, {leaves:?}");
        answer
    };
    for last in ["blow 0 1 -1", "damage 0 1 1 498"] {
        let flees = |event: &Event| matches!(event, Event::Part(part, _) if part == "flee");
        let whole = scene(last, None);
        let flight = whole.events.iter().position(flees).expect("a flight");
        // They go on while both are there: a blow with the draw for the spells, and both spells.
        let is_blow = last.starts_with("blow");
        let spells = if is_blow { 2 } else { 0 };
        assert_eq!(whole.parts("spell").len(), spells);
        assert_eq!(whole.answer, 0);
        for gone in [0, 1] {
            let over = scene(last, Some((flight, gone)));
            assert_eq!(over.events[..=flight], whole.events[..=flight]);
            let rest = over.events[flight + 1..].iter();
            let rest = rest.filter(|event| matches!(event, Event::Drew(..) | Event::Part(..)));
            // Whoever was struck still lives if the other one leaves, so that there is a draw for the
            // spells of the weapon. Nobody is there from whom one could come.
            let draws = usize::from(is_blow && gone == 0);
            let rest: Vec<_> = rest.collect();
            assert_eq!(rest.len(), draws, "{last}, {gone} is gone: {rest:?}");
            assert!(over.parts("spell").is_empty());
            assert_eq!(over.answer, i64::from(!is_blow && gone == 1));
            assert_eq!(over.seen.combat, []);
            assert!(over.seen.characters[gone].is_none());
            assert!(over.seen.characters[1 - gone].is_some());
        }
        // If either leaves at the first of the two spells, the second one does not come.
        let is_spell = |event: &Event| matches!(event, Event::Part(part, _) if part == "spell");
        if let Some(first) = whole.events.iter().position(is_spell) {
            for gone in [0, 1] {
                let over = scene(last, Some((first, gone)));
                assert_eq!(over.parts("spell").len(), 1, "{gone} is gone");
            }
        }
    }
}

#[test]
fn nobody_fights_on_who_is_gone() {
    const SHOT: &str = "something is thrown at somebody, who flees from it";
    const ARROW: &str = "an arrow hits somebody, who flees from it";
    const SHOOTER: &str = "whoever threw it leaves then, and the other one lives";
    const STRUCK: &str = "whoever is struck leaves in flight";
    const STRIKES: &str = "whoever strikes leaves as the other one flees";
    const ARENA: &str = "somebody leaves instead of coming back to life";
    const NO_OPPONENT: &str = "the opponent of a monster leaves in one of its programs";
    const ITSELF: &str = "a monster leaves in one of its programs";
    const KILLER: &str = "whoever killed leaves before the death is over";
    const FIRST_SPELL: &str = "whoever strikes leaves at the first of two spells of a weapon";
    const OVER: &str = "a blow is over, as whoever was struck leaves in flight";
    let outcomes = [
        SHOT,
        ARROW,
        SHOOTER,
        STRUCK,
        STRIKES,
        ARENA,
        NO_OPPONENT,
        ITSELF,
        KILLER,
        FIRST_SPELL,
        OVER,
    ];
    let mut server = Server::new(program());
    reaches(&outcomes, 400, fight, |fight| {
        let whole = fought(&mut server, &fight, None);
        let parts = whole
            .events
            .iter()
            .enumerate()
            .filter_map(|(place, event)| match event {
                Event::Part(name, about) if PARTS.contains(&&**name) => {
                    Some((place, &**name, about))
                }
                _ => None,
            });
        let parts: Vec<_> = parts.collect();
        // Each kind of part is as likely, however often it comes.
        let kinds = PARTS
            .iter()
            .filter(|kind| parts.iter().any(|part| part.1 == **kind));
        let kinds: Vec<_> = kinds.collect();
        if kinds.is_empty() {
            return;
        }
        let rare = RARE.iter().find(|kind| kinds.contains(kind));
        let any = kinds[fight.part % kinds.len()];
        let kind = *rare.filter(|_| fight.is_rare).unwrap_or(any);
        let such: Vec<_> = parts.iter().filter(|part| part.1 == kind).collect();
        let (place, _, about) = such[fight.whose % such.len()];

        let logged = server.log().len();
        let after = fought(&mut server, &fight, Some((*place, fight.gone)));
        for event in &after.events[place + 1..] {
            if let Event::Part(part, about) = event
                && !LOOK_THEMSELVES.contains(&&**part)
            {
                assert!(!about.contains(&-1), "after {kind}: {event:?}");
            }
            let is_nobody = matches!(event, Event::Act { actor: None, .. });
            assert!(!is_nobody, "after {kind}: {event:?}");
        }
        // Nobody is called dead who has neither died nor left as they fled, which is into a trap.
        let said = |what: &str| {
            after.events.iter().any(|event| match event {
                Event::Act { text, .. } | Event::Told(_, _, text) => text.contains(what),
                _ => false,
            })
        };
        let left = format!("Body{} is dead! ", fight.gone);
        assert!(
            !said(" is dead! ") || said("You are dead!") || said(&left),
            "after {kind}: {:?}",
            after.events
        );
        let log = server.log();
        let tried = log[logged..]
            .lines()
            .find(|line| line.contains("has left the game, and"));
        assert_eq!(tried, None, "after {kind}");

        let gone = fight.gone as i64;
        // Not even the draw for the spells of the weapon comes any more.
        let is_over = kind == "flee" && about[0] == gone && fight.last.starts_with("blow");
        if is_over {
            let rest = &after.events[place + 1..];
            let draws = rest.iter().any(|event| matches!(event, Event::Drew(..)));
            assert!(!draws, "after {kind}: {rest:?}");
        }
        cover(is_over, OVER);
        let is_monster = matches!(kind, "special" | "health" | "fight1" | "fight2");
        let throws = fight.last.starts_with("shot");
        cover(kind == "flee" && throws, SHOT);
        cover(kind == "flee" && fight.last.starts_with("shoot"), ARROW);
        cover(
            kind == "flee" && throws && about[0] == 1 && gone == 0,
            SHOOTER,
        );
        cover(kind == "flee" && about[0] == gone, STRUCK);
        // Whoever struck them did so just before.
        let blows = whole.events[..*place].iter().rev();
        let striker = blows.into_iter().find_map(|event| match event {
            Event::Act { actor, other, .. } if other.map(|who| who as i64) == Some(about[0]) => {
                *actor
            }
            _ => None,
        });
        cover(kind == "flee" && striker == Some(fight.gone), STRIKES);
        cover(kind == "arena" && about[0] == gone, ARENA);
        cover(is_monster && about.get(1) == Some(&gone), NO_OPPONENT);
        cover(is_monster && about[0] == gone, ITSELF);
        cover(kind == "death1" && about[1] == gone, KILLER);
        let next = whole.events.get(place + 1);
        let is_first = matches!(next, Some(Event::Part(next, _)) if next == "spell");
        cover(kind == "spell" && is_first && about[1] == gone, FIRST_SPELL);
    });
}
