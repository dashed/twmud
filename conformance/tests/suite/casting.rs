//! Casting a spell and singing a song, from the typed line to the function of the spell, and what
//! they cost: `game::spells` and the C++ server, through `drive/casting.c`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use conformance::casting::{DRAGON, Hero, Holds, Other, Scene, Seen};
use conformance::compile::{Build, driver};
use conformance::drive::Program;
use conformance::spock::{agrees, differs};
use ephyra::Source;
use game::class::{Class, ClassSet, Classes};
use game::commands::Command;
use game::skills::{NOBODY, Skill, Targets};
use game::spells::casting::{Art, Refusal, Silence};
use game::spells::target::{NoTarget, Where};
use game::world::flags::RoomFlags;
use rules::position::Position;

use crate::{cover, reaches, spock_test};

fn program() -> &'static Path {
    static DRIVER: OnceLock<PathBuf> = OnceLock::new();
    DRIVER.get_or_init(|| driver("casting", Build::Normal))
}

/// Of every spell what somebody of another class hears.
#[test]
fn the_magic_words_are_the_servers() {
    let mut server = Program::new(program());
    server.ask("who 0 1 50 0 0 0 0 0 0 0 0 0 0 15 18 15 15 15 15 0 1 1");
    server.tell("scene 0");
    server.tell("other 0 orc classes 2");
    for spell in Skill::ALL.iter().filter(|spell| spell.terms().is_cast) {
        let theirs = server.ask(&format!("words {}", spell.number()));
        assert_eq!(spell.magic_words(), theirs, "{spell:?}");
    }
}

/// For a spell that only looks for a name the server makes a thing that has this name. It is gone after
/// the cast, whatever came of it. Before compat/0254 each cast left one behind if the spell did not work.
#[test]
fn nothing_is_left_of_a_word_that_was_cast_on() {
    const CASTS: i64 = 500;
    let locate_object = Skill::LocateObject.number();
    let mut server = Program::new(program());
    let (concentrates, does_not) = (format!("knows {locate_object} 100"), "");
    for (room, facts, answer) in [
        (0, [&concentrates, "be mana 200"], "Ok."),
        (0, [does_not, "be mana 200"], "You lost your concentration!"),
        (0, [does_not, "be mana 0"], "You can't summon enough energy"),
        (
            RoomFlags::NO_MAGIC.0,
            [&concentrates, "be mana 200"],
            "The magic fades away.",
        ),
    ] {
        server.ask("who 0 2 0 100 0 0 0 0 0 0 0 0 0 15 18 15 15 15 15 0 1 1");
        let (mut before, mut came) = (0, 0);
        for cast in 0..=CASTS {
            // What the first one needs stays with the server.
            if cast == 1 {
                before = server.ask("held").parse().unwrap();
            }
            if cast == 0 {
                server.tell(&format!("scene {room}"));
            }
            for fact in facts.iter().filter(|fact| !fact.is_empty()) {
                server.tell(fact);
            }
            let cast = format!("cast {locate_object} 'locate object' lantern");
            let seen = Seen::new(&server.ask(&cast));
            came += i64::from(seen.read[0].contains(answer));
        }
        // Somebody who knows it well can fail, too.
        assert!(came > CASTS / 2, "{answer} {came} times");
        let left = server.ask("held").parse::<i64>().unwrap() - before;
        assert!(
            left < 16 * CASTS,
            "{answer} {left} bytes are left of {CASTS} casts"
        );
    }
}

/// Of people and of things, so that a name can mean several.
const NAMES: [&str; 3] = ["orc", "elf", "ring"];

/// One time in `many`.
fn rarely(g: &mut Source, many: u32) -> bool {
    *g.weighted(&[(many - 1, false), (1, true)])
}

