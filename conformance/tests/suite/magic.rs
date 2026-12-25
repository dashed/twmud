//! What players type to let a spell out: `cast` and `sing`, and `quaff`, `recite` and `use` for what
//! is in a potion, a scroll, a wand or a staff. The whole way in both servers, from the line to what
//! the spell has done. `casting.rs` has all that somebody can read when they cast, and `spells.rs`
//! all that the spells do.

use std::ops::Range;

use conformance::spells::{At, Body, Event, Kinds, Person, Place, Scene, Seen, Thing};
use ephyra::Source;
use game::class::{Class, Classes, Levels};
use game::skills::{NOBODY, Skill, Targets};
use game::slot::Slot;
use game::spells::working::{self, Doing};
use game::world::code::ItemKind;
use game::world::flags::{AffectFlags, ItemFlags, RoomFlags};
use game::world::number::ItemNumber;
use game::world::template::{Effect as Property, ItemTemplate, MOST_EFFECTS};
use rules::position::Position;

use crate::spells::{rarely, rig};
use crate::{cover, feats, reaches, spells};

/// Those that both servers can do.
// TODO(#20): when all spells are here, these are all.
fn is_here(spell: Skill) -> bool {
    spell.terms().is_cast && working::doing(spell).is_some()
}

fn those(is_one: impl Fn(&Skill) -> bool) -> Vec<Skill> {
    let all = Skill::ALL.iter().copied();
    all.filter(|spell| is_here(*spell) && is_one(spell))
        .collect()
}

/// Who is around, the first of them somebody who could use the spell, and what there is.
fn around(g: &mut Source, spell: Skill) -> Scene {
    let (mut scene, _) = spells::scene(g, &[spell]);
    let user = feats::user(g, spell);
    let one = &mut scene.people[0];
    // The end of a fight ends a rage as well, which belongs to the fight.
    let affected = user.affected.without(AffectFlags::BERSERK);
    // What its kind can have is in the file.
    let most = match user.body {
        Body::Player | Body::Monster => one.most,
        _ => user.most,
    };
    *one = Person {
        affected,
        rides: one.rides,
        fights: one.fights,
        hit_points: one.hit_points.max(1),
        most,
        under: one.under.clone(),
        flees: one.flees,
        ..user
    };
    if one.position != Position::Standing && (one.rides.is_some() || one.fights.is_some()) {
        one.position = Position::Standing;
    }
    // Only monsters have a last wish.
    for person in &mut scene.people[1..] {
        person.avenged = person.is_monster() && rarely(g, 4);
    }
    for (flag, one_in) in [
        (RoomFlags::PEACEFUL, 8),
        (RoomFlags::NO_MAGIC, 8),
        (RoomFlags::SILENCE, 25),
    ] {
        if rarely(g, one_in) {
            scene.flags = scene.flags.with(flag);
        }
    }
    scene
}

/// Somebody or something that they could mean, or nothing.
fn target(g: &mut Source, scene: &Scene) -> String {
    let things = scene.things.iter();
    let named = things.filter_map(|thing| name(g, Kinds::Some, thing.number));
    let named: Vec<String> = named.collect();
    let person = format!("person{}", g.int(0..scene.people.len()));
    match g.weighted(&[(3, 0), (5, 1), (2, 2), (4, 3), (1, 4)]) {
        0 => String::new(),
        2 => "self".to_owned(),
        3 if !named.is_empty() => g.pick(&named).clone(),
        4 => "nobody".to_owned(),
        _ => person,
    }
}

/// One of the words that mean things of this kind.
fn name(g: &mut Source, kinds: Kinds, number: ItemNumber) -> Option<String> {
    let kind = kinds.known().items.find(number)?;
    let words = String::from_utf8(kind.name.as_bytes().to_vec()).unwrap();
    let words: Vec<&str> = words.split_whitespace().collect();
    Some((*g.pick(&words)).to_owned())
}

/// Whatever is there lies on the floor. It stays in the list, as others are inside of it by its place
/// there.
fn puts_down(scene: &mut Scene, at: At) {
    for thing in &mut scene.things {
        if thing.at == at {
            thing.at = At::OnTheFloor(Place::Here);
        }
    }
}

/// `APPLY_BOOK_SPELL` in structs.h.
const PAGE: i8 = 51;

