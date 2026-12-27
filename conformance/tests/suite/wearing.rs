//! Histories of `wear`, `wield`, `grab`, `quickdraw`, `remove` and `compare`, with act.obj2.c and
//! act.obj1.c beside `game::wearing`. Where a thing goes and who may use it is proved there for every
//! input: here both servers say the same, and it is asked of all shipped things.

use std::collections::{BTreeMap, BTreeSet};

use conformance::asked::Asked;
use conformance::compile::{self, Build};
use conformance::spells::{At, Body, Does, Event, KINDS, Kinds, Person, Place, Scene, Seen, Thing};
use ephyra::Source;
use game::class::{Class, ClassSet};
use game::skills::Skill;
use game::world::code::{ItemKind, Sector};
use game::world::flags::{AffectFlags, ItemFlags, MoreAffectFlags, RoomFlags, WearFlags};
use game::world::live::Slot;
use game::world::number::ItemNumber;
use game::world::template::{Immunity, ItemTemplate};
use rules::position::Position;

use crate::feats::grown;
use crate::spells::{person, rarely, rig, somebody};
use crate::{cover, reaches};

/// All of the shipped file that can be worn somewhere, or that is a light.
fn all_kinds() -> impl Iterator<Item = &'static ItemTemplate> {
    let neither = WearFlags::TAKE.with(WearFlags::THROW);
    let kinds = Kinds::All.known().items.iter();
    kinds.filter(move |kind| {
        kind.wear.without(neither) != WearFlags::default()
            || kind.kind.known() == Some(ItemKind::Light)
    })
}

fn words_for(number: ItemNumber) -> Vec<String> {
    let kind = Kinds::All.known().items.find(number).unwrap();
    let name = String::from_utf8(kind.name.as_bytes().to_vec()).unwrap();
    name.split_whitespace().map(str::to_owned).collect()
}

fn field(people: Vec<Person>, things: Vec<Thing>) -> Scene {
    Scene {
        sector: Sector::Field,
        flags: RoomFlags::default(),
        rooms: Vec::new(),
        without: None,
        doors: Vec::new(),
        sky: 0,
        sun: 1,
        is_dark: false,
        snows: false,
        people,
        things,
        // Those of the things here do not count: they are made of all.
        kinds: Kinds::Some,
    }
}

/// A club in hand, a sword in the pack. Taking the club off may run a program.
fn a_draw(learned: u8, program: Option<Does>) -> Scene {
    let who = Person {
        is_god: true,
        abilities: [18; 5],
        knows: vec![(Skill::QuickDraw, learned)],
        ..somebody()
    };
    let club = Thing {
        program,
        ..Thing::new(At::Worn(0, Slot::Wielded), ItemNumber(3023))
    };
    let sword = Thing {
        flags: ItemFlags::default(),
        ..Thing::new(At::Carried(0), ItemNumber(3022))
    };
    field(vec![who, somebody()], vec![club, sword])
}

const DRAW: &str = "quickdraw sword";

