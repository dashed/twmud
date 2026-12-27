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
pub(crate) mod charging;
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
mod pulsing;
mod pushing;
mod reaching;
mod searching;
pub(crate) mod shifter;
mod shifting;
mod spirit;
mod stamina;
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

impl crate::world::live::Acting {
    /// Each skill resumes with the timer the world gave it.
    pub fn goes_on(
        self,
        stage: &mut (impl crate::spells::working::Magic + crate::peace::Peace + crate::fight::FeelsAura),
    ) {
        match self {
            Self::Aura(beat) => auras::goes_on(stage, beat),
            Self::Pulse(pulse) => pulsing::goes_on(stage, pulse),
        }
    }
}