/// Half of them can cast the spell, if nothing around them is against it.
fn hero(g: &mut Source, spell: Skill, art: Art, others: usize) -> Hero {
    let is_able = g.bool();
    let odd = |g: &mut Source, many| !is_able && rarely(g, many);
    let terms = spell.terms();
    let mut classes = Classes::default();
    let able = Class::ALL
        .into_iter()
        .find(|class| terms.levels.of(*class) < NOBODY);
    let casts = match art {
        Art::Magic => able.unwrap_or(Class::Mage),
        Art::Song => Class::Bard,
    };
    let mut class = if odd(g, 4) {
        *g.pick(&Class::ALL)
    } else {
        casts
    };
    for _ in 0..*g.weighted(&[(6, 1), (2, 2), (1, 3)]) {
        let least = terms.levels.of(class).min(120);
        let enough = g.int(least..121);
        classes.levels.0[class as usize] = if odd(g, 6) { g.int(1..121) } else { enough };
        classes.set.0 |= 1 << class as u16;
        class = *g.pick(&Class::ALL);
    }
    let mut known = Vec::new();
    if !odd(g, 2) {
        known.push((spell, g.int(1..101)));
    }
    let position = [
        Position::Stunned,
        Position::Sleeping,
        Position::Resting,
        Position::Sitting,
        Position::Fighting,
        Position::Standing,
        Position::Mounted,
    ];
    let mana = i32::from(terms.mana);
    let is_monster = rarely(g, 4);
    let someone = |g: &mut Source| (others > 0).then(|| g.int(0..others));
    let holds = match g.weighted(&[(5, 0), (1, 1), (3, 2)]) {
        0 => Holds::Nothing,
        1 => Holds::ATorch,
        _ => {
            let mut pages = Vec::new();
            for _ in 0..g.int(0..3) {
                let other = *g.pick(Skill::ALL);
                pages.push((other, g.int(0..5)));
            }
            if !rarely(g, 4) {
                let uses = *g.weighted(&[(3, 1), (1, 0), (3, 2), (1, 999), (1, 1000), (1, 5000)]);
                pages.insert(g.int(0..=pages.len()), (spell, uses));
            }
            // The server and we look for the first of the same spell.
            let mut seen = Vec::new();
            pages.retain(|(spell, _)| {
                !seen.contains(spell) && {
                    seen.push(*spell);
                    true
                }
            });
            Holds::ABook(pages)
        }
    };
    Hero {
        is_god: rarely(g, 8),
        is_monster,
        has_skills: !odd(g, 6),
        classes,
        abilities: [15, *g.pick(&[3, 12, 18]), 15, 12, 10, 16],
        alignment: g.int(-1000..1001),
        race: if is_monster && rarely(g, 6) {
            DRAGON
        } else {
            1
        },
        position: if odd(g, 3) {
            *g.pick(&position)
        } else {
            Position::Standing
        },
        mana: match is_able {
            true => *g.pick(&[200, mana]),
            false => *g.weighted(&[(6, 200), (1, mana), (1, mana - 1), (1, mana / 2)]),
        },
        known,
        master: rarely(g, 8).then(|| someone(g)),
        played_by_a_god: rarely(g, 4).then(|| !rarely(g, 3)),
        silenced: odd(g, 15),
        fights: someone(g).filter(|_| rarely(g, 3)),
        wields: rarely(g, 2),
        holds,
    }
}

fn other(g: &mut Source, hero: ClassSet) -> Other {
    let is_player = rarely(g, 4);
    Other {
        is_near: !rarely(g, 5),
        name: g.pick(&NAMES),
        is_player,
        classes: if rarely(g, 3) {
            hero
        } else {
            ClassSet(g.int(0..2048))
        },
        level: 1,
        trust: if is_player && rarely(g, 3) {
            g.int(1..3)
        } else {
            0
        },
        is_immortal: !is_player && rarely(g, 8),
        is_liquid: rarely(g, 8),
        attackers: *g.weighted(&[(6, 0), (1, 5), (1, 6)]),
        is_dead: rarely(g, 7),
    }
}

