//! Who and what is where: the `World` of `game` must do as the server's own functions do
//! (`drive/places.c`), and as spec/places.spock, spec/company.spock and spec/riding.spock say.

// ephyra passes a reference to the generated type, which is a Vec here.
#![allow(clippy::ptr_arg)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::compile::{Build, driver, sources};
use conformance::places::{
    ARMOR_CLASS, CONTAINER, CONTINUAL_DARK, CONTINUAL_LIGHT, FLAGS, GROUP, HITNDAM, Item, ItemSeen,
    LIGHT, Ours, Place, Refused, RoomSeen, SLOT_HEAD, SLOT_LIGHT, SLOT_WIELD, Seen, Server, Step,
    WEAPON, WORN, makes_sense,
};
use conformance::spock::{agrees, differs};
use ephyra::Source;
use game::world::code::ItemKind;
use game::world::live::{CannotFollow, CannotMount, CannotPut, Kind, Slot};

use crate::{cover, reaches, spock_test};

pub fn program() -> &'static Path {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("places", Build::Normal))
}

/// A room that is always dark, and one that never is.
const ROOMS: [(bool, bool); 2] = [(true, true), (false, false)];
const DARK_ROOM: usize = 0;
const OTHER_ROOM: usize = 1;

/// What there is after each of these steps.
fn after(steps: &[Step]) -> Vec<Seen> {
    let mut server = Server::new(program());
    server.begin(&ROOMS);
    steps.iter().map(|step| server.step(step)).collect()
}

fn somebody(room: usize) -> Step {
    Step::Character {
        monster: true,
        room: Some(room),
    }
}

/// It lies in the other room.
fn torch(burns: i64) -> Step {
    let torch = Item {
        weight: 1,
        kind: LIGHT,
        burns,
        effects: vec![],
    };
    Step::Item(torch, Place::Room(OTHER_ROOM))
}

fn worn(weight: i64, kind: i64, effects: &[(i64, i64)]) -> Step {
    let item = Item {
        weight,
        kind,
        burns: 0,
        effects: effects.to_vec(),
    };
    Step::Item(item, Place::Room(OTHER_ROOM))
}

// ---- What patches 0104 to 0106 mended ------------------------------------------------------

/// Whether the dark room is lit after each step.
fn lit(steps: &[Step]) -> Vec<bool> {
    let all = after(steps);
    all.iter().map(|seen| !seen.rooms[DARK_ROOM].dark).collect()
}

/// As a zone gives a torch to a monster that is there already.
#[test]
fn a_torch_gives_light_where_it_is_lit() {
    let lit = lit(&[
        somebody(DARK_ROOM),
        torch(50),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        // One that has burned out gives none.
        somebody(DARK_ROOM),
        torch(0),
        Step::Put(1, Place::Worn(1, SLOT_LIGHT)),
        Step::Go(0, Some(OTHER_ROOM)),
    ]);
    assert_eq!(lit, [false, false, true, true, true, true, false]);
}

#[test]
fn whoever_leaves_takes_only_their_own_light() {
    let helmet = worn(1, WORN, &[(FLAGS, CONTINUAL_LIGHT)]);
    let lit = lit(&[
        torch(50),
        somebody(OTHER_ROOM),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        Step::Go(0, Some(DARK_ROOM)),
        somebody(DARK_ROOM),
        helmet,
        Step::Put(1, Place::Worn(1, SLOT_HEAD)),
        Step::Go(1, Some(OTHER_ROOM)),
        Step::Go(0, Some(OTHER_ROOM)),
    ]);
    assert_eq!(lit[3..], [true, true, true, true, true, false]);
}

