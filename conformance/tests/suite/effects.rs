//! Timed effects saved with a character, such as those of potions. After a login each one
//! counts exactly once, however many times the character logs in; when it ends, by wearing off,
//! by being dispelled or because the character was away for 24 hours, what it changed is exactly
//! as it is without it. Race flags and worn equipment count as well. Spells kept up with the
//! caster's mana are never saved.
//!
//! The expectation is a twin: the same character without the effects, on the same server. A
//! god's `stat` shows the values the server works with, and the next save shows them with the
//! listed effects taken off again (`write_player`), so a save that equals the twin's says that
//! each effect was there exactly once.

mod abilities;
mod armed;
mod bodies;
mod energy;
mod histories;
mod numbers;
mod resurrection;
mod specs;
mod steps;
mod tables;

use std::collections::BTreeSet;
use std::fs;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::side_by_side;
use crate::sweep::{ARENA, DUMMY, QUIET_ROOM, edit, quiet_world};
use conformance::asked::Asked;
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, named, now};
use conformance::save::{Affect, Object, Save};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;
use game::world::flags::RoomFlags;

/// Servers, each with its own race and characters.
const CASES: u64 = 3;
/// A pulse of 5 ms: a game hour, after which effects count down, then takes 1.5 seconds.
const PULSE_US: u32 = 5_000;
const PATIENCE: Duration = Duration::from_secs(20);
/// In so many hours of the game an effect of up to three has ended.
const WEARS_OFF: u32 = 6;

const GOD: &str = "propfxgod";
/// The twin: no effects.
const TWIN: &str = "propfxt";
/// The twin without its equipment.
const BARE: &str = "propfxb";
/// Effects that last.
const WITH: &str = "propfxw";
/// Effects that wear off within two game hours.
const SHORT: &str = "propfxs";
/// Effects that dispel magic takes away, and some that it leaves.
const DISPEL: &str = "propfxd";
/// Away for 24 hours.
const AWAY: &str = "propfxa";
/// Away for a little less than 24 hours.
const NOT_AWAY: &str = "propfxn";
/// Given a spell that the god keeps up with mana.
const KEPT_UP: &str = "propfxm";

// Where an effect applies (APPLY_* in src/structs.h).
const NONE: u8 = 0;
const STR: u8 = 1;
const SEX: u8 = 6;
const AC: u8 = 17;
const HITROLL: u8 = 18;
const DAMROLL: u8 = 19;
const SAVING_PARA: u8 = 20;
const SAVING_SPELL: u8 = 24;
const SAVE_ALL: u8 = 25;
const IMMUNE: u8 = 26;
const SUSC: u8 = 27;
const M_IMMUNE: u8 = 28;
const SPELL: u8 = 29;
const HITNDAM: u8 = 40;
const BHD: u8 = 41;
const NUM_DICE: u8 = 42;
const SIZE_DICE: u8 = 43;
const SPELL2: u8 = 48;
const AFF2: u8 = 49;

/// What `reset_char` sets again on each read of a save: armor, hit and damage bonuses, saving
/// throws, bare hand dice, immunities and the affect flags. A second read after the effects
/// were applied loses what they added to the numbers. The flags and immunities come back with
/// the save that a login makes next, which takes each effect off and puts it back.
const RESET: &[u8] = &[
    AC,
    HITROLL,
    DAMROLL,
    20,
    21,
    22,
    23,
    SAVING_SPELL,
    SAVE_ALL,
    HITNDAM,
    BHD,
    NUM_DICE,
    SIZE_DICE,
    IMMUNE,
    SUSC,
    M_IMMUNE,
    SPELL,
    SPELL2,
    AFF2,
];

/// What `reset_char` leaves alone: abilities, age, weight, height, mana, hit and move points,
/// sex, and skills. A fix that applies every effect again after the second read doubles these.
const KEPT: &[u8] = &[
    STR, 2, 3, 4, 5, 50, SEX, 9, 10, 11, 12, 13, 14, 32, 33, 34, 35, 36, 37, 38, 39,
];

/// These change nothing but the flags in the bitvector.
const NOTHING: &[u8] = &[NONE, 7, 8, 15, 16];

/// Flags that nothing but effects and races set or clear on a player who only saves and
/// quits. Left out: those that stop a player (blind, asleep, paralysed, charmed, afraid),
/// poison, which hurts, and hide and sneak, which the next command or step ends.
const AFF_SAFE: &[u32] = &[2, 3, 4, 5, 6, 7, 11, 15, 16, 18, 25, 27, 30];
const AFF2_SAFE: &[u32] = &[0, 3, 6, 7, 8, 9, 10, 12, 13, 14, 15, 17, 18, 19];
/// Every one of `immunity_names`.
const IMMUNITIES: u32 = 19;

/// Spells as `stat` names them: those that dispel magic takes away (`spell_dispel_magic` in
/// magic.c), and some that it leaves.
const DISPELLED: &[(i16, &str)] = &[
    (1, "armor"),
    (3, "bless"),
    (19, "detect invisibility"),
    (29, "invisibility"),
    (36, "sanctuary"),
    (39, "strength"),
    (44, "sense life"),
    (54, "infravision"),
    (56, "regenerate"),
    (59, "weakness"),
    (62, "sense aura"),
    (68, "waterbreath"),
    (69, "fly"),
    (73, "shield"),
    (92, "stone skin"),
    (94, "true sight"),
    (208, "blur"),
    (211, "inspire"),
];
const NOT_DISPELLED: &[(i16, &str)] = &[
    (21, "detect poison"),
    (31, "locate object"),
    (53, "identify"),
    (85, "refresh"),
    (111, "knowledge"),
    (121, "windwalk"),
    (123, "goodberry"),
    (336, "moveshield"),
];
/// Besides its own flags, dispel magic clears these directly: sanctuary and fireshield, and
/// haste and the shields of the second set.
const AFF_DISPELLED: &[u32] = &[7, 27];
const AFF2_DISPELLED: &[u32] = &[0, 7, 8, 9, 12, 13];

/// A race: its number, its flags and its second flags.
type Race = (i16, u32, u32);

/// The races a player can have (`playerraces` in char_create.c), with the flags that
/// `reset_char` gives each: (number, flags, second flags).
const RACES: &[Race] = &[
    (0, 0, 0),        // human
    (1, 1 << 4, 0),   // elf: sense aura
    (50, 1 << 4, 0),  // forest elf
    (29, 1 << 15, 0), // drow: infravision
    (49, 1 << 4, 0),  // half elf
    (2, 1 << 15, 0),  // dwarf
    (3, 0, 0),        // hobbit
    (4, 1 << 15, 0),  // gnome
    (5, 0, 0),        // doppleganger
    (52, 0, 0),       // hill giant
    (51, 0, 0),       // half orc
    (22, 0, 0),       // orc
    (58, 1 << 11, 0), // pixie: flying
    (10, 1 << 11, 0), // avian
    (7, 1 << 5, 0),   // canis: sense life
    (6, 1 << 3, 0),   // felis: detect invisible
    (8, 1 << 2, 0),   // reptile: regeneration
    (23, 1 << 15, 0), // goblin
    (32, 1 << 5, 0),  // minotaur
    (33, 1 << 25, 0), // cyclops: true sight
    (36, 1 << 11, 0), // skexie
    (53, 0, 0),       // stone giant
    (54, 0, 1 << 13), // frost giant: coldshield
    (55, 1 << 27, 0), // fire giant: fireshield
    (56, 1 << 11, 0), // cloud giant
    (57, 0, 1 << 9),  // storm giant: energyshield
];

/// `CONFORMANCE_SEED` repeats a failing run.
fn seed() -> u64 {
    let asked = Asked::ConformanceSeed.number();
    let seed = asked.unwrap_or_else(|| now() as u64);
    eprintln!("CONFORMANCE_SEED={seed}");
    seed
}

/// The names `stat` gives the bits of the flags and immunities, from the server's sources.
struct Names {
    aff: Vec<String>,
    aff2: Vec<String>,
    immunity: Vec<String>,
}

fn names() -> &'static Names {
    static NAMES: OnceLock<Names> = OnceLock::new();
    NAMES.get_or_init(|| {
        let source = compile::server(Build::Normal).with_file_name("constants.c");
        let text = String::from_utf8_lossy(&fs::read(source).unwrap()).into_owned();
        let table = |name: &str| -> Vec<String> {
            let start = text.find(&format!("*{name}[] =")).expect(name);
            let body = &text[start..text[start..].find("};").unwrap() + start];
            body.split('"')
                .skip(1)
                .step_by(2)
                .take_while(|n| *n != "\\n")
                .map(str::to_owned)
                .collect()
        };
        Names {
            aff: table("affected_bits"),
            aff2: table("affected2_bits"),
            immunity: table("immunity_names"),
        }
    })
}

fn bit_names(bits: u32, table: &[String]) -> BTreeSet<String> {
    (0..32)
        .filter(|i| bits & (1 << i) != 0)
        .map(|i| table[i].clone())
        .collect()
}

/// What `stat` shows of a character, for the parts that effects and equipment change.
#[derive(Clone, Debug, PartialEq, Default)]
struct Stat {
    armor: i32,
    hitroll: i32,
    damroll: i32,
    saving_throws: [i32; 5],
    dice: (i32, i32),
    aff: BTreeSet<String>,
    aff2: BTreeSet<String>,
    /// Resistant (`immune`), immune (`M_immune`) and susceptible.
    immunities: [BTreeSet<String>; 3],
    /// The effects it lists, by name.
    spells: Vec<String>,
}