/// A monster that nearly any blow ends, and whose last wish takes along whoever gives it.
fn a_last_wish(g: &mut Source, people: &mut [Person]) -> usize {
    let whose = g.int(1..people.len());
    for person in &mut *people {
        person.follows = person.follows.filter(|leader| *leader != whose);
        person.rides = person.rides.filter(|mount| *mount != whose);
    }
    let one = &mut people[whose];
    *one = Person {
        place: Place::Here,
        body: Body::Monster,
        // As no monster has a class.
        classes: Classes {
            levels: Levels::one(Class::Warrior, one.level()),
            ..Classes::default()
        },
        hit_points: 1,
        flees: false,
        avenged: true,
        gold: 0,
        follows: None,
        rides: None,
        ..one.clone()
    };
    whose
}

/// Somebody types `cast` or `sing`.
fn a_cast(g: &mut Source) -> (Scene, String, u64) {
    let is_song = rarely(g, 5);
    let is_last = !is_song && rarely(g, 5);
    let is_for_bards = |spell: &Skill| spell.terms().levels.of(Class::Bard) < NOBODY;
    let harms = |spell: &Skill| matches!(working::doing(*spell), Some(Doing::Harms(_)));
    let all = those(|spell| is_song == is_for_bards(spell) && (!is_last || harms(spell)));
    let spell = *g.pick(&all);
    let mut scene = around(g, spell);
    let whom = (is_last && scene.people.len() > 1).then(|| a_last_wish(g, &mut scene.people));
    if !is_song && rarely(g, 3) {
        let kinds = Kinds::Some.known().items.iter();
        let books = kinds.filter(|kind| kind.kind == ItemKind::SpellBook.into());
        let books: Vec<ItemNumber> = books.map(|kind| kind.number).collect();
        let at = At::Worn(0, Slot::Held);
        puts_down(&mut scene, at);
        let mut book = Thing::new(at, *g.pick(&books));
        let place = g.int(0..5);
        let effects = &mut book.effects;
        effects[place] = Property {
            on: PAGE.into(),
            by: spell.number().into(),
        };
        let other = Skill::ALL[g.int(0..Skill::ALL.len())];
        effects[g.int(0..MOST_EFFECTS)] = Property {
            on: PAGE.into(),
            by: other.number().into(),
        };
        book.values = [(); 4].map(|()| *g.weighted(&[(3, 1), (1, 0), (2, 2), (1, 999), (2, 1000)]));
        scene.things.push(book);
    }
    // Somebody who may do all: of the others nearly all are refused for something else before it counts
    // that they have too little mana, or no hand free.
    let is_able = !is_last && rarely(g, 8) && matches!(scene.people[0].body, Body::Player);
    let has_mana = is_able && rarely(g, 3);
    if has_mana || rarely(g, 12) {
        for slot in [Slot::Wielded, Slot::Held] {
            puts_down(&mut scene, At::Worn(0, slot));
            let sword = Thing::new(At::Worn(0, slot), ItemNumber(3022));
            scene.things.push(sword);
        }
    }
    let terms = spell.terms();
    let class = Class::ALL.into_iter();
    let class = class.min_by_key(|class| terms.levels.of(*class));
    if is_able && let Some(class) = class {
        let caster = &mut scene.people[0];
        caster.classes = Classes::default();
        caster.is_also(class, 50);
        caster.position = Position::Standing;
        caster.affected = AffectFlags::default();
        caster.mana = match has_mana {
            true => 200,
            false => i16::try_from(terms.mana).unwrap() - 1,
        };
        scene.flags = RoomFlags::default();
    }
    let command = if is_song { "sing" } else { "cast" };
    let target = whom.map_or_else(|| target(g, &scene), |whom| format!("person{whom}"));
    let line = format!("{command} '{}' {target}", spell.terms().name);
    (scene, line, g.int(0..u64::MAX))
}

/// Of which kind something is that lets a spell out, and the command for it.
const MAGIC: [(ItemKind, &str); 4] = [
    (ItemKind::Potion, "quaff"),
    (ItemKind::Scroll, "recite"),
    (ItemKind::Wand, "use"),
    (ItemKind::Staff, "use"),
];

/// Where a thing of this kind has the numbers of its spells.
fn spells_in(kind: ItemKind) -> Range<usize> {
    match kind {
        ItemKind::Potion | ItemKind::Scroll => 1..4,
        ItemKind::Wand | ItemKind::Staff => 3..4,
        _ => 0..0,
    }
}

