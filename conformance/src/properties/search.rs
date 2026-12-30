//! Ordered skills for the comparisons that concentrate on rare replies.
//! Keep the command table order, including any repeated skill.

use game::skills::feats::{Feat, feat};
use game::skills::{Skill, Targets};
use game::spells::working::{self, Doing};

use super::{Property, Ran, calls};

/// Whether it can be cast on a thing, by the list of the server.
pub fn takes_things(spell: Skill) -> bool {
    let targets = spell.terms().targets;
    [Targets::OBJ_INV, Targets::OBJ_ROOM, Targets::OBJ_EQUIP]
        .into_iter()
        .any(|things| targets.has(things))
}

/// It leaves an effect on somebody.
fn gives_somebody(doing: Doing) -> bool {
    matches!(
        doing,
        Doing::Gives(_) | Doing::Wards(_) | Doing::ForTheGroup(_)
    )
}

fn is_for_a_group(doing: Doing) -> bool {
    matches!(doing, Doing::ForTheGroup(_))
}

fn is_violent(spell: Skill) -> bool {
    spell.terms().targets.has(Targets::VIOLENT)
}

#[derive(Clone, Copy)]
pub struct Members {
    pub name: &'static str,
    has: fn(Skill, Doing) -> bool,
}

impl Members {
    pub fn has(self, spell: Skill) -> bool {
        working::doing(spell).is_some_and(|doing| (self.has)(spell, doing))
    }

    pub fn spells(self) -> Vec<Skill> {
        let all = Skill::ALL.iter().copied();
        all.filter(|spell| self.has(*spell)).collect()
    }
}

pub const HARM: Members = Members {
    name: "harm",
    has: |_, doing| matches!(doing, Doing::Harms(_)),
};

pub const GIFTS: Members = Members {
    name: "gifts",
    has: |spell, doing| gives_somebody(doing) && !is_for_a_group(doing) && !is_violent(spell),
};

pub const GIFTS_TO_A_GROUP: Members = Members {
    name: "gifts_to_a_group",
    has: |spell, doing| is_for_a_group(doing) && !is_violent(spell),
};

pub const CURSES: Members = Members {
    name: "curses",
    has: |spell, doing| gives_somebody(doing) && is_violent(spell),
};

pub const STORMS: Members = Members {
    name: "storms",
    has: |spell, _| matches!(spell, Skill::IceStorm | Skill::WindStorm | Skill::PoisonGas),
};

pub const THINGS: Members = Members {
    name: "things",
    has: |spell, _| takes_things(spell),
};

pub const MAKES: Members = Members {
    name: "makes",
    has: |_, doing| matches!(doing, Doing::Makes(_) | Doing::Creates | Doing::Locates),
};

pub const SONGS: Members = Members {
    name: "songs",
    has: |spell, _| {
        use Skill::*;
        const SUNG: [Skill; 11] = [
            Fly, Blur, Silence, Unweave, Paralyze, Sleep, Lullabye, Inspire, Slow, Haste, Despair,
        ];
        SUNG.contains(&spell)
    },
};

pub const UNDEAD_AND_WIND: Members = Members {
    name: "undead_and_wind",
    has: |spell, _| matches!(spell, Skill::Turn | Skill::Gust),
};

pub const HEALING: Members = Members {
    name: "healing",
    has: |_, doing| {
        matches!(
            doing,
            Doing::Heals(_)
                | Doing::ForTheGroup(Skill::Heal | Skill::CureLight)
                | Doing::Refreshes
                | Doing::GivesMana
                | Doing::TakesWounds
                | Doing::Drains
                | Doing::Feasts
                | Doing::Webs
                | Doing::Blesses
        )
    },
};

pub const ENDINGS: Members = Members {
    name: "endings",
    has: |_, doing| matches!(doing, Doing::Dispels | Doing::Unweaves | Doing::Reveals),
};

pub const MOVES: Members = Members {
    name: "moves",
    has: |_, doing| matches!(doing, Doing::Moves(_)),
};

pub const MOODS: Members = Members {
    name: "moods",
    has: |spell, _| {
        use Skill::*;
        matches!(spell, Fear | Terror | Calm | Friends | Charm)
    },
};

pub const SURROUNDINGS: Members = Members {
    name: "surroundings",
    has: |_, doing| matches!(doing, Doing::Unlocks | Doing::ChangesTheSky),
};

pub const COMPANY: Members = Members {
    name: "company",
    has: |_, doing| {
        use Doing::*;
        matches!(
            doing,
            Raises(_) | BringsBack | Conjures | Summons(_) | Assembles | Mounts
        )
    },
};

pub const FORMS: Members = Members {
    name: "forms",
    has: |_, doing| matches!(doing, Doing::Polymorphs | Doing::BecomesATree),
};

