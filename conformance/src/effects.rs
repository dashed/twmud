//! What effects and worn items do to a character in the C++ server, step by step, through
//! `drive/effects.c`. The head of that file has the requests.

pub mod rust;

use std::path::{Path, PathBuf};
use std::process::Command;

use game::effects::change::Flags;
use game::effects::numbers::{Numbers, Strength};
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use game::world::template::Immunity;

use crate::drive::{Program, numbers};
use rules::abilities::CutAbilities;

/// An effect that is in the list of a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    /// The number of the spell or skill.
    pub of: i16,
    pub hours: i16,
    pub by: i64,
    /// `APPLY_*` in structs.h.
    pub on: i8,
    pub flags: i64,
    pub mana: i32,
    pub bonus: i32,
    pub caster: bool,
    /// A procedure ends it, and not the time.
    pub until_ended: bool,
    /// Pulses until its timer goes off.
    pub due: u32,
}

impl Listed {
    fn read(words: &[i64]) -> Listed {
        let &[
            of,
            hours,
            by,
            on,
            flags,
            mana,
            bonus,
            caster,
            until_ended,
            due,
        ] = words
        else {
            panic!("an effect of {words:?}");
        };
        Listed {
            of: of.try_into().unwrap(),
            hours: hours.try_into().unwrap(),
            by,
            on: on.try_into().unwrap(),
            flags,
            mana: mana.try_into().unwrap(),
            bonus: bonus.try_into().unwrap(),
            caster: caster != 0,
            until_ended: until_ended != 0,
            due: due.try_into().unwrap(),
        }
    }
}

/// The character after a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// What they have read since the last step.
    pub text: String,
    /// What the log got of effects that wore off.
    pub log: Vec<String>,
    /// All that an effect can change, in the order in which the driver prints them.
    pub numbers: Vec<i64>,
    /// The abilities as they count: see [`counted`].
    pub counted: [u8; 8],
    /// `AFF_*`, `AFF2_*`, resistances, immunities and susceptibilities.
    pub flags: [u64; 5],
    /// What each skill has been learned to, for those that are not 0.
    pub skills: Vec<(usize, u8)>,
    /// Of the other one, who pays for spells.
    pub mana: i64,
    /// From the head of the list.
    pub effects: Vec<Listed>,
}

/// How many [`State::numbers`] there are.
const NUMBERS: usize = 25;

/// The abilities as they count, in the order in which the driver prints them.
pub fn counted(who: &CutAbilities) -> [u8; 8] {
    [
        who.strength(),
        who.strength_percent(),
        who.dexterity(),
        who.constitution(),
        who.intelligence(),
        who.wisdom(),
        who.charisma(),
        who.strength_step(),
    ]
}

fn unhex(hex: &str) -> Vec<u8> {
    let digits = hex.strip_prefix('-').unwrap_or(hex).as_bytes().chunks(2);
    digits
        .map(|two| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16).unwrap())
        .collect()
}

/// What the driver says after `counts`.
pub fn read_counted(line: &str) -> [u8; 8] {
    let numbers: Vec<u8> = line.split(' ').map(|n| n.parse().unwrap()).collect();
    numbers.try_into().unwrap()
}

impl State {
    /// The same as `game` has it.
    pub fn as_numbers(&self) -> Numbers {
        let n = &self.numbers;
        let byte = |place: usize| i8::try_from(n[place]).unwrap();
        let word = |place: usize| i16::try_from(n[place]).unwrap();
        let long = |place: usize| i32::try_from(n[place]).unwrap();
        Numbers {
            strength: Strength {
                points: byte(0),
                percent: word(1),
            },
            dexterity: byte(2),
            intelligence: byte(3),
            wisdom: byte(4),
            constitution: byte(5),
            charisma: byte(6),
            sex: byte(7),
            birth: n[8],
            weight: long(9),
            height: long(10),
            more_mana: word(11),
            most_hit_points: long(12),
            more_movement: word(13),
            armor: word(14),
            hit_bonus: word(15),
            damage_bonus: word(16),
            saving_throws: std::array::from_fn(|which| word(17 + which)),
            dice: byte(22),
            sides: byte(23),
            guild: long(24),
        }
    }

    /// The same as `game` has it.
    pub fn as_flags(&self) -> Flags {
        let [affected, more, resistant, immune, susceptible] = self.flags;
        let kinds = |bits: u64| Immunities(bits as u32);
        Flags {
            affected: AffectFlags(affected),
            more: MoreAffectFlags(more),
            immunity: Immunity {
                resistant: kinds(resistant),
                immune: kinds(immune),
                susceptible: kinds(susceptible),
            },
        }
    }

    fn read(lines: &[String]) -> State {
        let mut state = State::default();
        for line in lines {
            let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
            match kind {
                "text" => state.text = unhex(rest).into_iter().map(char::from).collect(),
                "log" => state
                    .log
                    .push(unhex(rest).into_iter().map(char::from).collect()),
                "state" => {
                    // Flags have a bit 63, so they are no i64.
                    let words: Vec<&str> = rest.split(' ').collect();
                    let (first, flags) = words.split_at(NUMBERS);
                    state.numbers = numbers(&first.join(" "));
                    let flags: Vec<u64> = flags.iter().map(|bits| bits.parse().unwrap()).collect();
                    state.flags = flags.try_into().unwrap();
                }
                "counts" => state.counted = read_counted(rest),
                "skills" => {
                    let all = numbers(rest);
                    let skill = |two: &[i64]| (two[0] as usize, u8::try_from(two[1]).unwrap());
                    state.skills = all.chunks(2).map(skill).collect();
                }
                "mana" => state.mana = rest.parse().unwrap(),
                "effect" => state.effects.push(Listed::read(&numbers(rest))),
                _ => panic!("what is {line}?"),
            }
        }
        state
    }
}

/// The C++ server's own functions, with one character and another who casts on them.
pub struct Server {
    program: Program,
    folder: PathBuf,
}

impl Server {
    /// `program` is `drive/effects.c`, built.
    pub fn new(program: &Path) -> Server {
        let folder = crate::scratch("effects");
        let program = Program::start(Command::new(program).arg(&folder));
        Server { program, folder }
    }

    /// The lines of an answer.
    pub fn lines(&mut self, request: &str) -> Vec<String> {
        self.program.lines(request)
    }

    /// Do this, and say what the character is like then.
    pub fn ask(&mut self, request: &str) -> State {
        State::read(&self.lines(request))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