/// Continual darkness takes in what was there before it, and gives it back when it leaves.
#[test]
fn darkness_takes_in_the_light_that_was_there_before() {
    let lit = lit(&[
        torch(50),
        torch(50),
        somebody(DARK_ROOM),
        Step::Put(0, Place::Worn(0, SLOT_LIGHT)),
        somebody(OTHER_ROOM),
        Step::Flags(1, CONTINUAL_DARK),
        Step::Go(1, Some(DARK_ROOM)),
        somebody(OTHER_ROOM),
        Step::Put(1, Place::Worn(2, SLOT_LIGHT)),
        Step::Go(2, Some(DARK_ROOM)),
        Step::Go(2, Some(OTHER_ROOM)),
        Step::Go(1, Some(OTHER_ROOM)),
    ]);
    assert_eq!(
        lit[3..],
        [true, true, true, false, false, false, true, false, true]
    );
}

#[test]
fn an_item_that_ends_leaves_no_weight_behind() {
    let bag = |weight| worn(weight, CONTAINER, &[]);
    let all = after(&[
        somebody(OTHER_ROOM),
        bag(3),
        bag(2),
        worn(200, WORN, &[]),
        Step::Put(0, Place::Carried(0)),
        Step::Put(1, Place::Inside(0)),
        Step::Put(2, Place::Inside(1)),
        Step::Used(2),
        Step::Used(1),
        Step::Used(0),
    ]);
    let weights: Vec<_> = all[4..]
        .iter()
        .map(|seen| {
            let outer = seen.items.get(&0).map(|bag| bag.weight);
            (seen.characters[&0].weight, seen.characters[&0].count, outer)
        })
        .collect();
    let bag = |weight| (weight, 1, Some(weight));
    assert_eq!(
        weights,
        [bag(3), bag(5), bag(205), bag(5), bag(3), (0, 0, None)]
    );
}

#[test]
fn an_item_that_ends_while_worn_gives_nothing_more() {
    let armor = [(ARMOR_CLASS, -20), (FLAGS, CONTINUAL_LIGHT)];
    let all = after(&[
        somebody(OTHER_ROOM),
        worn(5, WORN, &armor),
        Step::Put(0, Place::Worn(0, SLOT_HEAD)),
        Step::Used(0),
    ]);
    let given: Vec<_> = all
        .iter()
        .map(|seen| (seen.characters[&0].armor, seen.characters[&0].flags))
        .collect();
    assert_eq!(given[1..], [(200, 0), (180, CONTINUAL_LIGHT), (200, 0)]);
}

/// The first is the whip of snorklewacker hide, without the movement points.
#[test]
fn an_item_that_loses_its_darkness_keeps_the_rest() {
    let armor = (ARMOR_CLASS, -20);
    let strength = (HITNDAM, 4);
    let dark = (FLAGS, CONTINUAL_DARK);
    let cases = [
        (vec![dark, strength], vec![strength]),
        (vec![strength, dark, armor], vec![strength, armor]),
        (vec![dark, dark, armor], vec![armor]),
        (
            vec![armor, strength, armor, strength, dark],
            vec![armor, strength, armor, strength],
        ),
        // Something else is in the same effect.
        (
            vec![(FLAGS, CONTINUAL_DARK | 1), armor],
            vec![(FLAGS, 1), armor],
        ),
    ];
    for (before, rest) in cases {
        let all = after(&[
            somebody(DARK_ROOM),
            worn(5, WEAPON, &before),
            Step::Put(0, Place::Worn(0, SLOT_WIELD)),
            somebody(OTHER_ROOM),
            worn(1, WORN, &[(FLAGS, CONTINUAL_LIGHT)]),
            Step::Put(1, Place::Worn(1, SLOT_HEAD)),
            Step::Go(1, Some(DARK_ROOM)),
            Step::Put(0, Place::Carried(0)),
        ]);
        let last = all.last().unwrap();
        assert_eq!(last.items[&0].effects, rest, "of {before:?}");
        assert_eq!(last.items[&1].effects, [], "the light");
        let bare = &last.characters[&0];
        assert_eq!((bare.armor, bare.hitroll), (200, 0), "of {before:?}");
    }
}