/// The number of a spell as a thing has it: mostly this one, and sometimes none, or a number that is
/// no spell.
fn number(g: &mut Source, spell: Skill, others: &[Skill]) -> i32 {
    match g.weighted(&[(12, 0), (3, 1), (4, 2)]) {
        0 => spell.number().into(),
        1 => g.pick(others).number().into(),
        _ => *g.pick(&[142, 100_000, i32::from(Skill::Bash.number())]),
    }
}

/// The server makes a thing out of the words that such a spell is for, and has no name to say for a
/// wand that is pointed at it. Nothing that there is has such a spell at all.
fn asks_for_words(spell: Skill) -> bool {
    spell.terms().targets.has(Targets::NAME)
}

/// Somebody uses a potion, a scroll, a wand or a staff, in whatever way they have it.
fn a_use(g: &mut Source) -> (Scene, String, u64) {
    let (kind, command) = *g.pick(&MAGIC);
    let all = those(|spell| kind != ItemKind::Wand || !asks_for_words(*spell));
    let spell = *g.pick(&all);
    let mut scene = around(g, spell);
    if rarely(g, 4) {
        scene.flags = scene.flags.with(RoomFlags::PEACEFUL);
    }
    if kind == ItemKind::Scroll && rarely(g, 10) {
        scene.flags = scene.flags.with(RoomFlags::SILENCE);
    }
    if kind == ItemKind::Scroll && rarely(g, 4) {
        // Who cannot read them.
        scene.people[0].classes = Classes::default();
        scene.people[0].is_also(Class::Thief, 50);
    }
    let all_kinds = &Kinds::Some.known().items;
    for other in &mut scene.things {
        // TODO(#20): with a spell that is not here yet, they have none.
        let kind = all_kinds
            .find(other.number)
            .and_then(|one| one.kind.known());
        for number in &mut other.values[kind.map_or(0..0, spells_in)] {
            if Skill::from_number(*number).is_some_and(|spell| !is_here(spell)) {
                *number = 0;
            }
        }
    }
    let kinds = all_kinds.iter();
    let kinds: Vec<&ItemTemplate> = kinds.filter(|one| one.kind == kind.into()).collect();
    let is_held = matches!(kind, ItemKind::Wand | ItemKind::Staff) || rarely(g, 2);
    let at = match is_held && !rarely(g, 12) {
        true => At::Worn(0, Slot::Held),
        false => At::Carried(0),
    };
    // What was carried before it would be found first, by the same word.
    puts_down(&mut scene, at);
    let mut thing = Thing::new(at, g.pick(&kinds).number);
    let level = *g.weighted(&[(4, 20), (2, 50), (1, 0), (1, -3), (1, 255), (1, 300)]);
    thing.values = match kind {
        ItemKind::Potion | ItemKind::Scroll => {
            let mut more = || match g.weighted(&[(3, 0), (1, 1), (2, 2)]) {
                0 => -1,
                1 => 0,
                _ => number(g, spell, &all),
            };
            let (second, third) = (more(), more());
            [level, number(g, spell, &all), second, third]
        }
        _ => {
            let charges = *g.weighted(&[(8, 3), (1, 1), (2, 0), (1, -1)]);
            [level, 9, charges, number(g, spell, &all)]
        }
    };
    if rarely(g, 2) {
        thing.flags = thing.flags.with(ItemFlags::MAGIC);
    }
    let word = match rarely(g, 15) {
        true => "something".to_owned(),
        false => name(g, Kinds::Some, thing.number).unwrap(),
    };
    scene.things.push(thing);
    // Whoever is ridden cannot use what they hold.
    let is_free = scene.people[0].rides.is_none();
    let rides = |one: &Person| one.rides.is_some() || one.place != Place::Here;
    if rarely(g, 10) && is_free && scene.people.len() > 1 && !rides(&scene.people[1]) {
        for person in &mut scene.people {
            person.rides = person.rides.filter(|mount| *mount > 1);
        }
        scene.people[1].rides = Some(0);
        for person in &mut scene.people[..2] {
            person.hit_points = 100_000;
            person.flees = false;
        }
    }
    // Their hand is not steady in a fight. What a kind of monster has is in the file.
    let is_player = matches!(scene.people[0].body, Body::Player);
    if kind == ItemKind::Potion && is_player && rarely(g, 2) {
        scene.people[0].abilities[3] = 3;
    }
    // Four in five of those who try to drink something else are refused for another reason.
    let command = match rarely(g, 3) {
        true => *g.weighted(&[(5, "quaff"), (3, "recite"), (4, "use")]),
        false => command,
    };
    let target = match rarely(g, 8) {
        true => String::new(),
        false => target(g, &scene),
    };
    let line = match kind {
        // All that is typed is the name of a potion.
        ItemKind::Potion => format!("{command} {word}"),
        _ => format!("{command} {word} {target}"),
    };
    (scene, line, g.int(0..u64::MAX))
}

