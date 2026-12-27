//! What a character can learn, spells and skills alike: which there are and what each takes, how
//! likely somebody is to succeed, alone or against somebody else, and how they get better.

mod afar;
mod appraisal;
mod around;
mod attacks;
pub mod auras;
mod brewing;
mod carving;
mod chance;
mod command;
mod contest;
mod doorbash;
pub mod feats;
mod fighters;
mod gattack;
mod lessons;
pub mod mind;
mod palming;
mod probing;
mod pushing;
mod searching;
pub(crate) mod shifter;
mod shifting;
mod spirit;
mod stealing;
mod table;
mod user;
mod using;

pub use chance::{Known, Learner, Learning};
pub use contest::{
    Ability, Chance, Contender, Contest, Escape, Race, Stun, dodging, hold_of_their_mind, outdoes,
    reaction, upper_hand,
};
pub use lessons::{Asked, Lesson, NoLesson, lesson};
pub use table::{Aura, Modifiers, NOBODY, Skill, Targets, Terms};
pub use user::Played;
pub use using::Scene as UserScene;
pub(crate) use using::learns_by_mistake;
pub use using::{Able, Cost, Draw, Drawn, Mana, Refusal, Trial, User, ask};
