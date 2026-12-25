//! The commands that use up what there is to eat and to drink: `game::drinking` must say what the server's own
//! `do_eat`, `do_drink`, `do_sip`, `do_taste`, `do_pour` and `Fountain` say, and leave the same in each cup, as
//! heavy and by the same words, and everybody as drunk, full, quenched and poisoned.
//!
//! That pouring makes and spills nothing is proved (`game::drinks`), and is no claim of this file.

use conformance::bank::Visit;
use conformance::commands::hex;
use conformance::land::Own;
use conformance::things::FOR_MEALS;
use game::world::live::Alms;

use super::carrying::{FULL, SHAPE, some_player, some_scene};
use super::looking::{both, does};
use super::socials::server;
use super::*;

const DRINK_CONTAINER: i64 = 17;
const FOOD: i64 = 19;
/// `APPLY_EAT_SPELL` in structs.h.
const EAT_SPELL: i64 = 31;

/// A room with a fountain.
const TEMPLE: i64 = 3005;
/// What a fountain hears, by the numbers of the commands.
const FOR_IT: [(&str, u16); 3] = [("beg", 178), ("drink", 11), ("fill", 248)];

#[derive(Clone, Debug)]
struct Case {
    scene: Scene,
    lines: Vec<(usize, &'static str, &'static str)>,
    alms: Alms,
    seed: u32,
}

/// What they type. `fill` and `beg` are only for a fountain, and so is `drink water`.
const MEALS: [(&str, &str); 53] = [
    ("beg", ""),
    ("beg", ""),
    ("beg", " water"),
    ("drink", " cup"),
    ("drink", " cup"),
    ("drink", " cup"),
    ("drink", " cup"),
    ("drink", " 2.cup"),
    ("drink", " the cup"),
    ("drink", " barrel"),
    ("drink", " beer"),
    ("drink", " bread"),
    ("drink", " water"),
    ("drink", " Fountain"),
    ("drink", " fountain"),
    ("drink", ""),
    ("sip", " cup"),
    ("sip", " cup"),
    ("sip", " 2.cup"),
    ("sip", " barrel"),
    ("sip", " bread"),
    ("sip", " crown"),
    ("taste", " cup"),
    ("taste", " bread"),
    ("taste", " bread"),
    ("taste", " 2.bread"),
    ("taste", " crown"),
    ("eat", " bread"),
    ("eat", " bread"),
    ("eat", " bread"),
    ("eat", " 2.bread"),
    ("eat", " sword"),
    ("eat", " crown"),
    ("eat", " crown"),
    ("eat", " crown"),
    ("pour", " cup barrel"),
    ("pour", " cup barrel"),
    ("pour", " barrel cup"),
    ("pour", " barrel cup"),
    ("pour", " cup 2.cup"),
    ("pour", " cup out"),
    ("pour", " beer out"),
    ("pour", " beer out"),
    ("pour", " cup into the barrel"),
    ("pour", " cup cup"),
    ("pour", " cup"),
    ("pour", " cup bread"),
    ("pour", " bread cup"),
    ("pour", " crown cup"),
    ("pour", ""),
    ("fill", " cup"),
    ("fill", " barrel"),
    ("fill", " bread"),
];

fn some_eater(g: &mut Source, name: &str) -> Character {
    let feels = [0, 0, 0, 0, 5, 11, 16, 20, 21, 24, -1];
    let is = some_player(g, name);
    let own = is.own.map(|own| Own {
        feels: [0; 3].map(|_| *g.pick(&feels)),
        experience: *g.pick(&[0, 0, 1, 2, 5000]),
        ..own
    });
    Character { own, ..is }
}

/// What somebody gets from food, or from something else that a god eats. Most of the numbers are spells.
fn some_spell(g: &mut Source) -> (i64, i64) {
    const FOR_WEAPONS: i64 = 30;
    let on = *g.pick(&[EAT_SPELL, EAT_SPELL, EAT_SPELL, FOR_WEAPONS]);
    let by = match g.bool_with(0.2) {
        true => *g.pick(&[-1, 0, 100_000, 2_102_272]),
        false => *g.pick(&FOR_MEALS),
    };
    (on, by)
}