/// Somebody with some things and an onlooker, and what they type.
fn history(g: &mut Source) -> (Scene, Vec<String>) {
    if rarely(g, 9) {
        return (a_draw(g.int(60..=100), None), vec![DRAW.to_owned()]);
    }
    let mut who = Person {
        // Some become a monster below, or go into the shape of one.
        body: Body::Player,
        follows: None,
        flees: false,
        hit_points: 1_000,
        mana: 100,
        ..person(g, &[])
    };
    // What a thing can give as well: the server takes it away with the thing, whoever else gave it, and
    // `game` does not (compat/README.md).
    who.affected = AffectFlags::default();
    who.more = MoreAffectFlags::default();
    who.immunity = Immunity::default();
    who.abilities[0] = *g.pick(&[3, 10, 18, 18]);
    if rarely(g, 4) {
        // They can carry few things.
        for level in &mut who.classes.levels.0 {
            *level = (*level).min(g.int(1..4));
        }
        who.abilities[3] = 3;
    }
    if rarely(g, 3) {
        let skill = *g.pick(&[Skill::Plate, Skill::Limb, Skill::Form]);
        who.classes.levels.0[Class::Shifter as usize] = g.int(48..=51);
        who.grown = grown(g, skill);
    }
    who.knows = vec![(Skill::QuickDraw, *g.weighted(&[(1, 0), (2, 100), (2, 60)]))];
    if rarely(g, 3) {
        let (kind, ..) = *g.pick(&KINDS);
        who = match g.bool() {
            true => who.of_kind(kind),
            false => who.in_shape_of(kind),
        };
    }
    who.position = *g.weighted(&[(20, Position::Standing), (1, Position::Sleeping)]);
    if rarely(g, 12) {
        who.affected = who.affected.with(AffectFlags::BLIND);
    }
    let onlooker = Person {
        place: Place::Here,
        ..person(g, std::slice::from_ref(&who))
    };

    let (aim, parts) = parts_for(g);
    // Another body has the strength of its kind.
    if aim != Aim::None && who.body == Body::Player {
        who.abilities[0] = 18;
        who.is_god |= g.bool();
    }
    let mut things = Vec::new();
    for part in parts {
        let fit: Vec<_> = all_kinds()
            .filter(|kind| kind.wear.has(part))
            .map(|kind| kind.number)
            .collect();
        let mut thing = Thing::new(At::Carried(0), *g.pick(&fit));
        let for_both_hands = match part == WearFlags::WIELD && aim == Aim::FullHands {
            true => 1,
            false => 12,
        };
        for (flag, one_in) in [
            (ItemFlags::NODROP, 12),
            (ItemFlags::INVISIBLE, 12),
            (ItemFlags::TWO_HANDED, for_both_hands),
            (ItemFlags::PURE_CLASS, 20),
            (ItemFlags::ANTI_MAGE, 12),
            (ItemFlags::ANTI_FIGHTER, 12),
            (ItemFlags::ANTI_SHIFTER, 12),
            // It zaps whoever is so.
            (ItemFlags::ANTI_GOOD, 6),
            (ItemFlags::ANTI_NEUTRAL, 6),
            (ItemFlags::ANTI_EVIL, 6),
        ] {
            if rarely(g, one_in) {
                thing.flags = thing.flags.with(flag);
            }
        }
        if rarely(g, 8) {
            thing.program = Some(*g.pick(&[Does::Vanish, Does::DropAll]));
        }
        things.push(thing);
    }
    let carried: Vec<ItemNumber> = things.iter().map(|thing| thing.number).collect();
    if rarely(g, 3) {
        let mut missile = Thing::new(At::Worn(0, Slot::Loaded), carried[0]);
        if g.bool() {
            missile.flags = ItemFlags::NODROP;
        }
        things.push(missile);
    }
    // Whoever has an aim puts on one thing after the other first.
    let first = match aim {
        Aim::None => &[][..],
        Aim::OnePart | Aim::FullHands | Aim::Quick => &carried,
    };
    let first = first.iter().enumerate().map(|(nth, thing)| match aim {
        Aim::Quick if nth > 0 => format!("quickdraw {}", g.pick(&words_for(*thing))),
        _ => puts_on(g, *thing),
    });
    let mut lines: Vec<String> = first.collect();
    if aim != Aim::None && g.bool() {
        let words = words_for(*g.pick(&carried));
        lines.push(format!("remove {}", g.pick(&words)));
    }
    let more = (0..g.int(1..12 - lines.len())).map(|_| line(g, &carried));
    lines.extend(more.collect::<Vec<_>>());
    let first = &words_for(carried[0])[0];
    lines.push(if lines.len().is_multiple_of(2) {
        format!("compare {first}")
    } else {
        format!("compare {first} {}", words_for(carried[1])[0])
    });
    let mut scene = field(vec![who, onlooker], things);
    scene.is_dark = rarely(g, 5);
    (scene, lines)
}

/// What somebody wants with all that they have.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Aim {
    None,
    /// To have too much on one part of the body.
    OnePart,
    /// To have something in each hand.
    FullHands,
    /// To draw one weapon after the other.
    Quick,
}