impl Stat {
    fn parse(text: &str) -> Stat {
        let lines: Vec<&str> = text.lines().map(|l| l.trim_matches(['\r', ' '])).collect();
        let number = |after: &str| -> i32 {
            let at = text
                .find(after)
                .unwrap_or_else(|| panic!("no {after:?} in {text}"));
            let rest = &text[at + after.len()..];
            let end = rest
                .find(|c: char| !c.is_ascii_digit() && c != '-')
                .unwrap();
            rest[..end].parse().unwrap()
        };
        let words = |line: &str| -> BTreeSet<String> {
            line.split_whitespace()
                .filter(|w| *w != "NONE")
                .map(str::to_owned)
                .collect()
        };
        let line_after = |label: &str| -> &str {
            let line = lines.iter().find(|l| l.starts_with(label));
            let line = line.unwrap_or_else(|| panic!("no {label:?} in:\n{text}"));
            &line[label.len()..]
        };
        let affected = lines.iter().position(|l| *l == "Affected by:");
        let affected = affected.unwrap_or_else(|| panic!("no flags in:\n{text:?}"));
        let throws: Vec<i32> = line_after("Apply saving throws:")
            .split(['[', ']', ' '])
            .filter(|w| !w.is_empty())
            .map(|w| w.parse().unwrap())
            .collect();
        let dice = line_after("Bare Hand Damage ").trim_end_matches('.');
        let (count, size) = dice.split_once('d').unwrap();
        let mut spells: Vec<String> = lines
            .iter()
            .filter_map(|l| {
                let rest = l
                    .strip_prefix("Spell : '")
                    .or_else(|| l.strip_prefix("Skill : '"))?;
                Some(rest.trim_end_matches('\'').to_owned())
            })
            .collect();
        spells.sort();
        Stat {
            armor: number("AC:["),
            hitroll: number("Hitroll: ["),
            damroll: number("Damroll: ["),
            saving_throws: throws.try_into().unwrap(),
            dice: (count.parse().unwrap(), size.parse().unwrap()),
            aff: words(lines[affected + 1]),
            aff2: words(lines[affected + 2].strip_prefix("And:").unwrap()),
            immunities: [
                words(line_after("Resistant to:")),
                words(line_after("Immune to:")),
                words(line_after("Susceptible to:")),
            ],
            spells,
        }
    }

    /// With these applied as `affect_modify` applies them.
    fn plus(&self, applies: &[(u8, i32, u32)], spells: &[String]) -> Stat {
        let mut s = self.clone();
        let names = names();
        for &(location, modifier, bitvector) in applies {
            let bits = modifier as u32;
            match location {
                IMMUNE => s.immunities[0].extend(bit_names(bits, &names.immunity)),
                M_IMMUNE => s.immunities[1].extend(bit_names(bits, &names.immunity)),
                SUSC => s.immunities[2].extend(bit_names(bits, &names.immunity)),
                SPELL => s.aff.extend(bit_names(bits, &names.aff)),
                SPELL2 => s.aff2.extend(bit_names(bits, &names.aff2)),
                AFF2 => s.aff2.extend(bit_names(bitvector, &names.aff2)),
                SEX => {}
                _ => {
                    s.aff.extend(bit_names(bitvector, &names.aff));
                    match location {
                        AC => s.armor += modifier,
                        HITROLL => s.hitroll += modifier,
                        DAMROLL => s.damroll += modifier,
                        HITNDAM => {
                            s.hitroll += modifier;
                            s.damroll += modifier;
                        }
                        SAVING_PARA..=SAVING_SPELL => {
                            s.saving_throws[usize::from(location - SAVING_PARA)] += modifier;
                        }
                        SAVE_ALL => s.saving_throws.iter_mut().for_each(|v| *v += modifier),
                        NUM_DICE => s.dice.0 += modifier,
                        SIZE_DICE => s.dice.1 += modifier,
                        BHD => {
                            s.dice.0 += modifier;
                            s.dice.1 += modifier;
                        }
                        _ => {}
                    }
                }
            }
        }
        s.spells.extend(spells.iter().cloned());
        s.spells.sort();
        s
    }
}

fn applies(effects: &[Affect]) -> Vec<(u8, i32, u32)> {
    let e = effects.iter();
    e.map(|a| (a.location, a.modifier, a.bitvector as u32))
        .collect()
}

fn spell_names(effects: &[Affect]) -> Vec<String> {
    let all = DISPELLED.iter().chain(NOT_DISPELLED);
    effects
        .iter()
        .map(|a| {
            all.clone()
                .find(|(k, _)| *k == a.kind)
                .unwrap()
                .1
                .to_owned()
        })
        .collect()
}

/// The values in a save that an effect or an item can change. `write_player` takes every
/// listed effect and every worn item off before it writes them.
fn changeable(s: &Save) -> String {
    let p = &s.points;
    format!(
        "abilities {:?} sex {} birth {} weight {} height {} max mana {} max hit {} \
         max move {} armor {} hitroll {} damroll {} saving throws {:?} skills {:?}",
        s.abilities,
        s.sex,
        s.birth,
        s.weight,
        s.height,
        p.max_mana,
        p.max_hit,
        p.max_move,
        p.armor,
        p.hitroll,
        p.damroll,
        s.saving_throws,
        s.skills
            .iter()
            .enumerate()
            .filter(|(_, skill)| **skill != (0, 0))
            .collect::<Vec<_>>()
    )
}

/// An effect as it is listed, without how long it has left.
fn listed(effects: &[Affect]) -> Vec<(i16, u8, i32, i32)> {
    let mut list: Vec<_> = effects
        .iter()
        .map(|a| (a.kind, a.location, a.modifier, a.bitvector))
        .collect();
    list.sort();
    list
}

/// Bits that one character already has from its race, items or other effects.
#[derive(Clone, Default)]
struct Taken {
    aff: u32,
    aff2: u32,
    immunities: [u32; 3],
}

impl Taken {
    /// One bit of `safe` that is still free, marked as taken; 0 when none is.
    fn take(g: &mut Source, taken: &mut u32, safe: &[u32]) -> u32 {
        let free: Vec<u32> = safe
            .iter()
            .copied()
            .filter(|b| *taken & (1 << b) == 0)
            .collect();
        if free.is_empty() {
            return 0;
        }
        let bit = 1 << *g.pick(&free);
        *taken |= bit;
        bit
    }
}

fn nonzero(g: &mut Source, max: i32) -> i32 {
    let size = g.int(1..=max);
    if g.bool() { size } else { -size }
}

/// Where an effect applies, and by how much: small enough that nothing reaches a limit.
fn apply(g: &mut Source, location: u8, taken: &mut Taken) -> (i32, i32) {
    let modifier = match location {
        STR | 2..=5 | 50 => nonzero(g, 3),
        9 => nonzero(g, 5),
        10 | 11 => nonzero(g, 10),
        12..=14 => nonzero(g, 50),
        AC => nonzero(g, 30),
        HITROLL | DAMROLL | HITNDAM | SAVING_PARA..=SAVING_SPELL => nonzero(g, 5),
        SAVE_ALL => nonzero(g, 3),
        BHD | NUM_DICE | SIZE_DICE => g.int(1..=2),
        32..=39 => nonzero(g, 5),
        IMMUNE | M_IMMUNE | SUSC => {
            let field = &mut taken.immunities[usize::from(location - IMMUNE).min(2)];
            let all: Vec<u32> = (0..IMMUNITIES).collect();
            Taken::take(g, field, &all) as i32
        }
        SPELL => Taken::take(g, &mut taken.aff, AFF_SAFE) as i32,
        SPELL2 => Taken::take(g, &mut taken.aff2, AFF2_SAFE) as i32,
        _ => g.int(-3..=3),
    };
    let bitvector = match location {
        AFF2 => Taken::take(g, &mut taken.aff2, AFF2_SAFE),
        IMMUNE | M_IMMUNE | SUSC | SPELL | SPELL2 | SEX => 0,
        _ if g.int(0u8..=2) == 0 => Taken::take(g, &mut taken.aff, AFF_SAFE),
        _ => 0,
    };
    (modifier, bitvector as i32)
}

/// `count` effects of the given spells, the first on something `reset_char` sets again and
/// the second on something it leaves, so that losing them and doubling them both show.
fn effects(
    g: &mut Source,
    count: usize,
    kinds: &[(i16, &str)],
    duration: std::ops::RangeInclusive<i16>,
    taken: &mut Taken,
) -> Vec<Affect> {
    (0..count)
        .map(|i| {
            let location = match (i, g.int(0u8..=9)) {
                (0, _) | (2.., 0..=3) => *g.pick(RESET),
                (1, _) | (2.., 4..=7) => *g.pick(KEPT),
                _ => *g.pick(NOTHING),
            };
            let (modifier, bitvector) = apply(g, location, taken);
            Affect {
                kind: g.pick(kinds).0,
                duration: g.int(duration.clone()),
                modifier,
                location,
                bitvector,
            }
        })
        .collect()
}

/// Worn items, each in its own place and with up to two effects of its own. Armor also
/// lowers the armor class by its value, by how much depending on where it is worn.
fn equipment(g: &mut Source, taken: &mut Taken) -> Vec<Object> {
    let mut places: Vec<i16> = (1..=15).collect();
    let count = *g.pick(&[0usize, 0, 1, 2, 4]);
    (0..count)
        .map(|i| {
            let place = places.remove(g.index(places.len()));
            let armor = g.bool();
            let mut affects = [(0i16, 0i32); 5];
            for slot in affects.iter_mut().take(g.int(0..=2)) {
                let location = *g.pick(&[STR, 2, 5, 12, 13, AC, HITROLL, DAMROLL, 20, 24, SPELL]);
                *slot = (i16::from(location), apply(g, location, taken).0);
            }
            Object {
                vnum: *g.pick(&[1, 8, 13]),
                type_flag: if armor { 9 } else { 12 },
                wear_flags: 1,
                value: [g.int(0..=10), 0, 0, 0],
                weight: 1,
                durability: 100,
                name: format!("thing{i}").into_bytes(),
                short: format!("a thing {i}").into_bytes(),
                description: b"A thing lies here.".to_vec(),
                position: place,
                ident: i as i16 + 1,
                affects,
                ..Object::default()
            }
        })
        .collect()
}