/// Who is in both rooms after 0 has taken their group to the other one. 1, 2 and 3 are in it, 4 is
/// not, and all but `first` are in the same room as 0.
fn after_astral(first: Option<usize>) -> [Vec<usize>; 2] {
    let mut server = Server::new(program());
    server.begin(&[(false, false); 2]);
    for who in 0..5 {
        server.step(&somebody(usize::from(Some(who) == first)));
    }
    for who in 1..4 {
        server.step(&Step::Follow(who, 0));
    }
    for who in 0..4 {
        server.step(&Step::Flags(who, GROUP));
    }
    let rooms = server.astral(0, 1).rooms;
    [0, 1].map(|room| rooms[room].people.clone())
}

/// Only 3 and 0 did, before.
#[test]
fn a_group_goes_to_the_astral_plane_together() {
    assert_eq!(after_astral(None), [vec![4], vec![0, 1, 2, 3]]);
}

/// The server never came to an end with it, before.
#[test]
fn a_group_meets_one_of_its_own_on_the_astral_plane() {
    for first in 1..4 {
        let mut there: Vec<_> = (0..4).filter(|who| *who != first).collect();
        there.push(first);
        assert_eq!(after_astral(Some(first)), [vec![4], there]);
    }
}

// ---- The table in Rust ---------------------------------------------------------------------

/// Spock has items, characters, followers and riders come, move and go in the C++ server and in
/// Rust, and compares where everything is with the model after each step.
#[test]
fn both_do_what_the_specs_say() {
    let test = |spec| {
        spock_test(spec)
            .driver("places-driver", env!("CARGO_BIN_EXE_places-driver"))
            .env("PLACES", program())
    };
    // No item is ever nowhere, and nobody is ever in somebody else.
    let nowhere = ["Things::make", "Things::take"];
    let in_somebody = ["Things::make_inside", "Things::put_inside"];
    test("spec/places.spock").gives(&[
        agrees("places_cpp").without(&nowhere),
        agrees("places_rust").without(&nowhere),
        differs("places_weigh_on", "Things::end", &["counted"]),
        agrees("people_cpp").without(&in_somebody),
        agrees("people_rust").without(&in_somebody),
    ]);
    test("spec/company.spock").gives(&[
        agrees("following_cpp"),
        agrees("following_rust"),
        agrees("riding_cpp"),
        agrees("riding_rust"),
        differs("following_at_the_end", "Company::join", &["before"]),
    ]);
    test("spec/riding.spock").gives(&[
        agrees("riding_cpp"),
        agrees("riding_rust"),
        differs(
            "riding_one_by_one",
            "Riding::goes",
            &["feet", "mounted", "rides", "saddle"],
        ),
    ]);
}

/// What somebody does, and to which of those that are there then: see [`meant`].
type Choice = (u8, u16, u16, u16);

const ROOMS_THERE: usize = 4;