/// Which parts the things are for that somebody has.
fn parts_for(g: &mut Source) -> (Aim, Vec<WearFlags>) {
    let all = (1..=16).map(|bit| WearFlags(1 << bit));
    let all: Vec<WearFlags> = all.filter(|part| *part != WearFlags::THROW).collect();
    let mut in_hand = [
        WearFlags::WIELD,
        WearFlags::HOLD,
        WearFlags::WEAR_SHIELD,
        WearFlags::WEAR_LIGHT,
    ];
    // Here are places for two.
    let doubles = [
        WearFlags::WEAR_FINGER,
        WearFlags::WEAR_NECK,
        WearFlags::WEAR_WRIST,
    ];
    match g.weighted(&[
        (4, Aim::None),
        (3, Aim::OnePart),
        (2, Aim::FullHands),
        (2, Aim::Quick),
    ]) {
        Aim::None => {
            // Half of what they have is for the hands.
            let part = |g: &mut Source| match g.bool() {
                true => *g.pick(&in_hand),
                false => *g.pick(&all),
            };
            (Aim::None, (0..g.int(2..12)).map(|_| part(g)).collect())
        }
        Aim::OnePart => {
            let part = match rarely(g, 3) {
                true => *g.pick(&doubles),
                false => *g.pick(&all),
            };
            (Aim::OnePart, vec![part; g.int(3..6)])
        }
        Aim::FullHands => {
            for last in (1..in_hand.len()).rev() {
                in_hand.swap(last, g.int(0..=last));
            }
            (Aim::FullHands, in_hand.to_vec())
        }
        Aim::Quick => (Aim::Quick, vec![WearFlags::WIELD; g.int(2..4)]),
    }
}

/// The command for this thing, by one of its names.
fn puts_on(g: &mut Source, thing: ItemNumber) -> String {
    let wear = Kinds::All.known().items.find(thing).unwrap().wear;
    let command = match () {
        () if wear.has(WearFlags::WIELD) => "wield",
        () if wear.has(WearFlags::HOLD) => "grab",
        () => "wear",
    };
    format!("{command} {}", g.pick(&words_for(thing)))
}

fn line(g: &mut Source, things: &[ItemNumber]) -> String {
    let words = words_for(*g.pick(things));
    let name = match g.weighted(&[(20, 0), (1, 1), (1, 2)]) {
        0 => g.pick(&words).clone(),
        1 => format!("2.{}", g.pick(&words)),
        _ => "xyzzy".to_owned(),
    };
    let place = |g: &mut Source| g.int(0..21);
    match g.weighted(&[
        (6, 0),
        (4, 1),
        (2, 2),
        (4, 3),
        (4, 4),
        (3, 5),
        (3, 6),
        (1, 7),
        (4, 8),
    ]) {
        0 => format!("wear {name}"),
        1 => {
            let parts = [
                "light", "finger", "neck", "body", "head", "legs", "feet", "hands", "arms",
                "shield", "about", "waist", "wrist", "wield", "hold", "w", "ha", "on the l",
                "nose",
            ];
            format!("wear {name} {}", g.pick(&parts))
        }
        2 => "wear all".to_owned(),
        3 => format!("wield {name}"),
        4 => format!("{} {name}", g.pick(&["grab", "hold"])),
        5 => format!("remove {name}"),
        6 => match g.int(0..5) {
            0 => "remove all".to_owned(),
            1 => format!("remove {}", place(g)),
            2 => format!("remove {},{}", place(g), place(g)),
            3 => format!("remove {}.{name}", place(g)),
            _ => format!(
                "remove {}{}",
                place(g),
                g.pick(&["x", ",x", ",", ",,3", ",4294967297"])
            ),
        },
        8 => format!("quickdraw {name}"),
        _ => (*g.pick(&["wear", "wield", "grab", "quickdraw", "remove", "remove ,5"])).to_owned(),
    }
}

/// Each part of the body by its word, what fits there, and how many places it has.
const PARTS: [(&str, WearFlags, usize); 15] = [
    ("light", WearFlags::WEAR_LIGHT, 1),
    ("finger", WearFlags::WEAR_FINGER, 2),
    ("neck", WearFlags::WEAR_NECK, 2),
    ("body", WearFlags::WEAR_BODY, 1),
    ("head", WearFlags::WEAR_HEAD, 1),
    ("legs", WearFlags::WEAR_LEGS, 1),
    ("feet", WearFlags::WEAR_FEET, 1),
    ("hands", WearFlags::WEAR_HANDS, 1),
    ("arms", WearFlags::WEAR_ARMS, 1),
    ("shield", WearFlags::WEAR_SHIELD, 1),
    ("about", WearFlags::WEAR_ABOUT, 1),
    ("waist", WearFlags::WEAR_WAISTE, 1),
    ("wrist", WearFlags::WEAR_WRIST, 2),
    ("wield", WearFlags::WIELD, 1),
    ("hold", WearFlags::HOLD, 1),
];