/// How much worn armor lowers the armor class (`apply_ac` in handler.c).
fn armor_class(objects: &[Object]) -> i32 {
    let worn = objects.iter().filter(|o| o.type_flag == 9);
    worn.map(|o| {
        let times = match o.position {
            5 => 3,
            6 | 7 => 2,
            8..=11 => 1,
            _ => 0,
        };
        times * o.value[0]
    })
    .sum()
}

fn item_applies(objects: &[Object]) -> Vec<(u8, i32, u32)> {
    let all = objects.iter().flat_map(|o| o.affects);
    all.filter(|(location, _)| *location != 0)
        .map(|(location, modifier)| (location as u8, modifier, 0))
        .collect()
}

/// The characters of one case, all from the same base.
struct Case {
    seed: u64,
    race: Race,
    base: Save,
    with: Vec<Affect>,
    short: Vec<Affect>,
    dispelled: Vec<Affect>,
    not_dispelled: Vec<Affect>,
    away: Vec<Affect>,
    logins: usize,
}

impl Case {
    fn new(seed: u64) -> Case {
        Case::of(seed, |_| true)
    }

    /// With one of these races.
    fn of(seed: u64, races: impl Fn(&Race) -> bool) -> Case {
        let g = &mut Source::new(seed, 30);
        let races: Vec<Race> = RACES.iter().filter(|race| races(race)).copied().collect();
        let race = *g.pick(&races);
        let mut base = character(g);
        base.race = race.0;
        base.home = QUIET_ROOM;
        base.flags = 0;
        base.aliases.clear();
        // Sober, and neither hungry nor thirsty.
        base.conditions = [0, 24, 24];
        let mut taken = Taken {
            aff: race.1,
            aff2: race.2,
            ..Taken::default()
        };
        base.objects = equipment(g, &mut taken);
        base.affects.clear();
        let kinds: Vec<(i16, &str)> = DISPELLED.iter().chain(NOT_DISPELLED).copied().collect();
        let mut each = |count: std::ops::RangeInclusive<usize>, duration| {
            let count = g.int(count);
            effects(g, count, &kinds, duration, &mut taken.clone())
        };
        let with = each(2..=6, 100..=1000);
        let short = each(2..=4, 1..=1);
        let away = each(2..=5, 100..=1000);
        // Dispel magic clears some flags whatever set them: the effects it leaves, and the
        // race, must not have those.
        let mut taken = Taken {
            aff: race.1 | AFF_DISPELLED.iter().map(|b| 1 << b).sum::<u32>(),
            aff2: race.2 | AFF2_DISPELLED.iter().map(|b| 1 << b).sum::<u32>(),
            ..taken
        };
        let count = g.int(2..=3);
        let not_dispelled = effects(g, count, NOT_DISPELLED, 100..=1000, &mut taken);
        let count = g.int(2..=3);
        let dispelled = effects(g, count, DISPELLED, 100..=1000, &mut taken);
        Case {
            seed,
            race,
            base,
            with,
            short,
            dispelled,
            not_dispelled,
            away,
            // One, two or three logins, a different number in each of three cases.
            logins: 1 + (seed % 3) as usize,
        }
    }

    /// What was generated, as (spell, location, modifier, flags).
    fn describe(&self) -> String {
        let list = |effects: &[Affect]| -> Vec<(i16, u8, i32, i32)> {
            let e = effects.iter();
            e.map(|a| (a.kind, a.location, a.modifier, a.bitvector))
                .collect()
        };
        let worn: Vec<_> = self
            .base
            .objects
            .iter()
            .map(|o| {
                let affects: Vec<_> = o.affects.iter().filter(|a| a.0 != 0).collect();
                (o.position, o.type_flag, o.value[0], affects)
            })
            .collect();
        format!(
            "CONFORMANCE_SEED={}: race {}, worn (place, type, value, effects) {worn:?}\n  \
             lasting {:?}\n  wearing off {:?}\n  dispelled {:?}\n  not dispelled {:?}\n  \
             away {:?}",
            self.seed,
            self.race.0,
            list(&self.with),
            list(&self.short),
            list(&self.dispelled),
            list(&self.not_dispelled),
            list(&self.away),
        )
    }

    fn save(&self, world: &World, name: &str, change: impl FnOnce(&mut Save)) {
        let mut save = named(self.base.clone(), name);
        change(&mut save);
        fs::write(world.save_path(name), save.encode()).unwrap();
    }
}

/// A god, made from `base`, who reads `stat`, casts at level 40 and may kill players.
fn save_god(world: &World, base: &Save) {
    let mut save = named(base.clone(), GOD);
    save.objects.clear();
    save.affects.clear();
    save.trust = 9;
    // Reads `stat` at once and not page by page (PLR_CONTINUOUS), or what is told to everybody
    // between two pages is read as part of it.
    save.flags = 1 << 1;
    save.channels = -1; // hears no channel
    save.god_info = [1, -1]; // position, and every command group
    // Every class, so that it casts at level 40.
    save.class = 0x7ff;
    save.level = [0; 16];
    save.level[..11].fill(40);
    save.max_level = save.level;
    save.points.max_mana = 5_000;
    save.points.mana = 5_000;
    fs::write(world.save_path(GOD), save.encode()).unwrap();
}

fn enter(server: &Server, name: &str) -> Client {
    let mut client = server.connect();
    client.log_in(name, PASSWORD);
    client.enter_game();
    client
}

/// A command, so that the game does not take them for idle and move them out of the room.
fn stir(clients: &mut [&mut Client]) {
    for client in clients {
        client.send("save");
        client.expect("Saving.");
    }
}