/// The step that a choice means now. None if there is nobody or nothing for it, or if the C++
/// server has no meaning for it. Some choices are for those of whom there are few, because what
/// happens to them is seldom come upon by chance.
fn meant(ours: &Ours, now: &Seen, (kind, a, b, c): Choice) -> Option<Step> {
    let pick = |all: Vec<usize>, n: u16| (!all.is_empty()).then(|| all[usize::from(n) % all.len()]);
    let who = |n| pick(ours.characters.keys().copied().collect(), n);
    let what = |n| pick(ours.items.keys().copied().collect(), n);
    // Half of the time one of these, if there are any.
    let few = |all: Vec<usize>, n: u16| pick(all, n / 2).filter(|_| n.is_multiple_of(2));
    let holds = |item: &usize| !now.items[item].items.is_empty();
    let nested = || {
        let items = ours.items.keys().copied();
        items
            .filter(|n| holds(n) && matches!(now.items[n].place, Place::Inside(_)))
            .collect()
    };
    let room = |n: u16| usize::from(n) % ROOMS_THERE;
    let slot = |n: u16| usize::from(n) % Slot::ALL.len();
    let gives = |item: &usize| !now.items[item].effects.is_empty();
    let is_given = |who: usize| now.characters[&who].worn.values().any(gives);
    let step = match kind {
        0..=3 => Step::Character {
            monster: a % 4 != 0,
            room: (b % 8 != 0).then(|| room(c)),
        },
        4..=11 => {
            let item = Item {
                weight: (b % 50).into(),
                kind: [CONTAINER, CONTAINER, WORN, LIGHT][usize::from(a) % 4],
                burns: [0, 24, -1][usize::from(c) % 3],
                effects: match c / 3 % 8 {
                    0 => vec![(FLAGS, CONTINUAL_LIGHT)],
                    1 => vec![(FLAGS, CONTINUAL_DARK)],
                    2 => vec![(FLAGS, CONTINUAL_DARK), (FLAGS, CONTINUAL_LIGHT)],
                    _ => vec![],
                },
            };
            let n = b / 50;
            let place = match a / 4 % 8 {
                0 => who(n).map(Place::Carried),
                1 => who(n).map(|who| Place::Worn(who, slot(a / 32))),
                2 => what(n).map(Place::Inside),
                _ => None,
            };
            Step::Item(item, place.unwrap_or(Place::Room(room(n))))
        }
        12..=13 => {
            let flags = [0, CONTINUAL_LIGHT, CONTINUAL_DARK][usize::from(b) % 3];
            Step::Flags(who(a)?, flags)
        }
        14..=21 => Step::Go(who(a)?, (b % 16 != 0).then(|| room(c))),
        22..=26 => Step::Put(what(a)?, Place::Room(room(b))),
        27..=36 => Step::Put(what(a)?, Place::Carried(who(b)?)),
        37..=44 => {
            let bare = |n: &usize| !matches!(now.items[n].place, Place::Worn(..));
            let magic = ours.items.keys().copied().filter(|n| gives(n) && bare(n));
            let what = few(magic.collect(), a).or_else(|| what(a))?;
            Step::Put(what, Place::Worn(who(b)?, slot(c)))
        }
        // Lights go where they give light.
        45..=48 => {
            let is_light = |id| {
                let item = ours.world.item(id).unwrap();
                item.kind.known() == Some(ItemKind::Light)
            };
            let lights = ours.items.iter().filter(|(_, id)| is_light(**id));
            let light = pick(lights.map(|(n, _)| *n).collect(), a)?;
            Step::Put(light, Place::Worn(who(b)?, SLOT_LIGHT))
        }
        49..=68 => Step::Put(what(a)?, Place::Inside(what(b)?)),
        // The server changes the weight of what somebody carries or of what lies in a room: of
        // what is drunk or poured. In a container it would forget whoever carries that.
        69..=71 => {
            let item = what(a)?;
            let inside = matches!(now.items[&item].place, Place::Inside(_));
            // Nothing gets lighter than 1 there.
            let least = 1 - now.items[&item].own_weight;
            (!inside).then(|| Step::Weigh(item, least + i64::from(b % 60)))?
        }
        72..=74 => Step::Used(few(nested(), b).or_else(|| what(a))?),
        75..=77 => {
            let item = few(nested(), b).or_else(|| what(a))?;
            let seen = &now.items[&item];
            // The server ends when a container is worn, or its bearer is in no room.
            let falls = match seen.place {
                Place::Room(_) | Place::Inside(_) => true,
                Place::Carried(_) => seen.around.is_some(),
                Place::Worn(..) => false,
            };
            (falls || seen.items.is_empty()).then_some(Step::Dissolve(item))?
        }
        78 => Step::Drop(who(a)?, room(b)),
        79..=80 => {
            let is_one = |who: &usize| {
                let is = &now.characters[who];
                match c % 2 {
                    0 => is.followers.len() > 1,
                    _ => is.carried.iter().any(holds),
                }
            };
            let those = ours.characters.keys().copied().filter(is_one);
            Step::Gone(few(those.collect(), b).or_else(|| who(a))?)
        }
        // The corpse of a player would be saved in a file.
        81..=84 => {
            let there = |n: &&usize| {
                let is = ours.world.character(ours.characters[*n]).unwrap();
                is.kind() != Kind::Player && now.characters[*n].room.is_some()
            };
            let monsters = ours.characters.keys().filter(there).copied();
            Step::Dies(pick(monsters.collect(), a)?)
        }
        85..=92 => {
            let who = who(a)?;
            match now.characters[&who].leader {
                Some(_) => Step::Stop(who),
                None => {
                    let leads = |n: &usize| *n != who && !now.characters[n].followers.is_empty();
                    let leaders = ours.characters.keys().copied().filter(leads);
                    let leader = few(leaders.collect(), c);
                    Step::Follow(who, leader.unwrap_or_else(|| pick_other(ours, who, b)))
                }
            }
        }
        // Darkness comes over somebody who stands by a light.
        93..=95 => {
            let has_lamp = |who: &usize| {
                let is = &now.characters[who];
                is.flags == 0 && is.worn.contains_key(&SLOT_LIGHT)
            };
            let lit = now.rooms.iter().filter(|r| r.people.iter().any(has_lamp));
            let others = lit.flat_map(|room| room.people.iter().filter(|who| !has_lamp(who)));
            let others = others.copied().filter(|who| !is_given(*who));
            Step::Flags(pick(others.collect(), a)?, CONTINUAL_DARK)
        }
        _ => {
            let who = who(a)?;
            match now.characters[&who].mount {
                Some(_) if b % 2 == 0 => Step::Dismount(who),
                _ => {
                    // Whoever is in the same room, as nobody can ride from afar.
                    let is = &now.characters[&who];
                    let beside = |n: &usize| *n != who && now.characters[n].room == is.room;
                    let beside = few(ours.characters.keys().copied().filter(beside).collect(), c);
                    Step::Mount(who, beside.unwrap_or_else(|| pick_other(ours, who, b)))
                }
            }
        }
    };
    // Nobody has flags of both kinds. The server forgets what was set when an item ends that gave
    // the same: tables::what_a_skill_set_stays has that.
    let is_set = |who: usize| now.characters[&who].flags != 0 && !is_given(who);
    let is_mixed = match step {
        Step::Item(ref item, Place::Worn(who, _)) => !item.effects.is_empty() && is_set(who),
        Step::Put(what, Place::Worn(who, _)) => gives(&what) && is_set(who),
        Step::Flags(who, _) => is_given(who),
        _ => false,
    };
    (!is_mixed).then_some(step)
}