/// Food, or a container for drinks. Of its kind each weighs less than what it holds, as most do, or more. One
/// from an old save has more in it than it holds.
fn some_meal(g: &mut Source, n: usize, holders: [usize; 4]) -> Thing {
    let is_food = g.bool_with(0.3);
    let words = match is_food {
        true => "bread",
        false => *g.pick(&[
            "cup",
            "water cup",
            "Ale cup brass",
            "barrel",
            "local barrel",
            "beer",
        ]),
    };
    let marks = *g.pick(&[0, 0, 0, 0, 0, 1, 1, 2, 3]);
    let holds = *g.pick(&[0, 1, 5, 8, 48]);
    let has = *g.pick(&[0, 1, 3, holds, holds, holds + 30]);
    let empty = *g.pick(&[-47, -7, 0, 1, 20]);
    let place = match g.bool_with(0.15) {
        true => Place::Room(0),
        false => Place::Carried(*g.pick(&holders)),
    };
    Thing {
        place,
        kind: if is_food { FOOD } else { DRINK_CONTAINER },
        values: match is_food {
            true => [*g.pick(&[0, 1, 1, 2, 12, 30]), 0, 0, marks],
            false => [holds, has, g.int(-1..18), marks],
        },
        empty: (!is_food).then_some(empty),
        effects: match is_food && g.bool_with(0.4) {
            true => (0..g.int(1..=3)).map(|_| some_spell(g)).collect(),
            false => Vec::new(),
        },
        weight: 1,
        can_be_taken: true,
        ..thing(words, &format!("thing {n}"))
    }
}

fn some_case(g: &mut Source) -> Case {
    let (mut scene, plays) = some_scene(g, some_eater);
    scene.land.rooms.push(Room::default());
    scene.land.rooms_before = TEMPLE - 1;
    scene.land.ask_monsters();
    let [ann, ben] = plays;
    let holders = [ann, ann, ben, SHAPE];
    let count = *g.pick(&[4, 8, 12]);
    scene.land.items = (0..count).map(|n| some_meal(g, n, holders)).collect();
    // What nobody can eat, but for a god.
    scene.land.items.push(Thing {
        place: Place::Carried(*g.pick(&[ann, ben])),
        can_be_taken: true,
        effects: vec![some_spell(g)],
        ..thing("crown", "a crown")
    });
    // Somebody has nothing but a cup from an old save, which holds nothing and has something in it.
    let has_old_cup = g.bool_with(0.07);
    if has_old_cup {
        let items = &mut scene.land.items;
        for item in items.iter_mut() {
            if item.place == Place::Carried(ann) {
                item.place = Place::Room(1);
            }
        }
        for (words, holds, has) in [("water cup", 0, 30), ("barrel", 8, 1)] {
            items.push(Thing {
                place: Place::Carried(ann),
                kind: DRINK_CONTAINER,
                values: [holds, has, 0, 0],
                empty: Some(0),
                weight: 1,
                ..thing(words, words)
            });
        }
    }
    let lines = (0..12).map(|line| {
        if has_old_cup && line == 0 {
            return (ann, "pour", " cup barrel");
        }
        let who = match g.bool_with(0.06) {
            true => SHAPE,
            false => plays[usize::from(g.bool_with(0.35))],
        };
        let (command, argument) = match g.bool_with(0.1) {
            true => ("get", " all"),
            false => *g.pick(&MEALS),
        };
        (who, command, argument)
    });
    Case {
        lines: lines.collect(),
        scene,
        alms: Alms {
            level: *g.pick(&[0, 1, 3, 3, 50, 255]),
            gold: *g.pick(&[0, 100, FULL as u32]),
        },
        seed: g.int(0..=u32::MAX),
    }
}

const SEEN: [&str; 40] = [
    "a bad taste",
    "a cup is emptied",
    "a cup is filled",
    "a cup that holds nothing spills the rest",
    "a drink",
    "a drink is poisoned",
    "a god eats what is no food",
    "a newcomer begs",
    "a newcomer has no room for the gold",
    "a sip",
    "a sip is poisoned",
    "a spell in food",
    "a spell in food that is none",
    "a taste",
    "another drink is in it",
    "another spell in the same food",
    "eaten",
    "food from the fountain",
    "food is poisoned",
    "from the fountain",
    "gets drunk",
    "gets full",
    "it turns into slime",
    "no cup to fill",
    "no cup to pour from",
    "no cup to pour into",
    "no food",
    "no food to taste",
    "no room in the cup",
    "nothing in the cup",
    "nothing is left of the food",
    "nothing to pour",
    "poured",
    "poured into itself",
    "somebody else begs",
    "the only word of a cup stays",
    "too drunk to drink",
    "too drunk to sip",
    "too full to drink",
    "too full to eat",
];