/// What seldom comes about in a [`history`]. For each part of the body somebody fills it, and then puts on
/// one thing too many and one that is not for it. Four have something in hand that they cannot have
/// there, or cannot let go of. And one carries too much to take off all that they wear.
fn seldom() -> Vec<(Scene, Vec<String>)> {
    let strong = || Person {
        is_god: true,
        abilities: [18; 5],
        ..somebody()
    };
    let lightest = |is_right: &dyn Fn(&ItemTemplate) -> bool| {
        let right = all_kinds().filter(|kind| is_right(kind));
        right.min_by_key(|kind| (kind.weight, kind.number)).unwrap()
    };
    let name = |kind: &ItemTemplate| words_for(kind.number).swap_remove(0);
    // Neither has a name that finds the other.
    let differ = |one: &ItemTemplate, other: &ItemTemplate| {
        let finds = |one, other: &ItemTemplate| {
            let name = name(one);
            words_for(other.number)
                .iter()
                .any(|word| word.starts_with(&name))
        };
        !finds(one, other) && !finds(other, one)
    };
    let carried = |kind: &ItemTemplate, flags| Thing {
        flags,
        ..Thing::new(At::Carried(0), kind.number)
    };
    let plain = ItemFlags::default();
    let mut all = Vec::new();
    for (word, part, places) in PARTS {
        // A weapon can be held.
        let fits = |kind: &ItemTemplate| {
            kind.wear.has(part) || part == WearFlags::HOLD && kind.wear.has(WearFlags::WIELD)
        };
        let right = lightest(&|kind| kind.wear.has(part));
        let wrong = lightest(&|kind| !fits(kind) && differ(kind, right));
        let mut things = vec![carried(right, plain); places + 1];
        things.push(carried(wrong, plain));
        let mut lines = vec![format!("wear {} {word}", name(right)); places + 1];
        lines.extend([
            format!("wear {} {word}", name(wrong)),
            format!("wear {} nose", name(right)),
            "wear".to_owned(),
            "remove".to_owned(),
        ]);
        // Somebody looks on, and reads what others read of it.
        all.push((field(vec![strong(), somebody()], things), lines));
    }
    let weapon = lightest(&|kind| kind.wear.has(WearFlags::WIELD));
    let wields = format!("wield {}", name(weapon));
    let is_worn = |slot, kind: &ItemTemplate, flags| Thing {
        flags,
        ..Thing::new(At::Worn(0, slot), kind.number)
    };
    let missile = is_worn(Slot::Loaded, weapon, ItemFlags::NODROP);
    all.push((
        field(vec![strong()], vec![carried(weapon, plain), missile]),
        vec![wields.clone(), format!("remove {}", name(weapon))],
    ));
    let mut monk = strong();
    monk.classes.set = ClassSet::of(Class::Monk);
    monk.classes.levels.0[Class::Monk as usize] = 10;
    all.push((
        field(vec![monk], vec![carried(weapon, plain)]),
        vec![wields.clone()],
    ));
    let held = lightest(&|kind| {
        let is_a_light = kind.kind.known() == Some(ItemKind::Light);
        kind.wear.has(WearFlags::HOLD) && !is_a_light && differ(kind, weapon)
    });
    let things = [carried(weapon, ItemFlags::TWO_HANDED), carried(held, plain)];
    all.push((
        field(vec![strong()], things.to_vec()),
        vec![wields, format!("grab {}", name(held))],
    ));
    let worn = |slot, part, flags| is_worn(slot, lightest(&|kind| kind.wear.has(part)), flags);
    all.push((
        field(
            vec![strong()],
            vec![
                worn(Slot::Light, WearFlags::WEAR_LIGHT, plain),
                worn(Slot::Shield, WearFlags::WEAR_SHIELD, plain),
                worn(Slot::Wielded, WearFlags::WIELD, ItemFlags::TWO_HANDED),
                carried(held, plain),
            ],
        ),
        vec![format!("grab {}", name(held))],
    ));
    // With so little dexterity six are the most, and five are left: one comes off, and the other does not.
    let mut clumsy = strong();
    clumsy.abilities[3] = 3;
    let ring = lightest(&|kind| kind.wear.has(WearFlags::WEAR_FINGER));
    let wears = format!("wear {} finger", name(ring));
    let removes = format!("remove {}", name(ring));
    all.push((
        field(vec![clumsy], vec![carried(ring, plain); 7]),
        vec![wears.clone(), wears, removes.clone(), removes],
    ));
    let item = |at, number, values| Thing {
        flags: ItemFlags::default(),
        values,
        ..Thing::new(at, ItemNumber(number))
    };
    let carried = At::Carried(0);
    let sword = item(carried, 3022, [0, i32::MAX, 1, 11]);
    let dagger = item(carried, 3020, [0, 1, 4, 7]);
    let things = vec![
        sword,
        dagger,
        item(carried, 3021, [0, 2, 3, 8]),
        item(carried, 3030, [0, 0, 24, 0]),
        item(carried, 3040, [7, 7, 0, 0]),
        item(carried, 3042, [5, 5, 0, 0]),
        item(At::Worn(0, Slot::Wielded), 3023, [0, 1, 3, 0]),
        item(At::Worn(0, Slot::Body), 3041, [0; 4]),
    ];
    let lines = [
        "compare",
        "compare missing",
        "compare long missing",
        "compare dagger dagger",
        "compare dagger the small",
        "compare dagger long",
        "compare long dagger",
        "compare the breast shield",
        "compare breast torch",
        "compare breast",
        "compare shield",
        "compare long",
        "compare torch",
        "compare sword 2.sword",
    ];
    all.push((
        field(vec![strong(), somebody()], things),
        lines.map(str::to_owned).into(),
    ));
    all
}

