//! What a character can learn, spells and skills alike: which there are and what each takes, how
//! likely somebody is to succeed, alone or against somebody else, and how they get better.

pub mod around;
pub(crate) mod attacks;
mod chance;
mod command;
mod contest;
pub mod feats;
pub(crate) mod shifter;
mod table;
mod user;
mod using;

pub use chance::{Known, Learner, Learning};
pub use contest::{
    Ability, Chance, Contender, Contest, Race, Safety, Stun, dodging, outdoes, reaction, upper_hand,
};
pub use table::{Modifiers, NOBODY, Skill, Targets, Terms};
pub use user::Played;
pub use using::Scene as UserScene;
pub use using::{Able, Cost, Draw, Drawn, Mana, Refusal, Trial, User, ask};
