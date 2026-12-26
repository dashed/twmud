//! What a psionicist does to the mind of somebody: `do_hypnosis` in skills.c.

use super::feats::{FEAT, Feat, Whom, between, openly, own, usual};
use super::table::Skill;
use crate::effects::change::Flags;
use crate::following::NO_PLACE;
use crate::spells::gives::{If, PAYS_ATTENTION, Step, Who, hardens, tell};
use crate::telling::To;
use crate::world::flags::Immunities;
use crate::world::template::Immunity;

use Who::{Actor, Target};

const RESISTANT: Immunity = Immunity {
    resistant: Immunities::CHARM,
    ..Flags::NONE.immunity
};

const IMMUNE: Immunity = Immunity {
    immune: Immunities::CHARM,
    ..Flags::NONE.immunity
};

/// A monster that has withstood it once resists all such charms from then on, and after the second time
/// it is immune.
const LEARNS_FROM_IT: Step = Step::When(
    If::Both(
        &If::Not(&If::Plays(Target)),
        &If::Not(&If::Immune(Target, Immunities::CHARM)),
    ),
    &[Step::Either(
        If::Resists(Target, Immunities::CHARM),
        &[hardens(Target, IMMUNE)],
        &[hardens(Target, RESISTANT)],
    )],
);

/// They follow the user and obey for as long as that one has the mana, as after the spell that charms.
pub(super) const HYPNOSIS: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Both(&If::Plays(Actor), &If::Plays(Target)),
            &[
                openly("$CYYou can't seem to hypnotize $N.", To::Actor),
                between("$CY$n tries to hypnotizes you, but can't.", To::Other),
                between("$CY$n tries to hypnotize $N but fails.", To::Room),
            ],
        ),
        Step::Stop(
            If::LeadsTheActor,
            &[tell(
                Actor,
                "Sorry, following in circles cannot be allowed.\n\r",
            )],
        ),
        PAYS_ATTENTION,
        Step::Stop(If::NoPlaceForMore, &[tell(Actor, NO_PLACE)]),
    ],
    trial: usual(1),
    well: &[
        Step::Stop(
            If::KeepsTheirMind,
            &[
                Step::Either(
                    If::Dares,
                    &[
                        between("$n fails to hypnotize a now $CRangry$CN $N!", To::Room),
                        between(
                            "You are $CRangered$CN by $n's attempt to hypnotize you!",
                            To::Other,
                        ),
                        own("You fail to hypnotize a now $CRangry$CN $N!"),
                        Step::Hates,
                        Step::When(If::Not(&If::Fights(Target)), &[Step::StrikesBack]),
                    ],
                    &[
                        openly("You fail to hypnotize $N.", To::Actor),
                        between("$n attempts to hypnotize you.", To::Other),
                        between("$n fails to hypnotize $N.", To::Room),
                    ],
                ),
                LEARNS_FROM_IT,
            ],
        ),
        between("$n hypnotizes $N.", To::Room),
        between("You are hypnotized by $n.", To::Other),
        own("You hypnotize $N."),
        Step::Charms(Skill::Hypnosis),
    ],
    badly: &[tell(Actor, "Your attempt at hypnosis was laughable.\n\r")],
    ..FEAT
};