pub const COPIES: Members = Members {
    name: "copies",
    has: |_, doing| matches!(doing, Doing::Copies),
};

pub const ALL: [Members; 17] = [
    HARM,
    GIFTS,
    GIFTS_TO_A_GROUP,
    CURSES,
    STORMS,
    THINGS,
    MAKES,
    SONGS,
    UNDEAD_AND_WIND,
    HEALING,
    ENDINGS,
    MOVES,
    MOODS,
    SURROUNDINGS,
    COMPANY,
    FORMS,
    COPIES,
];

/// All that are in the table, with their commands.
fn feats() -> Vec<(Skill, &'static Feat, &'static str)> {
    let commands = game::commands::Command::all().filter_map(|command| {
        Some((
            Skill::of(command)?,
            feat(Skill::of(command)?)?,
            command.name(),
        ))
    });
    commands.collect()
}

pub type Offered = (Skill, Option<&'static Feat>, &'static str);

pub fn offered() -> Vec<Offered> {
    let feats = feats();
    let mut offered: Vec<_> = feats
        .iter()
        .map(|&(skill, feat, name)| (skill, Some(feat), name))
        .collect();
    offered.push((Skill::Cannibalize, None, "canibalize"));
    offered.push((Skill::GreaterGate, None, "ggate"));
    offered.push((Skill::LesserGate, None, "lgate"));
    offered.push((Skill::Scry, None, "scry"));
    offered
}

pub const ROUNDS: usize = 41;
pub const MORE: u64 = 300;

pub fn initial(count: usize) -> u64 {
    1_500.max(100 * u64::try_from(count).unwrap())
}

pub fn ids(skills: &[Skill]) -> Vec<u16> {
    skills.iter().map(|what| what.number()).collect()
}

pub fn label(name: &str, round: usize, of: &[u16]) -> String {
    format!("{name} round {round} for {of:?}")
}

#[derive(Clone, Copy)]
enum Series {
    Spells(Members),
    Skills,
}

impl Series {
    fn name(self) -> &'static str {
        match self {
            Self::Spells(group) => group.name,
            Self::Skills => "skills",
        }
    }

    fn test(self) -> String {
        match self {
            Self::Spells(group) => format!("spells::families::{}", group.name),
            Self::Skills => "feats::skills_do_what_they_do_in_the_server".into(),
        }
    }

    fn all(self) -> Vec<Skill> {
        match self {
            Self::Spells(group) => group.spells(),
            Self::Skills => offered().iter().map(|(what, ..)| *what).collect(),
        }
    }
}

fn series() -> impl Iterator<Item = Series> {
    ALL.map(Series::Spells).into_iter().chain([Series::Skills])
}

pub(super) fn tests() -> impl Iterator<Item = String> {
    series().map(Series::test)
}

/// The first request comes from the actual spell and command tables. After
/// each round the only valid request is the ordered list still awaiting a
/// reply. A skill cannot become wanted again, even if it has several names.
pub(super) fn check(rows: &[Property], ran: &Ran) -> Result<(), String> {
    const SITE: &str = "conformance/tests/suite/seldom.rs:";
    for row in rows {
        let searched = row.at.starts_with(SITE) || row.remaining.is_some();
        if searched && !tests().any(|t| t == row.test) {
            return Err(format!("{}: no such search", row.test));
        }
    }
    for role in series() {
        let test = role.test();
        let mut rounds = calls(&test, rows, ran)?;
        let Some(&first) = rounds.first() else {
            continue;
        };
        let site = first.at.as_str();
        if !site.starts_with(SITE) || rounds.len() > ROUNDS {
            return Err(format!("{test}: unexpected search"));
        }
        let mut pending = ids(&role.all());
        let mut cases = initial(pending.len());
        rounds.sort_unstable_by_key(|row| row.call);
        for (i, row) in rounds.into_iter().enumerate() {
            let mark = label(role.name(), i + 1, &pending);
            let Some(left) = &row.remaining else {
                return Err(format!("{mark}: missing reply"));
            };
            if pending.is_empty()
                || row.at != site
                || row.asked != cases
                || row.ran != cases
                || row.seeds.len() != 1
                || row.outcomes.len() != 1
                || row.outcomes.get(&mark) != Some(&cases)
            {
                return Err(format!("{test}: wrong comparison in round {}", i + 1));
            }
            pending.retain(|skill| left.contains(skill));
            if &pending != left {
                return Err(format!("{mark}: inconsistent skills still due"));
            }
            cases = MORE;
        }
        if !pending.is_empty() {
            return Err(format!("{test}: the search ended early"));
        }
    }
    Ok(())
}
