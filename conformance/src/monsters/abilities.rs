//! What monsters can do besides walking and blows, in the engine that many procedures of the C++ server
//! share (`drive/abilities.h`) and in `game::monsters::abilities`.

use std::sync::LazyLock;

use game::calendar::weather::Sky;
use game::channels::Listening;
use game::class::Class;
use game::fight::{Breaks, Means, Most};
use game::monsters::Procedure;
use game::monsters::abilities::{self, Abilities, table};
use game::monsters::procedures::Compiled;
use game::newcomers::{Making, Parts};
use game::player::ToWrite;
use game::player::saving::Saving;
use game::random::Random;
use game::recovery;
use game::save::{InFile, Installed, Writable};
use game::session::Name;
use game::skills::{Known, Skill};
use game::spells::working::{Fate, Magic};
use game::telling::Stage;
use game::world::live::{CharacterId, ItemId};

use super::{Deed, Ours, Server};
use crate::drive::numbers;
use crate::spells::SKIES;
use crate::world::parts;

/// The procedures that are such a table and nothing else, by the names that the server has for them.
pub static ALL: LazyLock<Vec<(String, &Abilities)>> = LazyLock::new(|| {
    let all = Compiled::ALL.iter();
    all.filter_map(|one| Some((snake_case(&format!("{one:?}")), table::of(*one)?)))
        .collect()
});

/// A choice in both lists, even for different monsters, is compared just once.
pub fn available() -> Vec<Skill> {
    let tables = ALL.iter().map(|(_, with)| with);
    let sets = tables.flat_map(|with| with.in_fight.iter().chain(with.in_peace));
    let mut all: Vec<Skill> = sets.flat_map(|set| set.iter().copied()).collect();
    all.sort_by_key(|what| what.number());
    all.dedup();
    all
}

/// Each choice is compared in at least this many situations.
pub const CASES: u64 = 300;

/// The generated input for one ability belongs to the skill, whichever worker ran it.
pub const DOING: &str = "abilities::doing::";

pub fn choice(what: Skill) -> String {
    format!("{DOING}{what:?}")
}

fn snake_case(name: &str) -> String {
    let mut words = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !words.is_empty() {
            words.push('_');
        }
        words.push(letter.to_ascii_lowercase());
    }
    words
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Weather {
    /// `SKY_*` in structs.h: from 2 on it rains.
    pub sky: u8,
    /// `SUN_*` in structs.h: at 0 it is night.
    pub sun: u8,
}

/// Something that happens to a monster of such a kind. `with` is a place in [`ALL`].
#[derive(Clone, Copy, Debug)]
pub enum Happens {
    Weather(Weather),
    /// It is made, and gets what it begins with.
    Begins {
        who: usize,
        with: usize,
    },
    /// It has lost so many hit points, and has so much mana and movement left.
    Left {
        who: usize,
        lost: i32,
        mana: i16,
        movement: i16,
    },
    Learns {
        who: usize,
        what: Skill,
        known: u8,
    },
    /// It has a turn, in a round of a fight or in between.
    Acts {
        who: usize,
        with: usize,
        in_a_round: bool,
    },
}

impl Happens {
    fn request(self) -> String {
        match self {
            Happens::Weather(Weather { sky, sun }) => format!("weather {sky} {sun}"),
            Happens::Begins { who, with } => format!("begins {who} {}", ALL[with].0),
            Happens::Left {
                who,
                lost,
                mana,
                movement,
            } => format!("left {who} {lost} {mana} {movement}"),
            Happens::Learns { who, what, known } => {
                format!("learns {who} {} {known}", what.number())
            }
            Happens::Acts {
                who,
                with,
                in_a_round,
            } => {
                let when = if in_a_round { "fight" } else { "idle" };
                format!("acts {who} {} {when}", ALL[with].0)
            }
        }
    }
}

/// How able somebody is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Able {
    pub classes: i64,
    pub levels: Vec<i64>,
    /// What is left, and the most that there can be.
    pub mana: [i64; 2],
    pub movement: [i64; 2],
    /// The number of a spell or a skill, and how well they know it.
    pub knows: Vec<(i64, i64)>,
}

impl Server {
    pub fn is_able(&mut self, what: Happens) {
        self.0.tell(&what.request());
    }

    pub fn able(&mut self, who: usize) -> Able {
        let answer = self.0.ask(&format!("able {who}"));
        let words: Vec<_> = answer.split(' ').collect();
        let number = |at: usize| words[at].parse().expect("a number");
        let after = 2 + Class::ALL.len();
        Able {
            classes: number(0),
            levels: (2..after).map(number).collect(),
            mana: [1, 2].map(|at| number(after + at)),
            movement: [4, 5].map(|at| number(after + at)),
            knows: words[after + 6..].iter().map(|one| pair(one)).collect(),
        }
    }

    /// For the number of each spell and skill that the engine judges, how much it is worth to them now.
    pub fn worth(&mut self, who: usize) -> Vec<(i64, i64)> {
        let answer = self.0.ask(&format!("worth {who}"));
        answer.split_whitespace().map(pair).collect()
    }

    /// The sets of a procedure in a fight and in peace, without what nothing judges.
    pub fn lists(&mut self, with: usize) -> [Vec<Vec<i64>>; 2] {
        let answer = self.0.ask(&format!("lists {}", ALL[with].0));
        let (fight, peace) = answer.split_once("peace").expect("both");
        [fight, peace].map(|sets| {
            let sets = sets.split('[').skip(1);
            sets.map(|set| numbers(set.split(']').next().unwrap()))
                .collect()
        })
    }
}