/// Everybody goes the same way in both servers, and each of these texts is read by somebody.
fn agree(
    cases: u64,
    texts: &'static [(&'static str, &'static str)],
    others: &'static [&'static str],
    lines: fn(&mut Source) -> (Scene, String, u64),
    came: fn(&Scene, &Seen) -> Vec<&'static str>,
) {
    let mut server = rig();
    let outcomes = texts.iter().map(|(outcome, _)| *outcome);
    let outcomes: Vec<&str> = outcomes.chain(others.iter().copied()).collect();
    let scenes = move |g: &mut Source| {
        let (mut scene, line, seed) = lines(g);
        // The server forgets that somebody has a flag of their own when an effect ends that gave it as
        // well. `game` does not (compat/README.md).
        for person in &mut scene.people {
            for (_, _, given) in &person.under {
                let flags = AffectFlags(given.flags.cast_unsigned());
                person.affected = person.affected.without(flags);
            }
        }
        (scene, line, seed)
    };
    reaches(&outcomes, cases, scenes, |(scene, line, seed)| {
        let (theirs, _) = scene.server_reads(&mut server, &line, seed);
        for (outcome, text) in texts {
            let is_read = |event: &Event| match event {
                Event::Reads { text: read, .. } | Event::Logged(read) => read.contains(text),
                _ => false,
            };
            cover(theirs.events.iter().any(is_read), *outcome);
        }
        for outcome in came(&scene, &theirs) {
            cover(true, outcome);
        }
        scene.enter(&mut server);
        let ours = scene.ours_reads(&line, seed);
        assert_eq!(ours, theirs, "{line}");
    });
}

/// From the line to the spell: what the caster is, holds and knows is looked up in the world, the
/// spell does what it does, and they pay for it, use up a page or learn from it.
#[test]
fn a_typed_spell_goes_as_in_the_server() {
    let texts = &[
        ("cast", "Ok."),
        ("lost", "You lost your concentration"),
        ("faded", "The magic fades away"),
        ("too quiet", "silence"),
        ("no peace", "banned here"),
        ("no mana", "enough energy"),
        ("not learned", "Sorry, you can't do that"),
        ("a page goes blank", "The page goes blank"),
        ("hands full", "Cast without a hand free"),
        ("heard by name", "utters the words, '"),
        ("nobody", "Nobody here by that name"),
    ];
    let others = &["pays", "a page is read", "waits", "a program", "dies of it"];
    agree(6_000, texts, others, a_cast, |scene, seen| {
        let (before, after) = (&scene.people[0], &seen.people[0]);
        let is_book = |thing: &&Thing| thing.at == At::Worn(0, Slot::Held);
        let book = scene.things.iter().rfind(is_book);
        let uses = |values: &[i64]| values.to_vec();
        let had = book.map(|book| uses(&book.values.map(i64::from)));
        let has = (seen.things.iter()).find(|thing| thing.at == [Slot::Held.number() as i64, 0]);
        [
            ("pays", after.mana < before.mana.into()),
            (
                "a page is read",
                had.zip(has).is_some_and(|(had, has)| had != has.values),
            ),
            ("waits", after.waits > 0),
            ("dies of it", after.room.is_none()),
            (
                "a program",
                (seen.events.iter()).any(|event| matches!(event, Event::Noticed { .. })),
            ),
        ]
        .into_iter()
        .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
        .collect()
    });
}

/// A spell teaches once in a hundred times or less, so this is one line again and again. The seeds
/// are always the same.
#[test]
fn whoever_casts_learns_as_in_the_server() {
    let mut server = rig();
    let mut scene = spells::in_a_field(vec![spells::somebody(), spells::somebody()]);
    let caster = &mut scene.people[0];
    caster.is_also(Class::Mage, 60);
    scene.people[1].body = Body::Monster;
    let caster = &mut scene.people[0];
    caster.knows = vec![(Skill::Fireball, 50)];
    let improves = |seed: &u64| {
        let line = "cast 'fireball' person1";
        let (theirs, _) = scene.server_reads(&mut server, line, *seed);
        scene.enter(&mut server);
        assert_eq!(scene.ours_reads(line, *seed), theirs, "{seed}");
        let learned = theirs
            .known
            .iter()
            .any(|[who, _, now]| *who == 0 && *now > 50);
        let is_told = |event: &Event| matches!(event, Event::Reads { who: 0, text } if text.contains("You have improved in"));
        assert_eq!(learned, theirs.events.iter().any(is_told), "{seed}");
        learned
    };
    let improved = (0..2_000).filter(improves).count();
    println!("{improved} times");
    assert!(improved > 0);
}