fn load(world: &World, name: &str) -> Save {
    let bytes = fs::read(world.save_path(name)).unwrap();
    Save::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The hours of the game that have begun, by what a god reads. The effects count down with the same
/// pulses, so a server that gets too little time of a busy machine is not blamed for it.
struct Hours {
    hour: u32,
    begun: u32,
}

impl Hours {
    fn from_now(god: &mut Client) -> Hours {
        let hour = Hours::read(god);
        Hours { hour, begun: 0 }
    }

    /// To be asked at least once in each day of the game, which is half a minute here.
    fn begun(&mut self, god: &mut Client) -> u32 {
        let hour = Hours::read(god);
        self.begun += (hour + 24 - self.hour) % 24;
        self.hour = hour;
        self.begun
    }

    fn read(god: &mut Client) -> u32 {
        god.send("time");
        let seen = god.wait_for(&["o'clock am, on ", "o'clock pm, on "], PATIENCE);
        let (half, text) = seen.expect("the time");
        let number = text.rsplit("It is ").next();
        let number = number.and_then(|rest| rest.split(' ').next());
        let number: u32 = number.and_then(|n| n.parse().ok()).expect("an hour");
        number % 12 + 12 * half as u32
    }
}

/// What a god reads of them once no effect is left, or in the end if one never goes.
fn worn_off(god: &mut Client, name: &str, mut meanwhile: impl FnMut()) -> Stat {
    let mut hours = Hours::from_now(god);
    loop {
        let late = hours.begun(god) > WEARS_OFF;
        let s = stat(god, name);
        if s.spells.is_empty() || late {
            return s;
        }
        meanwhile();
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Everything `stat` says about someone. The god's prompt, "R:531 I:0 s> ", ends it.
fn stat(god: &mut Client, name: &str) -> Stat {
    let mut title = name.to_owned();
    title[..1].make_ascii_uppercase();
    stat_by(god, name, &format!("Name : {title} "))
}

/// What `stat NAME` says from `header` on.
fn stat_by(god: &mut Client, name: &str, header: &str) -> Stat {
    god.send(format!("stat {name}"));
    let mut text = String::new();
    // Messages to gods come with a prompt too, so the end of the wait is not enough.
    let start = Instant::now();
    loop {
        let seen = god.wait_for(&["s> "], PATIENCE);
        let Some((_, seen)) = seen.filter(|_| start.elapsed() < PATIENCE) else {
            panic!("stat {name}:\n{}", tail(&god.transcript(), 40));
        };
        text += &seen;
        if let Some(at) = text.find(header) {
            return Stat::parse(&text[at..]);
        }
    }
}

/// What went wrong in one case.
struct Problems {
    seed: u64,
    found: Vec<String>,
}

impl Problems {
    fn same<T: PartialEq + std::fmt::Debug>(&mut self, what: &str, seen: T, expected: T) {
        if seen != expected {
            self.found.push(format!(
                "CONFORMANCE_SEED={}: {what}:\n  seen     {seen:?}\n  expected {expected:?}",
                self.seed
            ));
        }
    }
}

fn run(case: &Case) -> Vec<String> {
    let mut problems = Problems {
        seed: case.seed,
        found: Vec::new(),
    };
    let world = sheltered("effects", &[QUIET_ROOM]);
    save_god(&world, &case.base);
    case.save(&world, TWIN, |_| {});
    case.save(&world, BARE, |save| save.objects.clear());
    case.save(&world, WITH, |save| save.affects = case.with.clone());
    case.save(&world, SHORT, |save| save.affects = case.short.clone());
    case.save(&world, DISPEL, |save| {
        save.affects = [&case.not_dispelled[..], &case.dispelled].concat();
    });
    case.save(&world, AWAY, |save| {
        save.affects = case.away.clone();
        save.logon = now() - 24 * 60 * 60;
    });
    case.save(&world, NOT_AWAY, |save| {
        save.affects = case.away.clone();
        save.logon = now() - 24 * 60 * 60 + 10 * 60;
    });
    case.save(&world, KEPT_UP, |_| {});

    let mut server = world.launch(Build::Normal, |command| {
        World::hurry(command, PULSE_US);
        world.watch(command, Build::Normal);
    });
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let mut god = enter(&server, GOD);
    // Its effects begin to count down now, and are gone two game hours later.
    let mut short = enter(&server, SHORT);

    // Logged in once or more, each effect counts once.
    let mut twin = enter(&server, TWIN);
    for login in 1..=case.logins {
        stir(&mut [&mut twin, &mut short]);
        let mut with = enter(&server, WITH);
        let t = stat(&mut god, TWIN);
        let w = stat(&mut god, WITH);
        let what = format!("login {login}: stat of the character with effects");
        problems.same(
            &what,
            w,
            t.plus(&applies(&case.with), &spell_names(&case.with)),
        );
        if login == 1 {
            let mut bare = enter(&server, BARE);
            let b = stat(&mut god, BARE);
            bare.leave();
            let (race, flags, flags2) = case.race;
            let names = names();
            let race_flags = (bit_names(flags, &names.aff), bit_names(flags2, &names.aff2));
            problems.same(
                &format!("race {race}: flags"),
                (b.aff.clone(), b.aff2.clone()),
                race_flags,
            );
            let mut expected = b.plus(&item_applies(&case.base.objects), &[]);
            expected.armor -= armor_class(&case.base.objects);
            problems.same("stat with equipment, against without", t, expected);
            problems.same(
                "save with equipment, against without",
                changeable(&load(&world, TWIN)),
                changeable(&load(&world, BARE)),
            );
        }
        with.leave();
        let saved = load(&world, WITH);
        problems.same(
            &format!("login {login}: save of the character with effects"),
            changeable(&saved),
            changeable(&load(&world, TWIN)),
        );
        problems.same(
            &format!("login {login}: effects in the save"),
            listed(&saved.affects),
            listed(&case.with),
        );
    }

    // Away for a day: every effect has gone, and left nothing.
    stir(&mut [&mut twin, &mut short]);
    let mut not_away = enter(&server, NOT_AWAY);
    let away = &case.away;
    problems.same(
        "away for less than a day: stat",
        stat(&mut god, NOT_AWAY),
        stat(&mut god, TWIN).plus(&applies(away), &spell_names(away)),
    );
    not_away.leave();
    let saved = load(&world, NOT_AWAY);
    let what = "away for less than a day: save";
    problems.same(what, changeable(&saved), changeable(&load(&world, TWIN)));
    let what = "away for less than a day: effects in the save";
    problems.same(what, listed(&saved.affects), listed(away));
    let mut away = enter(&server, AWAY);
    problems.same(
        "away for a day: stat",
        stat(&mut god, AWAY),
        stat(&mut god, TWIN),
    );
    away.leave();
    let saved = load(&world, AWAY);
    problems.same(
        "away for a day: save",
        changeable(&saved),
        changeable(&load(&world, TWIN)),
    );
    problems.same(
        "away for a day: effects in the save",
        listed(&saved.affects),
        Vec::new(),
    );

    // Dispelled: those of the spells that dispel magic ends have gone.
    let mut dispel = enter(&server, DISPEL);
    god.send(format!("cast 'dispel magic' {DISPEL}"));
    god.expect("Ok.");
    let left = &case.not_dispelled;
    let mut expected = stat(&mut god, TWIN).plus(&applies(left), &spell_names(left));
    // It clears some flags whatever gave them, the race or an item as well (magic.c), until
    // the next login.
    let names = names();
    expected
        .aff
        .retain(|n| !AFF_DISPELLED.iter().any(|b| names.aff[*b as usize] == *n));
    expected
        .aff2
        .retain(|n| !AFF2_DISPELLED.iter().any(|b| names.aff2[*b as usize] == *n));
    problems.same("dispelled: stat", stat(&mut god, DISPEL), expected);
    dispel.leave();
    let saved = load(&world, DISPEL);
    problems.same(
        "dispelled: save",
        changeable(&saved),
        changeable(&load(&world, TWIN)),
    );
    problems.same(
        "dispelled: effects in the save",
        listed(&saved.affects),
        listed(left),
    );

    // Worn off.
    stir(&mut [&mut twin]);
    let s = worn_off(&mut god, SHORT, || {
        short.send("save");
        short.expect("Saving.");
    });
    problems.same("worn off: stat", s, stat(&mut god, TWIN));
    short.leave();
    let saved = load(&world, SHORT);
    problems.same(
        "worn off: save",
        changeable(&saved),
        changeable(&load(&world, TWIN)),
    );
    problems.same(
        "worn off: effects in the save",
        listed(&saved.affects),
        Vec::new(),
    );

    // A spell kept up with the god's mana counts while it lasts, and is not saved.
    stir(&mut [&mut twin]);
    let mut kept_up = enter(&server, KEPT_UP);
    god.send(format!("cast 'armor' {KEPT_UP}"));
    god.expect("Ok.");
    kept_up.expect("You feel less vulnerable now.");
    let s = stat(&mut god, KEPT_UP);
    problems.same(
        "kept up: listed",
        s.spells.clone(),
        vec!["armor".to_owned()],
    );
    kept_up.leave();
    let saved = load(&world, KEPT_UP);
    problems.same(
        "kept up: save",
        changeable(&saved),
        changeable(&load(&world, TWIN)),
    );
    problems.same(
        "kept up: effects in the save",
        listed(&saved.affects),
        Vec::new(),
    );
    let mut kept_up = enter(&server, KEPT_UP);
    problems.same(
        "kept up, next login: stat",
        stat(&mut god, KEPT_UP),
        stat(&mut god, TWIN),
    );
    kept_up.leave();

    twin.leave();
    god.leave();
    if server.ended().is_some() {
        problems
            .found
            .push(format!("the server ended:\n{}", tail(&world.log(), 20)));
        drop(server);
    } else {
        server.stop();
    }
    if problems.found.is_empty() {
        world.shows_commands("effects::saved_effects_count_once_and_end_cleanly");
        world.delete();
    } else {
        problems.found.push(case.describe());
    }
    problems.found
}

/// Generated effects on many places and with many flags, several at once, on three races,
/// with and without equipment.
#[test]
fn saved_effects_count_once_and_end_cleanly() {
    let seed = seed();
    let cases: Vec<Case> = (0..CASES).map(|i| Case::new(seed + i)).collect();
    let jobs = cases
        .iter()
        .map(|case| Box::new(move || run(case)) as Box<dyn FnOnce() -> _ + Send + '_>)
        .collect();
    let found: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// How a character of the menu test leaves the game.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Out {
    Quit,
    /// At the receptionist, whom the god loads into the room.
    Rent,
    /// The same, for long.
    CheckIn,
}

impl Out {
    const ALL: [Out; 3] = [Out::Quit, Out::Rent, Out::CheckIn];

    fn command(self) -> &'static str {
        match self {
            Out::Quit => "quit",
            Out::Rent => "rent",
            Out::CheckIn => "checkin",
        }
    }
}

/// How it comes back: 1 at the menu, 6 and the first town, or 0 and a new login, which the
/// other two must match.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Back {
    One,
    Six,
    Again,
}

const WAYS: [(&str, Out, Back); 9] = [
    ("propmna", Out::Quit, Back::One),
    ("propmnb", Out::Quit, Back::Six),
    ("propmnc", Out::Quit, Back::Again),
    ("propmnd", Out::Rent, Back::One),
    ("propmne", Out::Rent, Back::Six),
    ("propmnf", Out::Rent, Back::Again),
    ("propmng", Out::CheckIn, Back::One),
    ("propmnh", Out::CheckIn, Back::Six),
    ("propmni", Out::CheckIn, Back::Again),
];
/// How a character of the death test dies.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Death {
    /// By the god, after it quit and came back with 1: what brought its effects back then must
    /// not do so again.
    Killed,
    /// In a death trap south of [`ARENA`].
    Trap,
    /// In a fight with the monster in [`ARENA`].
    Fought,
    /// By the god, after its line dropped: nobody is at the menu then.
    LinkDead,
    /// By the god, as the pool that `melt` turned it into. Its effects are on the pool, and its
    /// own body waits in another room.
    Melted,
}

const DEATHS: [(&str, Death, Back); 9] = [
    ("propmnk", Death::Killed, Back::One),
    ("propmnj", Death::Killed, Back::Six),
    ("propmnq", Death::Killed, Back::Again),
    ("propmnt", Death::Trap, Back::One),
    ("propmns", Death::Trap, Back::Six),
    ("propmnr", Death::Trap, Back::Again),
    ("propmnv", Death::Fought, Back::Again),
    ("propmnu", Death::LinkDead, Back::Again),
    ("propmnm", Death::Melted, Back::Again),
];
/// Dies, and the server is stopped and started while it is at the menu.
const RESTARTED: &str = "propmnw";
/// Dies while the server cannot write its save.
const UNSAVED: &str = "propmny";
/// AFF_LIFE_PROT, which takes the blow that would kill.
const LIFE_PROTECTION: i32 = 1 << 6;
/// SKILL_MELT, which a shifter (class 256, level 8) has.
const MELT: usize = 167;
/// With neither effects nor items, as the dead come back.
const NAKED: &str = "propmnn";
/// Quits and leaves the menu with 0; then [`OTHER`] logs in on a new connection.
const LEFT: &str = "propmnl";
const OTHER: &str = "propmno";
/// Quits, deletes itself at the menu, and is made again.
const DELETED: &str = "propmnx";
/// Quits, and its save is damaged while it is at the menu.
const DAMAGED: &str = "propmnz";
/// Quits hurt, and waits at the menu.
const WAITING: &str = "propmnp";
/// The receptionist of the inn in Sanctuary.
const RECEPTIONIST: i32 = 3005;
/// Next to [`ARENA`], where the death trap is.
const TRAP_ROOM: i32 = 533;

/// A worn item: its place, number, type, values and effects.
type Worn = (i16, i16, u8, [i32; 4], Vec<(i16, i32)>);

/// The worn items of a save, in the order of their places.
fn worn(save: &Save) -> Vec<Worn> {
    let mut list: Vec<_> = save
        .objects
        .iter()
        .map(|o| (o.position, o.vnum, o.type_flag, o.value, o.affects.to_vec()))
        .collect();
    list.sort();
    list
}

/// What a save keeps of a character that effects and items change, the effects themselves,
/// and the items.
fn kept(save: &Save) -> String {
    format!(
        "{}\n  effects {:?}\n  items {:?}",
        changeable(save),
        listed(&save.affects),
        worn(save)
    )
}

/// 6 at the menu, and the first town.
fn six(client: &mut Client) {
    client.send("6");
    client.expect("Your choice? ");
    client.send("1");
    client.send("save");
    client.expect("Saving.");
}

/// Leave the menu with 0, and wait until the server has closed the connection.
fn hang_up_at_menu(client: &mut Client) {
    client.send("0");
    assert!(
        !client.is_open(PATIENCE),
        "still connected after 0 at the menu"
    );
}

/// An effect, as [`listed`] gives it, and the time it has left.
type Timed = ((i16, u8, i32, i32), i16);

/// The effects of a save with the time each has left, in a fixed order.
fn timed(save: &Save) -> Vec<Timed> {
    let mut list: Vec<_> = save
        .affects
        .iter()
        .map(|a| ((a.kind, a.location, a.modifier, a.bitvector), a.duration))
        .collect();
    list.sort();
    list
}

/// The effects of `after` are those of `before`, with the same time left. A game hour may
/// pass between the two saves; it then counts once for each effect.
fn same_time_left(problems: &mut Problems, what: &str, before: &Save, after: &Save) {
    let (before, after) = (timed(before), timed(after));
    let keys = |list: &[Timed]| list.iter().map(|e| e.0).collect::<Vec<_>>();
    if keys(&after) != keys(&before) {
        problems.same(&format!("{what}: effects"), keys(&after), keys(&before));
        return;
    }
    let passed: BTreeSet<i32> = before
        .iter()
        .zip(&after)
        .map(|(b, a)| i32::from(b.1) - i32::from(a.1))
        .collect();
    if passed.len() > 1 || passed.iter().any(|hours| !(0..=1).contains(hours)) {
        problems.same(&format!("{what}: time left"), after, before);
    }
}

/// The character of [`WAYS`] that leaves with `out` and logs in again, and the others.
fn ways_of(out: Out) -> (&'static str, Vec<(&'static str, Back)>) {
    let ways = WAYS.iter().filter(|w| w.1 == out);
    let again = ways.clone().find(|w| w.2 == Back::Again).unwrap().0;
    let others = ways.filter(|w| w.2 != Back::Again).map(|w| (w.0, w.2));
    (again, others.collect())
}