/// Mostly somebody else.
fn pick_other(ours: &Ours, who: usize, n: u16) -> usize {
    let all: Vec<_> = ours.characters.keys().copied().collect();
    let other = all[usize::from(n) % all.len()];
    if other == who && !n.is_multiple_of(5) {
        all[(usize::from(n) + 1) % all.len()]
    } else {
        other
    }
}

/// What the places have nothing to do with: see [`Ours::seen`].
pub fn without_what_is_given(mut seen: Seen) -> Seen {
    for character in seen.characters.values_mut() {
        character.armor = 0;
        character.hitroll = 0;
    }
    seen
}

const OUTCOMES: [&str; 21] = [
    "refused: in itself",
    "refused: something is worn there",
    "refused: a circle",
    "refused: riding",
    "refused: ridden",
    "something three deep goes",
    "a container ends in a container",
    "a container dissolves in a container",
    "somebody goes with things in things",
    "somebody goes from the middle of a list",
    "a leader with followers goes",
    "five in a list",
    "darkness over a light",
    "a light over darkness",
    "whoever comes in loses magic",
    "somebody who is there loses magic",
    "somebody dies who wears something and carries more",
    "a mount goes from under its rider",
    "refused: the mount is in another room",
    "somebody is taken off their mount",
    "a mount is taken from under its rider",
];

