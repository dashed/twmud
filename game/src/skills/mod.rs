//! What a character can learn, spells and skills alike: which there are and what each takes, how
//! likely somebody is to succeed, and how they get better.

mod chance;
mod command;
mod table;
mod using;

pub use chance::{Known, Learner, Learning};
pub use table::{Modifiers, NOBODY, Skill, Targets, Terms};
pub use using::Scene as UserScene;
pub use using::{Able, Cost, Draw, Drawn, Mana, Refusal, Trial, User, ask};