/// An exit south from `room` to [`TRAP_ROOM`].
fn exit_to_trap(room: &str) -> String {
    let end = room.rfind("\nS\n").expect("a room ends with S") + 1;
    format!(
        "{}D2\n~\n~\n0 -1 {TRAP_ROOM}\n{}",
        &room[..end],
        &room[end..]
    )
}

/// These rooms are beaches. Closing the exits keeps soldiers out, but
/// leaves players with as few as one hit point exposed to lightning.
fn sheltered(label: &str, rooms: &[i32]) -> World {
    let world = quiet_world(label);
    for &number in rooms {
        edit(&world, "tinyworld.wld", number, |room| {
            with_flag(room, RoomFlags::INDOORS)
        });
    }
    world
}

fn with_flag(room: &str, flag: RoomFlags) -> String {
    let mut lines: Vec<String> = room.lines().map(str::to_owned).collect();
    let at = lines
        .iter()
        .position(|l| l == "~")
        .expect("the end of the description")
        + 1;
    let mut fields: Vec<&str> = lines[at].split(' ').collect();
    let flags = format!("{}", fields[1].parse::<i64>().unwrap() | flag.0);
    fields[1] = &flags;
    lines[at] = fields.join(" ");
    lines.join("\n") + "\n"
}

/// Back in the game from the menu. After `quit`, renting or checking in, 1 or 6 gives what 0
/// and a new login give: each saved effect once with the time it had left, the same items, and
/// the next save the same; a spell kept up with the god's mana has ended. What came back wears
/// off as ever. What brings the effects back reaches no other character: not the next one on a
/// new connection, nor one made again after a delete. A save that cannot be read any more is
/// refused and left alone.
fn back_from_menu(case: &Case) -> Vec<String> {
    let mut problems = Problems {
        seed: case.seed,
        found: Vec::new(),
    };
    let world = sheltered("menu", &[QUIET_ROOM]);
    save_god(&world, &case.base);
    // The god keeps armor up on them, so none of their own effects is armor.
    let with: Vec<Affect> = case.with.iter().filter(|a| a.kind != 1).cloned().collect();
    case.save(&world, TWIN, |_| {});
    let names = WAYS.iter().map(|w| w.0);
    for name in names.chain([LEFT, OTHER, DELETED, DAMAGED, WAITING]) {
        case.save(&world, name, |save| {
            save.affects = with.clone();
            save.points.gold = 10_000_000; // for the rent
        });
    }
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE_US));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let mut god = enter(&server, GOD);
    god.send(format!("load mobile {RECEPTIONIST}"));
    god.expect("You load");
    let mut twin = enter(&server, TWIN);

    // Out with a spell kept up, and back.
    let mut clients: Vec<Client> = WAYS
        .iter()
        .map(|(name, _, _)| {
            let mut client = enter(&server, name);
            god.send(format!("cast 'armor' {name}"));
            god.expect("Ok.");
            client.expect("You feel less vulnerable now.");
            client
        })
        .collect();
    for (client, &(name, out, back)) in clients.iter_mut().zip(&WAYS) {
        client.send(out.command());
        client.expect("Pick one: ");
        let left = load(&world, name);
        match back {
            Back::One => client.enter_game(),
            Back::Six => six(client),
            Back::Again => {
                hang_up_at_menu(client);
                *client = enter(&server, name);
            }
        }
        let what = format!("{out:?}, then {back:?}: the save on coming back");
        same_time_left(&mut problems, &what, &left, &load(&world, name));
    }
    let with_effects = stat(&mut god, TWIN).plus(&applies(&with), &spell_names(&with));
    for out in Out::ALL {
        let (again, others) = ways_of(out);
        let expected = stat(&mut god, again);
        let what = format!("{out:?}, then Again: stat");
        problems.same(&what, expected.clone(), with_effects.clone());
        for (name, back) in others {
            let what = format!("{out:?}, then {back:?}: stat, against a new login");
            problems.same(&what, stat(&mut god, name), expected.clone());
        }
    }
    for client in &mut clients {
        client.leave();
    }
    for out in Out::ALL {
        let (again, others) = ways_of(out);
        let expected = kept(&load(&world, again));
        for (name, back) in others {
            let what = format!("{out:?}, then {back:?}: the next save, against a new login");
            problems.same(&what, kept(&load(&world, name)), expected.clone());
        }
    }

    // Another character, on a new connection after one left the menu.
    let mut left = enter(&server, LEFT);
    left.send("quit");
    left.expect("Pick one: ");
    hang_up_at_menu(&mut left);
    let before = load(&world, OTHER);
    let mut other = enter(&server, OTHER);
    let expected = stat(&mut god, TWIN).plus(&applies(&with), &spell_names(&with));
    let what = "a new login after another left the menu";
    problems.same(&format!("{what}: stat"), stat(&mut god, OTHER), expected);
    same_time_left(&mut problems, what, &before, &load(&world, OTHER));
    other.leave();

    // A character deleted at the menu and made again.
    let mut deleted = enter(&server, DELETED);
    deleted.send("quit");
    deleted.expect("Pick one: ");
    deleted.send("5");
    deleted.expect("delete your character");
    deleted.send("y");
    assert!(!deleted.is_open(PATIENCE), "still connected after a delete");
    let mut made = server.connect();
    made.create(DELETED, PASSWORD);
    made.enter_game();
    let what = "deleted at the menu and made again";
    problems.same(
        &format!("{what}: effects"),
        stat(&mut god, DELETED).spells,
        Vec::new(),
    );
    made.leave();
    let saved = listed(&load(&world, DELETED).affects);
    problems.same(&format!("{what}: effects in the save"), saved, Vec::new());

    // What came back wears off as well, and leaves nothing behind.
    case.save(&world, SHORT, |save| save.affects = case.short.clone());
    let mut short = enter(&server, SHORT);
    short.send("quit");
    short.expect("Pick one: ");
    short.enter_game();
    let s = worn_off(&mut god, SHORT, || {});
    let what = "worn off after coming back: stat";
    problems.same(what, s, stat(&mut god, TWIN));
    short.leave();

    // Time at the menu does not heal, even with a save that says an hour at an inn.
    let mut waiting = enter(&server, WAITING);
    waiting.send("quit");
    waiting.expect("Pick one: ");
    let mut save = load(&world, WAITING);
    save.points.hit = 1;
    save.in_room = 3001;
    save.logon -= 3_600;
    fs::write(world.save_path(WAITING), save.encode()).unwrap();
    waiting.enter_game();
    let healed = waiting
        .transcript()
        .contains("You recovered while you rested.");
    problems.same("healed at the menu", healed, false);
    waiting.leave();

    // A save cut off in its player part: playing on would lose what it still holds.
    let mut damaged = enter(&server, DAMAGED);
    damaged.send("quit");
    damaged.expect("Pick one: ");
    let path = world.save_path(DAMAGED);
    let whole = fs::read(&path).unwrap();
    let cut = &whole[..100];
    fs::write(&path, cut).unwrap();
    damaged.send("1");
    damaged.expect("file cannot be read");
    assert!(!damaged.is_open(PATIENCE), "still connected, with no save");
    problems.same("a damaged save", fs::read(&path).unwrap(), cut.to_vec());
    let logged = world.log().contains("Cannot read the player file of");
    problems.same("a damaged save: noted in the log", logged, true);

    twin.leave();
    god.leave();
    stop(server, &mut problems);
    keep_if_wrong(world, problems, case.describe())
}

/// The god kills `name`, and has seen it when this returns: the save is made by then.
fn kill(god: &mut Client, name: &str) {
    god.send(format!("kill {name}"));
    god.expect("to pieces!");
}