/// Somebody types something about a spell. Most of it is what players type, and could work.
fn scene(g: &mut Source) -> (Scene, Art, String, Skill, u64) {
    let art = *g.weighted(&[(3, Art::Magic), (1, Art::Song)]);
    let of_bards = |spell: &Skill| spell.terms().levels.of(Class::Bard) < NOBODY;
    let spells: Vec<Skill> = Skill::ALL
        .iter()
        .copied()
        .filter(|spell| spell.terms().is_cast && (art == Art::Magic || of_bards(spell)))
        .collect();
    let mut spell = *g.pick(&spells);
    let name = spell.terms().name;
    // The first that begins so, which can be another one.
    let typed = match g.weighted(&[(12, 0), (3, 1), (1, 2), (1, 3), (1, 4)]) {
        0 => name.to_owned(),
        1 => name[..g.int(1..=name.len())].to_owned(),
        2 => name.to_ascii_uppercase(),
        3 => (*g.pick(&["", " ", "x", "fire ball", "kick"])).to_owned(),
        _ => format!("{name}s"),
    };
    if let Some(found) = Skill::named(typed.to_ascii_lowercase().as_bytes()) {
        spell = found;
    }
    let most = *g.weighted(&[(1, 0), (3, 1), (3, 2), (1, 4)]);
    let mut hero = hero(g, spell, art, most);
    let mut others: Vec<Other> = (0..most).map(|_| other(g, hero.classes.set)).collect();
    // The server looks through all the world in an order that is not asked here.
    let mut far = 0;
    others.iter_mut().for_each(|other| {
        far += usize::from(!other.is_near);
        other.is_near |= far > 1;
    });
    hero.fights = hero.fights.filter(|enemy| others[*enemy].is_near);

    let target = match g.weighted(&[(3, 0), (8, 1), (2, 2), (1, 3)]) {
        0 => "",
        1 if !others.is_empty() && g.bool() => others[g.int(0..others.len())].name,
        1 => *g.pick(&NAMES),
        2 => *g.pick(&["self", "me", "hero", "HERO"]),
        _ => "nobody",
    };
    let before = *g.weighted(&[(6, " "), (1, ""), (1, "  "), (1, " the "), (1, " on the ")]);
    let behind = *g.weighted(&[(4, ""), (1, " now"), (1, " ")]);
    let space = *g.weighted(&[(6, " "), (1, ""), (1, "   ")]);
    let line = match g.weighted(&[(30, 0), (1, 1), (1, 2), (1, 3)]) {
        0 => format!("{space}'{typed}'{before}{target}{behind}"),
        1 => format!("{space}{typed} {target}"),
        2 => format!("{space}'{typed} {target}"),
        _ => space.to_owned(),
    };
    let scene = Scene {
        is_peaceful: rarely(g, 8),
        is_magic_free: rarely(g, 5),
        is_silent: rarely(g, 20),
        things: [(); 3].map(|()| rarely(g, 2).then(|| *g.pick(&NAMES))),
        loses_the_book: rarely(g, 8),
        hero,
        others,
    };
    (scene, art, line, spell, g.int(0..u64::MAX))
}