/// What the commands say, from their own source: each piece between the names.
fn texts() -> BTreeSet<String> {
    let lines = compile::lines(Build::Normal);
    let mut texts = BTreeSet::new();
    let mut part = None;
    for (file, line) in &lines {
        if (file == "act.obj2.c" && line.starts_with("void perform_wear"))
            || (file == "act.obj1.c" && line.starts_with("void do_compare"))
        {
            part = Some(file);
        }
        if part != Some(file) {
            continue;
        }
        for literal in line.split('"').skip(1).step_by(2) {
            let text = literal.replace("\\n", "").replace("\\r", "");
            // A name stands for `%s`, `$p` and the like.
            let mut pieces = text.split(['%', '$']).enumerate();
            let pieces = pieces
                .by_ref()
                .map(|(place, piece)| if place == 0 { piece } else { &piece[1..] });
            let longest = pieces.max_by_key(|piece| piece.len()).unwrap_or_default();
            if longest.trim().contains(' ') {
                texts.insert(longest.to_owned());
            }
        }
    }
    texts
}

/// Each line of a history comes to the same in both servers: who reads what, where each thing is, and
/// how everybody is. Everything that the commands can say is read by somebody.
///
/// A thousand histories are enough for what one line leaves to the next. Where a thing goes is proved for
/// every thing and everybody (`game::wearing::proofs`), and the test below asks it of each shipped thing.
#[test]
fn both_servers_dress_everybody_alike() {
    /// Nothing leads there: a number that no part has, a rule that is a comment only, and two that
    /// would need a fifth thing in hand: see `four_hands_are_enough_for_every_place`.
    const NEVER: [&str; 4] = [
        "Unknown type called in wear.",
        "You can't hold any more items in your hands.",
        "You can't remove that when fighting!",
        "You cannot hold any more items in your hands.",
    ];
    let outcomes = [
        "worn",
        "taken off",
        "quick",
        "too slow",
        "zapped",
        "a program ends it",
        "a program takes the others",
        "a monster",
        "a shape",
        "in the dark",
    ];
    let mut server = rig();
    let mut read: BTreeMap<String, u32> = texts().into_iter().map(|text| (text, 0)).collect();
    assert!(read.len() > 60, "{read:#?}");
    let mut alike = |scene: &Scene, lines: &[String], seed| {
        let theirs = scene.server_reads_all(&mut server, lines, seed);
        for seen in &theirs {
            for event in &seen.events {
                if let Event::Reads { text, .. } = event {
                    for (piece, times) in &mut read {
                        *times += u32::from(text.contains(piece.as_str()));
                    }
                }
            }
        }
        for ((ours, theirs), line) in scene
            .ours_reads_all(lines, seed)
            .iter()
            .zip(&theirs)
            .zip(lines)
        {
            assert_eq!(ours, theirs, "{line}");
        }
        theirs
    };
    for (scene, lines) in seldom() {
        alike(&scene, &lines, 0);
    }
    // Both servers must finish each of these three ways, on every run. At
    // dexterity 18, a skill of 120 beats even 101, and zero always fumbles.
    let carried = [-1, 0];
    for (skill, sword) in [(0, carried), (120, [Slot::Wielded.number() as i64, 0])] {
        let seen = alike(&a_draw(skill, None), &[DRAW.to_owned()], 0);
        assert_eq!(seen[0].things[0].at, carried, "the club");
        assert_eq!(seen[0].things[1].at, sword, "the sword");
    }
    let taken = alike(&a_draw(120, Some(Does::DropAll)), &[DRAW.to_owned()], 0);
    assert_eq!(taken[0].things.len(), 2);
    assert!(
        taken[0].things.iter().all(|thing| thing.at[0] == -2),
        "both weapons lie on the floor"
    );
    let inputs = |g: &mut Source| (history(g), g.int(0..u64::MAX));
    reaches(&outcomes, 1_000, inputs, |((scene, lines), seed)| {
        for seen in &alike(&scene, &lines, seed) {
            notes(&scene, seen);
        }
    });
    // EPHYRA_REPLAY repeats one history.
    if !Asked::EphyraReplay.is_set() {
        let rarest = read.iter().filter(|(_, times)| **times < 40);
        eprintln!("read by few: {:#?}", rarest.collect::<Vec<_>>());
        let left = read.iter().filter(|(_, times)| **times == 0);
        let left: Vec<&str> = left.map(|(piece, _)| piece.as_str()).collect();
        assert_eq!(left, NEVER, "nobody has read these");
    }
}