/// Generated histories: after each step, every list, every pointer, every weight and count and the
/// light of every room are the same in the C++ server and in Rust.
#[test]
fn everything_is_where_it_is_in_the_server() {
    let mut server = Server::new(program());
    let histories = |g: &mut Source| {
        let rooms: u8 = g.int(0..=255);
        let mut choices: Vec<Choice> = Vec::new();
        // Enough are there from the start to be in lists and in each other.
        let kinds = [(g.int(3..=8), 0), (g.int(6..=14), 4)];
        let start = kinds.map(|(count, kind)| vec![kind; count]).concat();
        let then = (0..g.int(1..=120)).map(|_| g.int(0..=103));
        for kind in start.into_iter().chain(then.collect::<Vec<u8>>()) {
            let mut any = || g.int(0..=u16::MAX);
            choices.push((kind, any(), any(), any()));
        }
        (rooms, choices)
    };
    reaches(&OUTCOMES, 250, histories, |(rooms, choices)| {
        // Each room is always dark or not, and it is night there or not.
        let rooms: Vec<_> = (0..ROOMS_THERE)
            .map(|n| (rooms >> (2 * n) & 1 != 0, rooms >> (2 * n) & 2 != 0))
            .collect();
        let mut now = server.begin(&rooms);
        let mut ours = Ours::begin(&rooms);
        assert_eq!(ours.seen(), now);
        let mut reached = BTreeSet::new();
        for choice in choices {
            let Some(step) = meant(&ours, &now, choice) else {
                continue;
            };
            note(&mut reached, &now, &step);
            let refused = ours.step(&step);
            assert_eq!(
                refused.is_ok(),
                makes_sense(&now, &step),
                "{step}: {refused:?}"
            );
            if let Err(why) = refused {
                reached.insert(refusal(why));
                assert_eq!(ours.seen(), now, "a step that is refused changes nothing");
                continue;
            }
            let then = without_what_is_given(server.step(&step));
            assert_eq!(ours.seen(), then, "after {step}");
            for who in whose_magic_faded(&now, &then) {
                let comes = matches!(step, Step::Go(one, _) if one == who);
                reached.insert(OUTCOMES[if comes { 14 } else { 15 }]);
            }
            now = then;
        }
        for outcome in OUTCOMES {
            cover(reached.contains(outcome), outcome);
        }
    });
}

/// Who wears something that gave light or darkness before this step and gives less now.
fn whose_magic_faded(before: &Seen, now: &Seen) -> Vec<usize> {
    let less = |(n, item): (&usize, &ItemSeen)| match item.place {
        Place::Worn(who, _) => (item.effects.len() < before.items[n].effects.len()).then_some(who),
        _ => None,
    };
    let there = now.items.iter();
    let there = there.filter(|(n, _)| before.items.contains_key(n));
    there.filter_map(less).collect()
}

fn refusal(why: Refused) -> &'static str {
    match why {
        Refused::Put(CannotPut::InItself) => OUTCOMES[0],
        Refused::Put(CannotPut::SlotTaken) => OUTCOMES[1],
        Refused::Follow(CannotFollow::Circle) | Refused::Mount(CannotMount::Circle) => OUTCOMES[2],
        Refused::Mount(CannotMount::Riding) => OUTCOMES[3],
        Refused::Mount(CannotMount::Ridden) => OUTCOMES[4],
        Refused::Mount(CannotMount::Apart) => OUTCOMES[18],
        Refused::Put(CannotPut::InTheAuction) => panic!("nobody sells anything here"),
        Refused::Put(CannotPut::Gone | CannotPut::Full)
        | Refused::Follow(CannotFollow::Gone)
        | Refused::Mount(CannotMount::Gone) => panic!("all of them are there, and few came"),
        Refused::Follow(CannotFollow::Borrowed) => panic!("nobody is charmed here"),
        Refused::Pay(why) => panic!("nobody pays here: {why:?}"),
    }
}