/// `name` dies, and is at the menu, unless its line is down.
fn die(god: &mut Client, client: &mut Client, name: &str, death: Death) {
    match death {
        Death::Killed => kill(god, name),
        Death::Trap => client.send("south"),
        Death::Fought => client.send("hit dummy"),
        Death::LinkDead => {
            client.hang_up();
            god.expect("has lost");
            kill(god, name);
            return;
        }
        Death::Melted => {
            // One try in ten fails, because no skill counts for more than 90.
            loop {
                client.send("melt");
                match client.wait_for(&["lose your concentration", "formless pool!"], PATIENCE) {
                    Some((0, _)) => {}
                    Some(_) => break,
                    None => panic!("no pool:\n{}", tail(&client.transcript(), 25)),
                }
            }
            kill(god, name);
        }
    }
    client.expect("Pick one: ");
}

/// Once dead, a character has no effects: not in the save that the death makes, nor in the
/// game, whether it comes back from the menu with 1 or 6 or logs in again, also after a
/// restart, nor in the next save. Its items stay in the corpse or the room, so it is the same
/// as a twin that never had effects or items. The save is looked at before anything is chosen
/// at the menu, because the save of a character that comes back with 1 or 6 has no effects
/// whatever the death left. When that save cannot be written, the last one stays as it is, and so
/// do they, in the game.
fn death_ends_effects(case: &Case) -> Vec<String> {
    let mut problems = Problems {
        seed: case.seed,
        found: Vec::new(),
    };
    // A kill dispels magic, which ends some spells and leaves others: each character has both.
    // Nothing makes one immune or protects its life, or it could not lose the fight.
    let protects = |location: u8, modifier: i32, flags: i32| match location {
        M_IMMUNE => true,
        SPELL => modifier & LIFE_PROTECTION != 0,
        AFF2 => false,
        _ => flags & LIFE_PROTECTION != 0,
    };
    let mut with = [&case.with[..], &case.dispelled, &case.not_dispelled].concat();
    with.retain(|a| !protects(a.location, a.modifier, a.bitvector));
    let world = sheltered("death", &[QUIET_ROOM, ARENA]);
    edit(&world, "tinyworld.wld", ARENA, exit_to_trap);
    edit(&world, "tinyworld.wld", TRAP_ROOM, |room| {
        with_flag(room, RoomFlags::DEATH)
    });
    edit(&world, "tinyworld.mob", DUMMY, |m| dummy(m, 0, DEADLY));
    save_god(&world, &case.base);
    let mortal = |save: &mut Save| {
        // Can melt.
        save.class |= 256;
        save.level[8] = 1;
        save.max_level[8] = 1;
        save.skills.resize(save.skills.len().max(MELT + 1), (0, 0));
        save.skills[MELT] = (90, 0);
        save.points.max_mana = 200;
        save.points.mana = 200;
        // Enough to walk into the trap, also with an effect that takes some away.
        save.points.max_move = 200;
        save.points.moves = 200;
        save.wimpy = 0;
        for slot in save.objects.iter_mut().flat_map(|o| &mut o.affects) {
            if protects(slot.0 as u8, slot.1, 0) {
                *slot = (0, 0);
            }
        }
    };
    case.save(&world, NAKED, |save| {
        mortal(save);
        save.objects.clear();
    });
    let deaths = DEATHS.iter().map(|&(name, death, _)| (name, death));
    for (name, death) in deaths.chain([RESTARTED, UNSAVED].map(|name| (name, Death::Killed))) {
        case.save(&world, name, |save| {
            mortal(save);
            save.affects = with.clone();
            if matches!(death, Death::Trap | Death::Fought) {
                save.home = ARENA;
            }
        });
    }
    let launch = || {
        let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE_US));
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        server
    };
    let server = launch();
    let mut god = enter(&server, GOD);
    let mut naked = enter(&server, NAKED);
    let expected = stat(&mut god, NAKED);
    let twin = load(&world, NAKED);
    let saved_as_twin = |problems: &mut Problems, what: &str, name: &str| {
        let save = load(&world, name);
        let effects = format!("{what}: effects in the save");
        problems.same(&effects, listed(&save.affects), Vec::new());
        let rest = |save: &Save| (changeable(save), worn(save));
        problems.same(&format!("{what}: the save"), rest(&save), rest(&twin));
    };
    for (name, death, back) in DEATHS {
        let mut client = enter(&server, name);
        if death == Death::Killed {
            client.send("quit");
            client.expect("Pick one: ");
            client.enter_game();
        }
        let before = stat(&mut god, name).spells;
        let mut spells = spell_names(&with);
        spells.sort();
        problems.same(&format!("{death:?}: before it"), before, spells);
        die(&mut god, &mut client, name, death);
        saved_as_twin(&mut problems, &format!("{death:?} ({name})"), name);
        match back {
            Back::One => client.enter_game(),
            Back::Six => six(&mut client),
            Back::Again => {
                hang_up_at_menu(&mut client);
                client = enter(&server, name);
            }
        }
        let what = format!("{death:?}, then {back:?}");
        let live = stat(&mut god, name);
        problems.same(&format!("{what}: stat"), live, expected.clone());
        client.leave();
        saved_as_twin(&mut problems, &format!("{what}, and out again"), name);
    }

    // The save fails. The last one stays, from before the death, and they do not get to the menu,
    // where 1 would give back what is in it. They are in the game as after a death and a 1.
    let mut unsaved = enter(&server, UNSAVED);
    let path = world.save_path(UNSAVED);
    let before = fs::read(&path).unwrap();
    let in_the_way = path.with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();
    kill(&mut god, UNSAVED);
    unsaved.expect("The game cannot store you.");
    let what = "a death whose save fails";
    let same = fs::read(&path).unwrap() == before;
    problems.same(&format!("{what}: the last save is unchanged"), same, true);
    let logged = world
        .log()
        .contains(&format!("Can't create players.d/p/{UNSAVED}.tmp"));
    problems.same(&format!("{what}: noted in the log"), logged, true);
    fs::remove_dir(&in_the_way).unwrap();
    let live = stat(&mut god, UNSAVED);
    problems.same(&format!("{what}: stat"), live, expected.clone());
    unsaved.leave();
    saved_as_twin(&mut problems, &format!("{what}, and out"), UNSAVED);

    // A restart with the dead still at the menu.
    let mut restarted = enter(&server, RESTARTED);
    die(&mut god, &mut restarted, RESTARTED, Death::Killed);
    naked.leave();
    god.leave();
    stop(server, &mut problems);
    saved_as_twin(&mut problems, "stopped after a death", RESTARTED);
    let server = launch();
    let mut god = enter(&server, GOD);
    let mut restarted = enter(&server, RESTARTED);
    let live = stat(&mut god, RESTARTED);
    problems.same("a death, then a restart: stat", live, expected);
    restarted.leave();
    saved_as_twin(&mut problems, "a restart, and out again", RESTARTED);
    god.leave();
    stop(server, &mut problems);
    keep_if_wrong(world, problems, case.describe())
}

/// Stop the server, and note it if it had ended by itself.
fn stop(mut server: Server, problems: &mut Problems) {
    if server.ended().is_some() {
        let log = tail(&server.world.log(), 20);
        problems.found.push(format!("the server ended:\n{log}"));
    } else {
        server.stop();
    }
}

/// Delete the world if all went well; otherwise keep it, and say what the case was.
fn keep_if_wrong(world: World, mut problems: Problems, describe: String) -> Vec<String> {
    if problems.found.is_empty() {
        world.delete();
    } else {
        problems.found.push(describe);
    }
    problems.found
}

/// What gives a flag to a character of [`Givers`], besides its race.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Giver {
    Effect(usize),
    Item(usize),
}

/// The five sets of bits that effects and items give, and the race for the first two.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Set {
    Aff,
    Aff2,
    /// Resistant.
    Immune,
    /// Immune.
    MImmune,
    Susceptible,
}

impl Set {
    /// Where an effect or an item gives bits of this set, in its modifier.
    fn location(self) -> u8 {
        match self {
            Set::Aff => SPELL,
            Set::Aff2 => SPELL2,
            Set::Immune => IMMUNE,
            Set::MImmune => M_IMMUNE,
            Set::Susceptible => SUSC,
        }
    }

    /// The bits of this set that a race gives. No race gives any of the last three.
    fn natural(self, race: Race) -> u32 {
        match self {
            Set::Aff => race.1,
            Set::Aff2 => race.2,
            _ => 0,
        }
    }
}

/// What `stat` shows of the five sets.
type Sets = (BTreeSet<String>, BTreeSet<String>, [BTreeSet<String>; 3]);

/// A character with two effects and two worn items that give one bit, another one, or both,
/// all of one [`Set`]. The other bit comes from at least two of them. In the first two sets
/// the race gives the one bit; in the others, which no race gives, the one bit comes only
/// from the effects and items.
struct Givers {
    name: String,
    race: Race,
    set: Set,
    /// The effects and the items, each with the flags it gives.
    effects: Vec<(Affect, u32)>,
    items: Vec<(Object, u32)>,
    /// The order in which they are meant to end or come off.
    order: Vec<Giver>,
}