fn notes(scene: &Scene, seen: &Seen) {
    let who = &scene.people[0];
    let (mut is_worn, mut is_on) = (false, [false; 2]);
    for event in &seen.events {
        match event {
            Event::Handled { thing, how, .. } => {
                use game::program::Handled;
                let is_off = match how {
                    Handled::Worn => false,
                    Handled::Removed => true,
                    _ => unreachable!("only wearing and removing here"),
                };
                is_worn = true;
                is_on[usize::from(is_off)] = true;
                cover(!is_off, "worn");
                cover(is_off, "taken off");
                let program = scene.things[usize::try_from(*thing).unwrap()].program;
                cover(program == Some(Does::Vanish), "a program ends it");
                cover(program == Some(Does::DropAll), "a program takes the others");
            }
            Event::Reads { text, .. } => {
                cover(text.contains("You are zapped by"), "zapped");
                cover(text.contains("something"), "in the dark");
                cover(text.contains("fumble the attempt"), "too slow");
            }
            _ => {}
        }
    }
    // No other line takes one thing off and puts another one on.
    cover(is_on == [true; 2], "quick");
    cover(is_worn && who.is_monster(), "a monster");
    cover(is_worn && who.is_shape(), "a shape");
}

/// Everything that can be worn goes by its name where `wear all` puts it. Thirteen things are for the
/// place of lights and for another one, and are no lights: by name they go to the other one.
#[test]
fn everything_goes_by_its_name_where_wear_all_puts_it() {
    const DIFFER: [i32; 13] = [
        19, 2547, 3551, 6707, 6713, 6731, 6750, 6754, 6761, 6762, 6778, 7800, 12808,
    ];
    let mut server = rig();
    let mut differ = Vec::new();
    let mut worn = 0;
    for ItemTemplate { number, .. } in all_kinds() {
        let [by_name, with_all] = [words_for(*number)[0].as_str(), "all"].map(|what| {
            let who = Person {
                is_god: true,
                abilities: [18; 5],
                ..somebody()
            };
            let scene = field(vec![who], vec![Thing::new(At::Carried(0), *number)]);
            let lines = [format!("wear {what}")];
            let theirs = scene.server_reads_all(&mut server, &lines, 0);
            assert_eq!(
                scene.ours_reads_all(&lines, 0),
                theirs,
                "{lines:?} {number:?}"
            );
            theirs[0].things[0].at[0]
        });
        worn += u32::from(by_name >= 0);
        if by_name != with_all {
            differ.push(number.0);
        }
    }
    assert_eq!(differ, DIFFER);
    assert!(worn > 1_500, "only {worn} can be worn at all");
}
