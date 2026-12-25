//! The skills with which somebody attacks one other. They are entries of the same table as all
//! [`feats`](super::feats).

use super::feats::{FEAT, Feat, Whom, between, cost, own};
use super::using::{Draw, Mana, Trial};
use crate::spells::gives::Who::{Actor, Target};
use crate::spells::gives::{Dice, HURT, Hurt, If, Points, Save, Step, seen};
use crate::spells::saving::Saving;
use crate::telling::To;

/// Whoever is struck may save themselves, also if it goes badly and does nothing.
const fn of_the_mind(points: Points) -> Hurt {
    Hurt {
        points,
        save: Some(Save {
            against: Saving::Spell,
            bonus: 0,
        }),
        ..HURT
    }
}

const STARES: Step = Step::All(&[
    own("You stare at $N intensely for a moment..."),
    between("$n stares at you intensely for a moment...", To::Other),
    between("$n stares intensely at $N for a moment...", To::Room),
]);

/// `do_psi_attack`
pub(super) const BLAST: Feat = Feat {
    draws: Some(Dice(|level| (level, 9))),
    whom: Whom::Named,
    begins: &[STARES],
    trial: Trial {
        draw: Draw::Known,
        well: cost(Mana::All, 0),
        badly: cost(Mana::All, 0),
    },
    well: &[
        Step::Hurts(&of_the_mind(Points::Drawn)),
        Step::Waits(Actor, 1),
    ],
    badly: &[
        Step::Hurts(&of_the_mind(Points::Nothing)),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// Water changes what is read, and nothing else.
pub(super) const COMBUSTION: Feat = Feat {
    draws: Some(Dice(|level| (level, 7))),
    begins: &[
        Step::When(
            If::UnderWater,
            &[
                own("You have trouble igniting $N, with all the water."),
                seen(Actor, "You notice the flames do not seem to catch as fast."),
            ],
        ),
        STARES,
    ],
    ..BLAST
};

/// It throws down whoever does not save themselves.
pub(super) const THOUGHT_THROW: Feat = Feat {
    draws: Some(Dice(|level| (level, 5))),
    well: &[
        Step::Hurts(&Hurt {
            unsaved: &[Step::Sits(Target)],
            ..of_the_mind(Points::Drawn)
        }),
        Step::Waits(Actor, 1),
    ],
    ..BLAST
};

pub(super) const CONSTRICT: Feat = Feat {
    draws: Some(Dice(|level| (level, 3))),
    ..BLAST
};