/// What there is to a step, before it is done.
fn note(reached: &mut BTreeSet<&'static str>, now: &Seen, step: &Step) {
    let mut cover = |yes: bool, outcome: &'static str| {
        if yes {
            reached.insert(outcome);
        }
    };
    let holds = |item: &usize| !now.items[item].items.is_empty();
    let inside = |item: usize| matches!(now.items[&item].place, Place::Inside(_));
    match *step {
        Step::Put(what, _) => {
            let mut deep = now.items[&what].items.iter();
            let deep = deep.any(|i| now.items[i].items.iter().any(holds));
            cover(deep, OUTCOMES[5]);
        }
        Step::Used(what) => cover(inside(what) && holds(&what), OUTCOMES[6]),
        Step::Dissolve(what) => cover(inside(what) && holds(&what), OUTCOMES[7]),
        Step::Gone(who) => {
            let gone = &now.characters[&who];
            cover(gone.carried.iter().any(holds), OUTCOMES[8]);
            let list = gone.room.map(|room| &now.rooms[room].people[..]);
            let middle = list.is_some_and(|l| l.len() > 2 && l[0] != who && l[l.len() - 1] != who);
            cover(middle, OUTCOMES[9]);
            cover(gone.followers.len() > 1, OUTCOMES[10]);
            cover(gone.rider.is_some(), OUTCOMES[17]);
        }
        Step::Go(who, Some(room)) => {
            let is = &now.characters[&who];
            let goes = is.room != Some(room);
            cover(goes && is.mount.is_some(), OUTCOMES[19]);
            cover(goes && is.rider.is_some(), OUTCOMES[20]);
        }
        Step::Dies(who) => {
            let dead = &now.characters[&who];
            cover(
                !dead.worn.is_empty() && !dead.carried.is_empty(),
                OUTCOMES[16],
            );
        }
        _ => {}
    }
    let lights = |room: &RoomSeen| -> Vec<i64> {
        let flags = room.people.iter().map(|who| now.characters[who].flags);
        flags.filter(|flags| *flags != 0).collect()
    };
    for room in &now.rooms {
        cover(
            room.people.len() >= 5 || room.items.len() >= 5,
            OUTCOMES[11],
        );
        // A light that burns is with somebody who has no flags.
        let burns = |who: &usize| {
            let lamp = now.characters[who].worn.get(&SLOT_LIGHT);
            lamp.is_some() && now.characters[who].flags == 0
        };
        let first = room.people.iter().position(burns);
        let dark = |who: &usize| now.characters[who].flags == CONTINUAL_DARK;
        let darkness = room.people.iter().position(dark);
        if let (Some(light), Some(dark)) = (first, darkness) {
            cover(dark < light && !lights(room).is_empty(), OUTCOMES[12]);
            cover(light < dark && !room.dark, OUTCOMES[13]);
        }
    }
}

/// Against the names in structs.h.
#[test]
fn every_slot_has_the_servers_number() {
    let names = [
        "WEAR_LIGHT",
        "WEAR_FINGER_R",
        "WEAR_FINGER_L",
        "WEAR_NECK_1",
        "WEAR_NECK_2",
        "WEAR_BODY",
        "WEAR_HEAD",
        "WEAR_LEGS",
        "WEAR_FEET",
        "WEAR_HANDS",
        "WEAR_ARMS",
        "WEAR_SHIELD",
        "WEAR_ABOUT",
        "WEAR_WAISTE",
        "WEAR_WRIST_R",
        "WEAR_WRIST_L",
        "WIELD",
        "HOLD",
        "LOADED",
    ];
    let slots = [
        Slot::Light,
        Slot::RightFinger,
        Slot::LeftFinger,
        Slot::FirstNeck,
        Slot::SecondNeck,
        Slot::Body,
        Slot::Head,
        Slot::Legs,
        Slot::Feet,
        Slot::Hands,
        Slot::Arms,
        Slot::Shield,
        Slot::About,
        Slot::Waist,
        Slot::RightWrist,
        Slot::LeftWrist,
        Slot::Wielded,
        Slot::Held,
        Slot::Loaded,
    ];
    let header = std::fs::read(sources(Build::Normal).join("structs.h")).unwrap();
    let header = String::from_utf8_lossy(&header);
    let number = |name: &str| -> usize {
        let mut lines = header.lines().map(|line| line.split_whitespace());
        let mut line = lines
            .find(|line| line.clone().take(2).eq(["#define", name]))
            .unwrap_or_else(|| panic!("no {name}"));
        line.nth(2).unwrap().parse().unwrap()
    };
    for (slot, name) in slots.into_iter().zip(names) {
        assert_eq!(slot.number(), number(name), "{name}");
        assert_eq!(Slot::from_number(number(name)), Some(slot), "{name}");
    }
    assert_eq!(number("MAX_WEAR"), slots.len());
    assert_eq!(Slot::from_number(slots.len()), None);
}