/// All that whoever casts can read, but for the five answers to a word that means no spell.
fn all_they_can_read() -> Vec<&'static str> {
    use Class::*;
    let mut all = vec![
        "Ok.\n\r",
        "You raise your voice to the sky and sing '",
        "You lost your concentration!\n\r",
        "The magic fizzles against the dead body\n",
        "The magic fades away.\n\r",
        "The page goes blank.\n\r",
        "You have improved in ",
    ];
    let magic = [Warrior, Thief, Bard].map(Refusal::WrongClass);
    let songs = [
        Mage, Cleric, Warrior, Thief, Paladin, Druid, Psionicist, Ranger, Shifter, Monk,
    ];
    let only_magic = [
        Refusal::NoSpell,
        Refusal::TooManyClasses,
        Refusal::HandsFull,
    ];
    all.extend(magic.map(|refusal| refusal.text(Art::Magic)));
    all.extend(only_magic.map(|refusal| refusal.text(Art::Magic)));
    all.extend((1..=5).map(|answer| Refusal::Unknown(answer).text(Art::Magic)));
    all.extend(songs.map(|class| Refusal::WrongClass(class).text(Art::Song)));
    all.extend([Refusal::NoWords, Refusal::Unknown(0)].map(|refusal| refusal.text(Art::Song)));
    for art in [Art::Magic, Art::Song] {
        let positions = [
            Position::Stunned,
            Position::Sleeping,
            Position::Resting,
            Position::Sitting,
            Position::Fighting,
        ];
        all.extend(positions.map(|position| Refusal::Position(position).text(art)));
        let both = [
            Refusal::Charmed,
            Refusal::WrongForm,
            Refusal::Silence(Silence::Theirs),
            Refusal::Silence(Silence::Around),
            Refusal::NoQuotes,
            Refusal::EmptyQuotes,
            Refusal::NotLearned,
            Refusal::InPeace,
            Refusal::NoMana,
        ];
        all.extend(both.map(|refusal| refusal.text(art)));
    }
    // No spell is only for what one wears, so nobody reads that they wear nothing like that.
    let places = [
        Where::Here,
        Where::Anywhere,
        Where::Carried,
        Where::OnTheFloor,
    ];
    let worn = |spell: &Skill| spell.terms().targets.has(Targets::OBJ_EQUIP);
    for spell in Skill::ALL.iter().filter(|spell| worn(spell)) {
        assert!(spell.terms().targets.has(Targets::OBJ_INV), "{spell:?}");
    }
    all.extend(places.map(|place| NoTarget::NotFound(Some(place)).text()));
    let targets = [
        NoTarget::OnlyOneself,
        NoTarget::NotOneself,
        NoTarget::TooManyFight,
        NoTarget::Who,
        NoTarget::What,
        NoTarget::NotFairGame,
        NoTarget::GreaterGod,
        NoTarget::Liquid,
        NoTarget::Master,
    ];
    all.extend(targets.map(NoTarget::text));
    all.sort_unstable();
    all.dedup();
    all
}

/// All of it: who reads what and in which order, which spell comes of it and on whom, mana, wait
/// and pages, what is learned, and how many random numbers it took. Whatever they can read
/// comes up: the rarest text once in about 1,300 cases.
#[test]
fn whoever_casts_gets_what_they_get_in_the_server() {
    const CASES: usize = 12_000;
    let mut server = Program::new(program());
    let mut cases = 0;
    let mut texts: Vec<(&str, u32)> = all_they_can_read().into_iter().map(|t| (t, 0)).collect();
    reaches(
        &[],
        CASES as u64,
        scene,
        |(scene, art, line, spell, seed)| {
            let theirs = scene.server(&mut server, art, &line, spell, seed);
            for (text, times) in &mut texts {
                *times += u32::from(theirs.read[0].contains(*text));
            }
            cases += 1;
            assert_eq!(scene.ours(art, &line, spell, seed), theirs);
        },
    );
    let rare: Vec<_> = texts.iter().filter(|(_, times)| *times == 0).collect();
    assert!(cases < CASES || rare.is_empty(), "nobody read {rare:?}");
}