impl Givers {
    fn new(g: &mut Source, race: Race, set: Set, name: String) -> Givers {
        let natural = set.natural(race);
        let (own, safe): (Vec<u32>, &[u32]) = match set {
            Set::Aff | Set::Aff2 => {
                let own = (0..32).filter(|b| natural & (1 << b) != 0).collect();
                (own, if set == Set::Aff { AFF_SAFE } else { AFF2_SAFE })
            }
            _ => ((0..IMMUNITIES).collect(), &[]),
        };
        let flag = 1u32 << *g.pick(&own);
        let others: Vec<u32> = match set {
            Set::Aff | Set::Aff2 => safe.to_vec(),
            _ => (0..IMMUNITIES).collect(),
        };
        let others: Vec<u32> = others
            .into_iter()
            .filter(|b| (natural | flag) & (1 << b) == 0)
            .collect();
        let other = 1u32 << *g.pick(&others);
        let gives = loop {
            let gives: Vec<u32> = (0..4)
                .map(|_| *g.pick(&[flag, other, flag | other]))
                .collect();
            if gives.iter().filter(|b| *b & other != 0).count() >= 2 {
                break gives;
            }
        };
        let mut order = vec![
            Giver::Effect(0),
            Giver::Effect(1),
            Giver::Item(0),
            Giver::Item(1),
        ];
        for i in (1..order.len()).rev() {
            order.swap(i, g.index(i + 1));
        }
        // The effect that is to end first lasts one game hour, the other three.
        let first = order.iter().find_map(|giver| match giver {
            Giver::Effect(e) => Some(*e),
            Giver::Item(_) => None,
        });
        let kinds: Vec<(i16, &str)> = DISPELLED
            .iter()
            .chain(NOT_DISPELLED)
            .copied()
            .filter(|(kind, _)| *kind != 29)
            .collect();
        let one = g.index(kinds.len());
        let mut two = g.index(kinds.len() - 1);
        if two >= one {
            two += 1;
        }
        let effects = [one, two]
            .iter()
            .enumerate()
            .map(|(e, &kind)| {
                let bits = gives[e];
                // The first two sets can also come in the flags of an effect.
                let (location, modifier, bitvector) = match (set, g.bool()) {
                    (Set::Aff, false) => (*g.pick(NOTHING), g.int(-3..=3), bits as i32),
                    (Set::Aff2, false) => (AFF2, 0, bits as i32),
                    _ => (set.location(), bits as i32, 0),
                };
                let affect = Affect {
                    kind: kinds[kind].0,
                    duration: if first == Some(e) { 1 } else { 3 },
                    modifier,
                    location,
                    bitvector,
                };
                (affect, bits)
            })
            .collect();
        let mut places: Vec<i16> = (1..=15).collect();
        let items = (0..2)
            .map(|i| {
                let bits = gives[2 + i];
                let mut affects = [(0i16, 0i32); 5];
                affects[0] = (i16::from(set.location()), bits as i32);
                let object = Object {
                    vnum: *g.pick(&[1, 8, 13]),
                    type_flag: 12,
                    wear_flags: 1,
                    weight: 1,
                    durability: 100,
                    name: format!("thing{i}").into_bytes(),
                    short: format!("a thing {i}").into_bytes(),
                    description: b"A thing lies here.".to_vec(),
                    position: places.remove(g.index(places.len())),
                    ident: i as i16 + 1,
                    affects,
                    ..Object::default()
                };
                (object, bits)
            })
            .collect();
        Givers {
            name,
            race,
            set,
            effects,
            items,
            order,
        }
    }

    fn save(&self, world: &World, g: &mut Source) {
        let mut save = named(character(g), &self.name);
        save.race = self.race.0;
        save.home = QUIET_ROOM;
        save.flags = 0;
        save.aliases.clear();
        save.conditions = [0, 24, 24];
        save.objects = self.items.iter().map(|(o, _)| o.clone()).collect();
        save.affects = self.effects.iter().map(|(a, _)| a.clone()).collect();
        fs::write(world.save_path(&self.name), save.encode()).unwrap();
    }

    /// The bits of the race, the effects that `stat` lists, and the items still worn.
    fn expected(&self, spells: &[String], worn: [bool; 2]) -> Sets {
        let mut bits = 0;
        for (affect, gives) in &self.effects {
            if spells.contains(&spell_names(std::slice::from_ref(affect))[0]) {
                bits |= gives;
            }
        }
        for (i, (_, gives)) in self.items.iter().enumerate() {
            if worn[i] {
                bits |= gives;
            }
        }
        let names = names();
        let mut sets: Sets = (
            bit_names(self.race.1, &names.aff),
            bit_names(self.race.2, &names.aff2),
            Default::default(),
        );
        let (set, list) = match self.set {
            Set::Aff => (&mut sets.0, &names.aff),
            Set::Aff2 => (&mut sets.1, &names.aff2),
            Set::Immune => (&mut sets.2[0], &names.immunity),
            Set::MImmune => (&mut sets.2[1], &names.immunity),
            Set::Susceptible => (&mut sets.2[2], &names.immunity),
        };
        set.extend(bit_names(bits, list));
        sets
    }

    fn describe(&self) -> String {
        let effects: Vec<_> = self
            .effects
            .iter()
            .map(|(a, bits)| (a.kind, a.location, *bits))
            .collect();
        let items: Vec<_> = self
            .items
            .iter()
            .map(|(o, bits)| (o.position, *bits))
            .collect();
        format!(
            "{} race {} {:?} effects (spell, location, bits) {effects:?} items (place, bits) \
             {items:?} order {:?}",
            self.name, self.race.0, self.set, self.order
        )
    }
}

/// One character of [`Givers`] in play.
struct Holder<'a> {
    givers: &'a Givers,
    client: Client,
    /// How far along `order` it is.
    step: usize,
    worn: [bool; 2],
    /// The order in which its givers did end or come off.
    happened: Vec<Giver>,
    /// How many looks found wrong flags.
    wrong: usize,
}

impl Holder<'_> {
    /// Check the flags that `stat` shows, and note the effects that have ended.
    fn look(&mut self, god: &mut Client, problems: &mut Problems, what: &str) -> Stat {
        let s = stat(god, &self.givers.name);
        for (e, (affect, _)) in self.givers.effects.iter().enumerate() {
            let listed = s
                .spells
                .contains(&spell_names(std::slice::from_ref(affect))[0]);
            if !listed && !self.happened.contains(&Giver::Effect(e)) {
                self.happened.push(Giver::Effect(e));
            }
        }
        let seen: Sets = (s.aff.clone(), s.aff2.clone(), s.immunities.clone());
        let expected = self.givers.expected(&s.spells, self.worn);
        if seen != expected {
            // The first is enough: the next looks see the same until something changes.
            if self.wrong == 0 {
                let (name, race) = (&self.givers.name, self.givers.race.0);
                problems.same(
                    &format!("{name} (race {race}), {what}: flags"),
                    seen,
                    expected,
                );
            }
            self.wrong += 1;
        }
        s
    }
}

