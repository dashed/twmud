//! What a character can learn, spells and skills alike: which there are and what each takes, how
//! likely somebody is to succeed, and how they get better.

mod chance;
mod table;

pub use chance::{Known, Learner, Learning};
pub use table::{Modifiers, NOBODY, Skill, Targets, Terms};