#[test]
fn everybody_eats_and_drinks_as_in_the_server() {
    let mut server = server();
    server.is_quiet();
    reaches(&SEEN, 1000, some_case, |case| {
        let mut ours = both(&mut server, &case.scene, case.seed);
        server.has_a_disk(true);
        server.set_alms(case.alms);
        ours.set_alms(case.alms);
        let people = &case.scene.land.characters;
        let mut had = server.meals();
        assert_eq!(ours.meals(), had, "before anybody does anything");
        let mut had_gold = purses(&mut server, people);
        for (who, command, argument) in &case.lines {
            let say = (*who, *command, *argument);
            let is = |name: &str| *command == name;
            let at_it = FOR_IT.iter().find(|(name, _)| is(name));
            let is_there = people[*who].room == Some(0);
            let from_it = at_it.filter(|_| is_there).and_then(|(_, number)| {
                let visit = Visit {
                    who: *who,
                    command: *number,
                    argument: (*argument).into(),
                };
                let (events, took) = server.at_a_fountain(&visit);
                let our = ours.at_a_fountain(&visit);
                assert_eq!(our, (events.clone(), took), "{visit:?}");
                if took {
                    let experience = server.experience(*who);
                    assert_eq!(ours.experience(*who), experience, "{visit:?}");
                }
                took.then_some(events)
            });
            let events = match from_it {
                Some(events) => events,
                // Elsewhere nobody fills anything, and `beg` is a social.
                None if is("fill") || is("beg") => continue,
                None => told(&mut server, &mut ours, &does(*who, command, argument)),
            };
            let ate = server.meals();
            assert_eq!(ours.meals(), ate, "{say:?}, after {events:?}");
            let has = server.stores();
            assert_eq!(ours.stores(), has, "{say:?}, after {events:?}");
            let holds = purses(&mut server, people);
            assert_eq!(ours.purses(), holds, "{say:?}, after {events:?}");

            let reads = events.iter().filter_map(|event| match event {
                Event::Read(reader, text) if reader == who => {
                    Some(String::from_utf8_lossy(text.as_bytes()))
                }
                _ => None,
            });
            let read: String = reads.collect();
            let says = |text: &str| read.contains(text);
            cover(says("did not taste good"), "a bad taste");
            cover(says("You empty the "), "a cup is emptied");
            cover(says(" is filled."), "a cup is filled");
            cover(says("You drink the "), "a drink");
            cover(says("tasted rather strange ?!!?"), "a drink is poisoned");
            cover(says("It tastes like "), "a sip");
            cover(
                says("But it also had a strange taste!"),
                "a sip is poisoned",
            );
            let spells = { events.iter() }.filter(|event| matches!(event, Event::LetsOut { .. }));
            let spells = spells.count();
            cover(spells > 0, "a spell in food");
            cover(spells > 1, "another spell in the same food");
            let is_none = |event: &Event| match event {
                Event::Log(text) => text.as_bytes().starts_with(b"Illegal EAT_SPELL: "),
                _ => false,
            };
            cover(events.iter().any(is_none), "a spell in food that is none");
            cover(says("You taste the "), "a taste");
            cover(
                says("There is already another liquid"),
                "another drink is in it",
            );
            cover(says("You eat the "), "eaten");
            cover(
                says("You eat the ") && *argument == " crown",
                "a god eats what is no food",
            );
            let is_helped = says("The gods take pity");
            cover(is_helped, "a newcomer begs");
            let gets = holds[*who][0] - had_gold[*who][0];
            cover(
                is_helped && gets < i64::from(case.alms.gold),
                "a newcomer has no room for the gold",
            );
            cover(says("You are not a newbie."), "somebody else begs");
            cover(says("That tasted rather strange !!"), "food is poisoned");
            cover(says("You drink from the fountain."), "from the fountain");
            cover(says("You munch on food"), "food from the fountain");
            cover(says("You feel drunk."), "gets drunk");
            cover(says("You are full."), "gets full");
            cover(says("Thats not a drink container!"), "no cup to fill");
            cover(says("You can't pour from that!"), "no cup to pour from");
            cover(
                says("You can't pour anything into that."),
                "no cup to pour into",
            );
            cover(says("refuses to eat that"), "no food");
            cover(says("Your stomach refuses!"), "no food to taste");
            cover(says("There is no room for more."), "no room in the cup");
            cover(says("It's empty already."), "nothing in the cup");
            cover(
                says("There is nothing left now."),
                "nothing is left of the food",
            );
            cover(says(" is empty."), "nothing to pour");
            cover(says("You pour the "), "poured");
            cover(says("You juggle "), "poured into itself");
            cover(says("You're just sloshed."), "too drunk to drink");
            cover(
                says("You simply fail to reach your mouth!"),
                "too drunk to sip",
            );
            cover(
                says("Your stomach can't contain anymore!"),
                "too full to drink",
            );
            cover(says("You are too full to eat more!"), "too full to eat");
            let is_changed = is("fill") && events.is_empty() && ate != had;
            cover(is_changed, "it turns into slime");
            let was = |name: &str, holds_nothing: bool| {
                let mut both = had.0.iter().zip(&ate.0);
                both.any(|both| {
                    let (Some((was, had, _)), Some((now, has, _))) = both else {
                        return false;
                    };
                    let is_it = was == now && *was == hex(name.as_bytes());
                    is_it && had[1] > 0 && has[1] == 0 && (had[0] == 0) == holds_nothing
                })
            };
            cover(was("beer", false), "the only word of a cup stays");
            cover(
                is("pour") && was("water cup", true),
                "a cup that holds nothing spills the rest",
            );
            (had, had_gold) = (ate, holds);
        }
    });
}