/// Characters of these races and sets, on one server: each character's effects end and its
/// items come off in its own order, and its bits are checked after each.
fn flags_in_turn(seed: u64, kinds: &[(Race, Set)], first: usize) -> Vec<String> {
    let mut problems = Problems {
        seed,
        found: Vec::new(),
    };
    let g = &mut Source::new(seed, 30);
    let world = sheltered("flags", &[QUIET_ROOM]);
    save_god(&world, &character(g));
    let all: Vec<Givers> = kinds
        .iter()
        .enumerate()
        .map(|(i, &(race, set))| {
            let name = format!("propfl{}", (b'a' + (first + i) as u8) as char);
            Givers::new(g, race, set, name)
        })
        .collect();
    for givers in &all {
        givers.save(&world, g);
    }
    let mut server = world.launch(Build::Normal, |command| {
        World::hurry(command, PULSE_US);
        world.watch(command, Build::Normal);
    });
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let mut god = enter(&server, GOD);
    let mut holders: Vec<Holder> = all
        .iter()
        .map(|givers| Holder {
            givers,
            client: enter(&server, &givers.name),
            step: 0,
            worn: [true; 2],
            happened: Vec::new(),
            wrong: 0,
        })
        .collect();
    // Ask the server about the room they actually entered. A closed exit
    // alone does not keep a storm out.
    let first = &mut holders[0].client;
    first.send("weather");
    let weather = [
        "You have no feeling about the weather at all.",
        "The sky is ",
    ];
    let reply = first.wait_for(&weather, PATIENCE);
    assert_eq!(reply.map(|(at, _)| at), Some(0), "the room is outdoors");
    for holder in &mut holders {
        holder.look(&mut god, &mut problems, "with everything");
    }
    let mut hours = Hours::from_now(&mut god);
    'looks: while holders.iter().any(|h| h.step < h.givers.order.len()) {
        let late = hours.begun(&mut god) > WEARS_OFF;
        for holder in &mut holders {
            let Some(giver) = holder.givers.order.get(holder.step).copied() else {
                continue;
            };
            match giver {
                Giver::Item(i) => {
                    holder.client.send(format!("remove thing{i}"));
                    holder.client.expect("You stop using");
                    holder.worn[i] = false;
                    holder.happened.push(giver);
                    holder.look(&mut god, &mut problems, &format!("item {i} taken off"));
                    holder.step += 1;
                }
                Giver::Effect(_) => {
                    holder.look(&mut god, &mut problems, "while effects end");
                    if holder.happened.contains(&giver) {
                        holder.step += 1;
                    } else if late {
                        let what = format!("CONFORMANCE_SEED={seed}: {giver:?} did not end");
                        problems.found.push(what);
                        break 'looks;
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let describe: Vec<String> = holders
        .iter()
        .map(|h| {
            let (givers, happened, wrong) = (h.givers.describe(), &h.happened, h.wrong);
            format!("  {givers} happened {happened:?}, wrong in {wrong} looks")
        })
        .collect();
    for holder in holders {
        let mut client = holder.client;
        client.leave();
    }
    god.leave();
    stop(server, &mut problems);
    world.shows_commands("effects::a_flag_stays_while_something_gives_it");
    keep_if_wrong(
        world,
        problems,
        format!("CONFORMANCE_SEED={seed}:\n{}", describe.join("\n")),
    )
}

/// Flags that change nothing in a fight, for a monster.
const MOB_SAFE: &[u32] = &[3, 4, 5, 15, 16, 25, 30];

/// How a monster fights: its level, the roll it needs to hit, its armor, hit points and blows.
/// This one lasts and hardly hurts. A kill would save the killer, which puts their items on
/// again.
const HARMLESS: &str = "50 20 -30 30000 1d1+0";
/// And this one wins.
const DEADLY: &str = "50 -20 -30 30000 50d50+500";

/// A monster that starts no fight, with these flags of its own.
fn dummy(monster: &str, flags: u32, fights: &str) -> String {
    let mut lines: Vec<String> = monster.lines().map(str::to_owned).collect();
    lines[1] = "dummy~".into();
    lines[2] = "a dummy~".into(); // what `stat` calls it
    let at = lines.iter().position(|l| l.contains(" A ")).unwrap();
    lines[at] = format!("2 {flags} 0 A 1"); // stays where it is
    lines[at + 1] = fights.into();
    lines.join("\n") + "\n"
}

/// The monster with these resistances, immunities and susceptibilities.
fn with_immunities(monster: &str, bits: [u32; 3]) -> String {
    let mut lines: Vec<String> = monster.lines().map(str::to_owned).collect();
    let at = lines.iter().position(|l| l.contains(" A ")).unwrap() + 3;
    let words: Vec<i32> = lines[at]
        .split_whitespace()
        .map(|w| w.parse().unwrap())
        .collect();
    // Three more numbers follow a sex that is higher by 3.
    let [resistant, immune, susceptible] = bits;
    lines[at] = format!(
        "{} {} {} {resistant} {immune} {susceptible}",
        words[0],
        words[1],
        words[2] % 3 + 3
    );
    lines.join("\n") + "\n"
}

/// Invisible by a spell and by a ring, a character attacks: it shows itself, and stays
/// visible when another item comes off and when another effect ends, with no save in between.
/// A save then does what it always did: it takes the items off and puts them on again
/// (`write_player`), so the ring hides its wearer again. A third ring, which stays on, gives
/// bits of the four other sets, and all five are checked each time. Before that, a monster puts on
/// an item that gives a flag of its own, another one, and the resistance, immunity and
/// susceptibility that it has: when the item comes off, only the other flag goes (patch 0085).
fn invisibility_stays_off(seed: u64) -> Vec<String> {
    let mut problems = Problems {
        seed,
        found: Vec::new(),
    };
    let g = &mut Source::new(seed, 30);
    let world = sheltered("invisible", &[ARENA]);
    let own = 1u32 << *g.pick(MOB_SAFE);
    let given = loop {
        let bit = 1u32 << *g.pick(MOB_SAFE);
        if bit != own {
            break bit;
        }
    };
    let immunities = [(); 3].map(|()| 1u32 << g.int(0..IMMUNITIES));
    edit(&world, "tinyworld.mob", DUMMY, |monster| {
        with_immunities(&dummy(monster, own, HARMLESS), immunities)
    });
    save_god(&world, &character(g));
    let invisible = 1 << 1;
    let other = 1u32 << *g.pick(AFF_SAFE);
    let name = "propfv";
    let mut save = named(character(g), name);
    save.race = 0;
    save.home = ARENA;
    save.points.max_hit = 30_000;
    save.points.hit = 30_000;
    save.flags = 0;
    save.aliases.clear();
    save.conditions = [0, 24, 24];
    let item = |i: usize, position: i16, bits: u32| Object {
        vnum: 1,
        type_flag: 9, // armor: a hard blow makes scraps of anything else that somebody wears
        wear_flags: 1 | 2, // taken, and worn on a finger
        weight: 1,
        durability: 100,
        name: format!("thing{i}").into_bytes(),
        short: format!("a thing {i}").into_bytes(),
        description: b"A thing lies here.".to_vec(),
        position,
        ident: i as i16 + 1,
        affects: [
            (i16::from(SPELL), bits as i32),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
        ],
        ..Object::default()
    };
    // A ring with a bit of each of the other four sets, which stays on.
    let aff2 = 1u32 << *g.pick(AFF2_SAFE);
    let mut more = item(3, 2, 0);
    more.affects = [
        (i16::from(SPELL2), aff2 as i32),
        (i16::from(IMMUNE), immunities[0] as i32),
        (i16::from(M_IMMUNE), immunities[1] as i32),
        (i16::from(SUSC), immunities[2] as i32),
        (0, 0),
    ];
    let mut for_monster = item(2, -1, own | given);
    for_monster.affects[1..4].copy_from_slice(&more.affects[1..4]);
    // A ring of invisibility, something else, that ring, and a ring for the monster.
    save.objects = vec![item(0, 1, invisible), item(1, 3, other), more, for_monster];
    save.affects = vec![
        Affect {
            kind: 29, // invisibility
            duration: 100,
            modifier: 0,
            location: NONE,
            bitvector: invisible as i32,
        },
        Affect {
            kind: 3, // bless, which ends later
            duration: 3,
            modifier: 1,
            location: HITROLL,
            bitvector: 0,
        },
    ];
    fs::write(world.save_path(name), save.encode()).unwrap();

    let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE_US));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let mut god = enter(&server, GOD);
    let mut player = enter(&server, name);
    let names = names();
    let flags = |bits: u32| bit_names(bits, &names.aff);
    // All five sets, with these flags.
    let sets = |bits: u32| -> Sets {
        let immunities = immunities.map(|bits| bit_names(bits, &names.immunity));
        (flags(bits), bit_names(aff2, &names.aff2), immunities)
    };
    let seen = |s: &Stat| -> Sets { (s.aff.clone(), s.aff2.clone(), s.immunities.clone()) };
    player.send("give thing2 dummy");
    player.expect("You give");
    for (command, what, bits) in [
        ("wear", "a monster with a ring", own | given),
        ("remove", "a monster without the ring", own),
    ] {
        god.send(format!("force dummy {command} thing2"));
        god.expect("Ok.");
        let s = stat_by(&mut god, "dummy", "Name : a dummy [");
        problems.same(&format!("{what}: flags"), s.aff, flags(bits));
        let of_monster = sets(0).2;
        problems.same(&format!("{what}: immunities"), s.immunities, of_monster);
    }
    let before = stat(&mut god, name);
    problems.same("before the attack", seen(&before), sets(invisible | other));
    // The first blow shows the attacker (`appear`).
    player.send("kill dummy");
    let start = Instant::now();
    let s = loop {
        let s = stat(&mut god, name);
        if s.aff != before.aff || start.elapsed() > PATIENCE {
            break s;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    problems.same("after the attack", seen(&s), sets(other));
    if s.spells != ["bless"] {
        problems.found.push(format!(
            "CONFORMANCE_SEED={seed}: after the attack, effects {:?} instead of bless alone",
            s.spells
        ));
    }
    // The fight ends without a kill.
    god.send(format!("at {ARENA} purge dummy"));
    player.expect("disintegrates");
    player.send("remove thing1");
    player.expect("You stop using");
    let s = stat(&mut god, name);
    problems.same("another item taken off", seen(&s), sets(0));
    let s = worn_off(&mut god, name, || {});
    problems.same("another effect ended", seen(&s), sets(0));
    problems.same("another effect ended: effects", s.spells, Vec::new());
    player.send("save");
    player.expect("Saving.");
    // As today: what the race, the effects and every worn item give, the ring's flag too.
    let s = stat(&mut god, name);
    problems.same("after a save", seen(&s), sets(invisible));
    player.leave();
    god.leave();
    stop(server, &mut problems);
    keep_if_wrong(
        world,
        problems,
        format!(
            "CONFORMANCE_SEED={seed}: other flag {other:#x}, the third ring {aff2:#x} {immunities:x?}"
        ),
    )
}

/// After `quit` or renting, 1 or 6 at the menu gives the same character as 0, a new
/// connection, a login and 1. See [`back_from_menu`].
#[test]
fn coming_back_from_the_menu_is_a_new_login() {
    let seed = seed();
    let cases: Vec<Case> = (0..2).map(|i| Case::new(seed + i)).collect();
    let jobs = cases
        .iter()
        .map(|case| Box::new(move || back_from_menu(case)) as Box<dyn FnOnce() -> _ + Send + '_>)
        .collect();
    let found: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// After a death nothing brings an effect back. See [`death_ends_effects`]. A death dispels also what
/// some races are born with, and they have it again as soon as they are back.
#[test]
fn a_death_ends_every_effect() {
    let seed = seed();
    let dispelled = |race: &Race| {
        let of = |bits: u32, list: &[u32]| list.iter().any(|bit| bits & (1 << bit) != 0);
        of(race.1, AFF_DISPELLED) || of(race.2, AFF2_DISPELLED)
    };
    let cases = [Case::of(seed, dispelled), Case::new(seed + 1)];
    let jobs = cases
        .iter()
        .map(|case| {
            Box::new(move || death_ends_effects(case)) as Box<dyn FnOnce() -> _ + Send + '_>
        })
        .collect();
    let found: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// When an effect ends or an item comes off, a bit goes only if nothing else gives it: the
/// race, another effect or another item. Every race with flags of its own, and each of the
/// three sets of resistances, immunities and susceptibilities, in three servers. A flag that
/// the game takes away on purpose does not come back.
#[test]
fn a_flag_stays_while_something_gives_it() {
    let seed = seed();
    let g = &mut Source::new(seed, 30);
    let flagged = RACES.iter().filter(|r| r.1 | r.2 != 0);
    let mut kinds: Vec<(Race, Set)> = flagged
        .map(|&race| (race, if race.1 != 0 { Set::Aff } else { Set::Aff2 }))
        .collect();
    for set in [Set::Immune, Set::MImmune, Set::Susceptible] {
        kinds.push((*g.pick(RACES), set));
    }
    let thirds: Vec<(usize, &[(Race, Set)])> = kinds
        .chunks(kinds.len().div_ceil(3))
        .scan(0, |first, chunk| {
            let at = *first;
            *first += chunk.len();
            Some((at, chunk))
        })
        .collect();
    let mut jobs: Vec<Box<dyn FnOnce() -> Vec<String> + Send + '_>> = thirds
        .into_iter()
        .enumerate()
        .map(|(i, (first, chunk))| {
            Box::new(move || flags_in_turn(seed + i as u64, chunk, first))
                as Box<dyn FnOnce() -> _ + Send + '_>
        })
        .collect();
    jobs.push(Box::new(move || invisibility_stays_off(seed)));
    let found: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}