/// A corpse keeps its owner by address. When it goes, all five references are back
/// where they were, also if the world has no item 21.
#[test]
fn the_names_of_a_corpse_are_given_back() {
    use game::effects::race::{ELEMENTAL, GOLEM, HEAVEN, SHERRINPIP, UNDEAD};

    let body = (
        "corpse somebody",
        "the corpse of a visitor",
        "The corpse of a visitor is lying here.",
    );
    let dust = ("dust pile", "a pile of dust", "A pile of dust is here.");
    let stone = (
        "carcass somebody",
        "the carcass of a visitor",
        "The petrified carcass of a visitor is lying here.",
    );
    let remains = (
        "remains somebody",
        "the remains of a visitor",
        "The material remains of a visitor is lying here.",
    );
    let mut server = Server::new(program());
    for present in [true, false] {
        let kind = if present { 1 } else { -1 };
        for (race, texts) in [
            (0, body),
            (SHERRINPIP, stone),
            (ELEMENTAL, remains),
            (GOLEM, remains),
            (UNDEAD, dust),
            (HEAVEN, dust),
        ] {
            server.begin(&ROOMS);
            server.step(&somebody(OTHER_ROOM));
            let thing = Item {
                weight: 3,
                kind: WORN,
                burns: 0,
                effects: vec![],
            };
            server.step(&Step::Item(thing, Place::Carried(0)));
            let owner = i32::from(texts != dust);
            let (name, short, long) = texts;
            assert_eq!(
                server.corpse_names(0, race, present),
                serde_json::json!([name, short, long, owner, kind, 1, 1, 0, 0, 0, 0, 0]),
                "race {race}, kind present {present}"
            );
        }
    }
}

/// Generated histories seldom put two things in the same slot of the same character.
#[test]
fn every_slot_has_place_for_one() {
    let mut server = Server::new(program());
    let rooms = [(false, false)];
    server.begin(&rooms);
    let mut ours = Ours::begin(&rooms);
    let mut step = |step: Step| {
        ours.step(&step).unwrap();
        let now = without_what_is_given(server.step(&step));
        assert_eq!(ours.seen(), now, "after {step}");
    };
    step(Step::Character {
        monster: true,
        room: Some(0),
    });
    for what in 0..2 * Slot::ALL.len() {
        let item = Item {
            weight: 1 + what as i64,
            kind: WORN,
            burns: 0,
            effects: Vec::new(),
        };
        let place = if what % 2 == 0 {
            Place::Worn(0, what / 2)
        } else {
            Place::Carried(0)
        };
        step(Step::Item(item, place));
    }
    for (slot, what) in (0..2 * Slot::ALL.len()).step_by(2).enumerate() {
        // The other one does not go over it, and the same one can be put on again.
        let other = Step::Put(what + 1, Place::Worn(0, slot));
        assert_eq!(
            ours.step(&other),
            Err(Refused::Put(CannotPut::SlotTaken)),
            "{slot}"
        );
        assert_eq!(ours.step(&Step::Put(what, Place::Worn(0, slot))), Ok(()));
    }
    // All that they wear goes into their corpse, slot by slot, and then what they carry.
    let all = ours.seen();
    assert_eq!(all.characters[&0].worn.len(), Slot::ALL.len());
    assert_eq!(ours.step(&Step::Dies(0)), Ok(()));
    assert_eq!(
        ours.seen(),
        without_what_is_given(server.step(&Step::Dies(0)))
    );
}
