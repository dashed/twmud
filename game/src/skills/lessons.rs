//! What a teacher can still teach somebody: `PracSpell` in spec_mobs.c.
//!
//! [`lesson`] alone decides whether there is one, and it is the only one that makes a [`Lesson`].
//! [`World::has_a_lesson`](crate::world::live::World::has_a_lesson) takes that, and one of their practices
//! with it: so nobody learns for nothing, and nobody pays for what they do not get.
//!
//! ```compile_fail,E0423
//! let lesson = game::skills::Lesson(game::skills::Known(95));
//! ```

use super::chance::Known;

/// What counts when somebody asks a guild master to teach them a skill.
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// The level that it takes in the class of the master.
    pub least: u8,
    /// Whether it is only for those with a single class.
    pub for_pure: bool,
    /// The most that somebody can learn of it: [`Skill::most`](super::Skill::most).
    pub most: u8,
    /// Up to which level the master teaches.
    pub master: u8,
    /// That of whoever asks, in the class of the master.
    pub level: u8,
    pub is_pure: bool,
    /// How often they can still practice.
    pub practices: i8,
    /// How well they know it, whatever they wear and are under.
    pub known: Known,
    pub intelligence: u8,
}

/// Why somebody is taught nothing. They read [why](NoLesson::text).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLesson {
    /// The master does not know it, or it is nothing at all.
    Unknown,
    /// Their level is too low.
    TooEarly,
    /// They have learned as often as they could.
    NoPractice,
    /// They have more than one class.
    TooDiverse,
    /// Nobody can teach them more.
    Learned,
}

impl NoLesson {
    pub fn text(self) -> &'static str {
        match self {
            NoLesson::Unknown => "I don't know of that skill\n\r",
            NoLesson::TooEarly => "You don't know of that skill\n\r",
            NoLesson::NoPractice => "You don't seem to be able to practice now.\n\r",
            NoLesson::TooDiverse => "You are too diversified to learn that skill.\n\r",
            NoLesson::Learned => "You are already learned in this area.\n\r",
        }
    }
}

/// How well they know it after the lesson that they can have now.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "they pay for it, and know it, when they have it"]
pub struct Lesson(Known);

impl Lesson {
    #[must_use]
    pub fn known(&self) -> Known {
        self.0
    }
}

/// What a lesson brings, for each intelligence: `int_app`.
const BRINGS: [u8; 26] = [
    0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 20, 20, 25, 25, 32, 32, 49, 52, 55, 60, 65, 70, 75, 80,
];

/// The lesson that somebody can have now.
///
/// # Errors
///
/// The first reason why there is none.
pub fn lesson(asked: &Asked) -> Result<Lesson, NoLesson> {
    let Asked { least, known, .. } = *asked;
    if least > asked.master {
        Err(NoLesson::Unknown)
    } else if least > asked.level {
        Err(NoLesson::TooEarly)
    } else if asked.practices <= 0 {
        Err(NoLesson::NoPractice)
    } else if asked.for_pure && !asked.is_pure {
        Err(NoLesson::TooDiverse)
    } else if known.0 >= asked.most {
        Err(NoLesson::Learned)
    } else {
        let brings = BRINGS[usize::from(asked.intelligence).min(BRINGS.len() - 1)];
        Ok(Lesson(Known(
            known.0.saturating_add(brings).min(asked.most),
        )))
    }
}