/// Somebody types a command for a skill. Half of them can use it.
fn use_of_a_skill(g: &mut Source) -> (Scene, Command, Skill, String, u64) {
    let commands: Vec<(Command, Skill)> = Command::all()
        .filter_map(|command| Some((command, Skill::of(command)?)))
        .collect();
    let (command, skill) = *g.pick(&commands);
    let most = *g.weighted(&[(1, 0), (3, 1), (3, 2), (1, 4)]);
    let mut hero = Hero {
        holds: Holds::Nothing,
        ..hero(g, skill, Art::Magic, most)
    };
    let mut others: Vec<Other> = (0..most).map(|_| other(g, hero.classes.set)).collect();
    // A player under a charm, in whom a god is: that master waits for them.
    if !others.is_empty() && rarely(g, 8) {
        hero.is_monster = false;
        hero.master = Some(Some(0));
        hero.played_by_a_god = Some(true);
    }
    // Only whom they fight can be somewhere else and still be meant.
    let one_fights = skill.terms().targets.has(Targets::FIGHT_VICT);
    let has_fled = !others.is_empty() && one_fights && g.bool();
    if has_fled {
        hero.fights = Some(0);
    }
    for (number, other) in others.iter_mut().enumerate() {
        let fled = has_fled && number == 0;
        other.is_near = !fled && (other.is_near || hero.fights != Some(number));
    }
    let name = match g.weighted(&[(4, 0), (4, 1), (1, 2), (1, 3)]) {
        _ if has_fled => "",
        0 => "",
        1 if !others.is_empty() => others[g.int(0..others.len())].name,
        2 => *g.pick(&["self", "me", "hero"]),
        _ => "nobody",
    };
    let before = *g.weighted(&[(6, " "), (1, "  "), (1, " the ")]);
    let word = command.name().split(' ').next().unwrap_or_default();
    let line = format!("{word}{before}{name}");
    let scene = Scene {
        is_peaceful: rarely(g, 4),
        is_magic_free: rarely(g, 5),
        is_silent: rarely(g, 20),
        things: [None; 3],
        loses_the_book: false,
        hero,
        others,
    };
    (scene, command, skill, line, g.int(0..u64::MAX))
}

/// Whether somebody may use a skill, whom they mean, whether it goes well, what it costs and who
/// has to wait: all that every skill has to ask, in the order of the server.
#[test]
fn whoever_uses_a_skill_is_asked_the_same() {
    const WELL: &str = "it goes well";
    const BADLY: &str = "it goes badly";
    const FREE: &str = "nobody waits";
    const MASTER: &str = "their master waits";
    const FAR: &str = "Your victim is no longer here.";
    let refusals = [
        "You are CHARMED.",
        "You lack the training to do it.",
        "You've lost the ability to do this skill.",
        "It is too peaceful here for such an action.",
        "You don't have the mental strength to do it.",
        "Wanna try typing that again?",
        "Nah... You feel too relaxed to do that..",
        "Nobody here by that name.",
        "What should this be done to?",
        FAR,
    ];
    let outcomes = [&refusals[..], &[WELL, BADLY, FREE, MASTER]].concat();
    let mut server = Program::new(program());
    reaches(
        &outcomes,
        4_000,
        use_of_a_skill,
        |(scene, command, skill, line, seed)| {
            let theirs = scene.server_asks(&mut server, command, skill, &line, seed);
            for text in refusals {
                cover(theirs.read[0].contains(text), text);
            }
            if let Some(tried) = &theirs.spell {
                cover(tried.level == 1, WELL);
                cover(tried.level == 0, BADLY);
                cover(theirs.waits.iter().all(|wait| *wait == 0), FREE);
                cover(theirs.waits[1..].iter().any(|wait| *wait > 0), MASTER);
            }
            assert_eq!(scene.ours_asks(skill, &line, seed), theirs);
        },
    );
}

/// Spock goes through casts step by step in the C++ server and in Rust. It decides whether they
/// keep their concentration and lose their book, and compares what they pay with the model.
#[test]
fn both_pay_what_the_spec_says() {
    let never_by_a_god = ["Caster::concentrate", "Caster::rest"];
    spock_test("spec/casting.spock")
        .driver("casting-driver", env!("CARGO_BIN_EXE_casting-driver"))
        .env("CASTING", program())
        .gives(&[
            agrees("mortal_cpp"),
            agrees("mortal_rust"),
            agrees("god_cpp").without(&never_by_a_god),
            agrees("god_rust").without(&never_by_a_god),
            differs(
                "book_is_never_gone",
                "Caster::finish",
                &["mana", "page", "paid_mana", "paid_pages"],
            ),
        ]);
}
