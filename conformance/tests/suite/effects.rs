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

use std::collections::BTreeSet;
use std::fs;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::side_by_side;
use crate::sweep::{QUIET_ROOM, quiet_world};
use conformance::compile::{self, Build};
use conformance::playable::{PASSWORD, character, named, now};
use conformance::save::{Affect, Object, Save};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;

/// Servers, each with its own race and characters.
const CASES: u64 = 3;
/// A pulse of 5 ms: a game hour, after which effects count down, then takes 1.5 seconds.
const PULSE_US: u32 = 5_000;
const PATIENCE: Duration = Duration::from_secs(20);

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

/// The races a player can have (`playerraces` in char_create.c), with the flags that
/// `reset_char` gives each: (number, flags, second flags).
const RACES: &[(i16, u32, u32)] = &[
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
    match std::env::var("CONFORMANCE_SEED") {
        Ok(seed) => seed.parse().expect("CONFORMANCE_SEED is a number"),
        Err(_) => now() as u64,
    }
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
    race: (i16, u32, u32),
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
        let g = &mut Source::new(seed, 30);
        let race = *g.pick(RACES);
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

const PAGER: &str = "*** Press return to continue / Any other key to exit ***";

/// Everything `stat` says about someone, over as many pages as it takes. The god's prompt,
/// "R:531 I:0 s> ", ends it.
fn stat(god: &mut Client, name: &str) -> Stat {
    let mut title = name.to_owned();
    title[..1].make_ascii_uppercase();
    let header = format!("Name : {title} ");
    god.send(format!("stat {name}"));
    let mut text = String::new();
    loop {
        let Some((i, seen)) = god.wait_for(&[PAGER, "s> "], PATIENCE) else {
            panic!("stat {name}:\n{}", tail(&god.transcript(), 40));
        };
        text += &seen;
        if i == 0 {
            god.send("");
        } else if let Some(at) = text.find(&header) {
            // The pager's question runs into the next page.
            return Stat::parse(&text[at..].replace(PAGER, "\n"));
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
    let world = quiet_world("effects");
    case.save(&world, GOD, |save| {
        save.objects.clear();
        save.trust = 9;
        save.god_info = [1, -1]; // position, and every command group
        // Every class, so that it casts at level 40.
        save.class = 0x7ff;
        save.level = [0; 16];
        save.level[..11].fill(40);
        save.max_level = save.level;
        save.points.max_mana = 5_000;
        save.points.mana = 5_000;
    });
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

    let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE_US));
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
    let start = Instant::now();
    let worn_off = loop {
        let s = stat(&mut god, SHORT);
        if s.spells.is_empty() || start.elapsed() > Duration::from_secs(40) {
            break s;
        }
        short.send("save");
        short.expect("Saving.");
        std::thread::sleep(Duration::from_millis(500));
    };
    problems.same("worn off: stat", worn_off, stat(&mut god, TWIN));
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
        world.delete();
    } else {
        problems.found.push(case.describe());
    }
    problems.found
}

/// Generated effects on many places and with many flags, several at once, on three races,
/// with and without equipment.
#[test]
#[ignore = "saved effects lose what they change at login: the second read of the save \
            calls reset_char (compat/README.md, waiting for patch 0059)"]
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