/// Potions, scrolls, wands and staves: who has them, whom they are for, what they are worth, and what
/// is left of them.
#[test]
fn magic_comes_out_of_things_as_in_the_server() {
    let texts = &[
        ("not there", "You do not have that item"),
        ("not held", "You do not hold that item"),
        ("no potion", "You can only quaff potions"),
        ("no scroll", "Recite is normally used for scrolls"),
        ("no stick", "Use is normally only for"),
        ("drunk", "You quaff"),
        ("smashed", "*SMASH*"),
        ("read", "You recite"),
        ("not understood", "You can't understand this"),
        ("too quiet", "way to quiet"),
        ("tapped", "You tap"),
        ("pointed", "You point"),
        ("an empty staff", "The staff seems powerless"),
        ("an empty wand", "The wand seems powerless"),
        ("no spell in a potion", "Illegal Potion Spell"),
        ("no spell in a staff", "Illegal Staff Spell"),
        ("no spell elsewhere", "Illegal spell"),
        ("faded", "The magic fades away"),
        ("no peace", "banned here"),
        ("whom", "should this be done to"),
    ];
    let others = &["ridden", "used up", "a charge less", "waits"];
    agree(4_000, texts, others, a_use, |scene, seen| {
        let charges = |values: &[i64]| values[2];
        let had = scene.things.last().unwrap();
        let had = charges(&had.values.map(i64::from));
        let has = (seen.things.iter()).find(|thing| thing.at == [Slot::Held.number() as i64, 0]);
        let is_ridden = scene.people.iter().any(|one| one.rides == Some(0));
        [
            ("ridden", is_ridden && seen.events.is_empty()),
            ("used up", seen.things.len() < scene.things.len()),
            (
                "a charge less",
                has.is_some_and(|has| charges(&has.values) == had - 1),
            ),
            ("waits", seen.people[0].waits > 0),
        ]
        .into_iter()
        .filter_map(|(outcome, is_so)| is_so.then_some(outcome))
        .collect()
    });
}

/// Every potion, scroll, wand and staff of the shipped world, just as it is, but for those with a
/// spell that is not here yet.
#[test]
fn every_shipped_thing_works_as_in_the_server() {
    let mut server = rig();
    let mut used = 0;
    for kind in Kinds::All.known().items.iter() {
        let command = MAGIC.iter().find(|(of, _)| kind.kind == (*of).into());
        let Some((of, command)) = command else {
            continue;
        };
        let spells = kind.values[spells_in(*of)]
            .iter()
            .copied()
            .filter_map(Skill::from_number);
        let spells: Vec<Skill> = spells.filter(|spell| spell.terms().is_cast).collect();
        let is_named = spells.iter().any(|spell| asks_for_words(*spell));
        assert!(!is_named, "{}", kind.number);
        if spells.iter().any(|spell| !is_here(*spell)) {
            continue;
        }
        used += 1;
        for (target, seed) in [("", 1), ("self", 2), ("person1", 3), ("person1", 4)] {
            let mut scene = spells::in_a_field(vec![spells::somebody(), spells::somebody()]);
            scene.kinds = Kinds::All;
            scene.people[0].classes = Classes::default();
            scene.people[0].classes.set.0 = 1 << Class::Mage as u16;
            scene.people[0].classes.levels.0[Class::Mage as usize] = 50;
            let mut thing = Thing::new(At::Worn(0, Slot::Held), kind.number);
            thing.flags = kind.flags;
            thing.values = kind.values;
            scene.things = vec![thing];
            let names = String::from_utf8(kind.name.as_bytes().to_vec()).unwrap();
            let name = names.split_whitespace().next().unwrap();
            let line = format!("{command} {name} {target}");
            let line = line.trim_end();
            let (theirs, _) = scene.server_reads(&mut server, line, seed);
            scene.enter(&mut server);
            let ours = scene.ours_reads(line, seed);
            assert_eq!(ours, theirs, "{line}: {}", kind.number);
        }
    }
    println!("{used} things");
    assert!(used > 100, "only {used}");
}