fn pair(text: &str) -> (i64, i64) {
    let (one, other) = text.split_once(':').expect("two numbers");
    (one.parse().unwrap(), other.parse().unwrap())
}

impl Ours<'_> {
    pub fn is_able(&mut self, what: Happens) {
        let id = |who: usize| self.inner.land.characters[who];
        match what {
            Happens::Weather(weather) => self.weather = weather,
            Happens::Begins { who, with } => {
                let who = id(who);
                abilities::begins(self.world_mut(), who, ALL[with].1.start);
            }
            Happens::Left {
                who,
                lost,
                mana,
                movement,
            } => {
                let who = id(who);
                let world = self.world_mut();
                assert!(world.hurt(who, lost).is_none(), "nobody dies of it");
                let has = *world.character(who).expect("they are there").energy();
                world.pay_mana(who, i32::from(has.mana()) - i32::from(mana));
                world.pay_movement(who, i32::from(has.movement()) - i32::from(movement));
            }
            Happens::Learns { who, what, known } => {
                let who = id(who);
                self.world_mut().teach(who, what, Known(known));
            }
            Happens::Acts { who, with, .. } => {
                let id = id(who);
                let does = abilities::turn(self, id, ALL[with].1);
                if !matches!(does, Ok(Procedure::GoesOn(_))) {
                    self.deeds.push((Deed::Acts, who, None));
                }
            }
        }
    }

    pub fn able(&self, who: usize) -> Able {
        let id = self.inner.land.characters[who];
        let world = &self.inner.land.world;
        let is = world.character(id).expect("they are there");
        let classes = world.classes_of(id).expect("they are there");
        let most = recovery::most(self, id);
        let skills = world.skills_of(id).expect("they are there");
        let known = |what: &Skill| {
            let known = skills.percent(*what);
            (known != 0).then_some((what.number().into(), known.into()))
        };
        Able {
            classes: classes.set.0.into(),
            levels: classes.levels.0.map(i64::from).to_vec(),
            mana: [is.energy().mana(), most.mana].map(i64::from),
            movement: [is.energy().movement(), most.movement].map(i64::from),
            knows: Skill::ALL.iter().filter_map(known).collect(),
        }
    }

    /// The same for the spells and skills of these numbers.
    pub fn worth(&self, who: usize, what: &[i64]) -> Vec<(i64, i64)> {
        let id = self.inner.land.characters[who];
        let enemy = abilities::enemy_of(self, id);
        let worth = |number: &i64| {
            let what = Skill::from_number(*number as i32).expect("there is one");
            (*number, abilities::worth(self, id, enemy, what).into())
        };
        what.iter().map(worth).collect()
    }
}

/// What a spell does is not what this is about.
impl Breaks for Ours<'_> {
    fn breaks(&mut self, _: CharacterId, _: ItemId) {
        unreachable!("nothing goes off");
    }
}

impl Saving for Ours<'_> {
    fn keeps(&mut self, _: ToWrite) -> Result<Installed, InFile> {
        unreachable!("nothing goes off");
    }
}

impl Making for Ours<'_> {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.inner.land.world, &mut self.inner.random)
    }
}

impl game::actions::FileLog for Ours<'_> {
    fn file_log(&mut self, _: game::actions::Action<'_>) {}
}

impl Magic for Ours<'_> {
    fn sky(&self) -> Sky {
        SKIES[usize::from(self.weather.sky)]
    }

    fn set_sky(&mut self, _: Sky) {
        unreachable!("nothing goes off");
    }

    fn is_warm(&self) -> bool {
        unreachable!("nothing goes off");
    }

    fn is_night(&self) -> bool {
        self.weather.sun == 0
    }

    fn attacks(&mut self, _: CharacterId, _: CharacterId) {
        unreachable!("nothing goes off");
    }

    fn strikes_back(&mut self, _: CharacterId, _: CharacterId) {
        unreachable!("nothing goes off");
    }

    fn leaves_the_fight(&mut self, _: CharacterId) {
        unreachable!("nothing goes off");
    }

    fn hates(&mut self, _: CharacterId, _: CharacterId) {
        unreachable!("nothing goes off");
    }

    fn hurt(&mut self, _: CharacterId, _: CharacterId, _: i32, _: Means) -> Fate {
        unreachable!("nothing goes off");
    }

    fn hurts_oneself(&mut self, _: CharacterId, _: i32, _: Means) {
        unreachable!("nothing goes off");
    }

    fn shows(&mut self, _: CharacterId, _: CharacterId, _: i32, _: Skill) {
        unreachable!("nothing goes off");
    }

    fn says(&mut self, _: CharacterId, _: &'static str) {
        unreachable!("nothing goes off");
    }

    fn last_save(&mut self, _: &Name) -> Option<Writable> {
        unreachable!("nothing goes off");
    }

    fn notices(&mut self, _: CharacterId, _: CharacterId, _: Means) {
        unreachable!("nothing goes off");
    }
}

impl Listening for Ours<'_> {
    fn has_quests(&self) -> bool {
        unreachable!("nobody calls for help");
    }

    fn set_quests(&mut self, _: bool) {
        unreachable!("no god is asked");
    }
}

impl abilities::Scene for Ours<'_> {
    fn most(&self, who: CharacterId) -> Most {
        recovery::most(self, who)
    }

    fn sets_off(&mut self, who: CharacterId, what: Skill, on: CharacterId) {
        // Its turn goes on with the price, if it is still there.
        let _ = self.does(Deed::SetsOff(what), who, Some(on));
    }
}
