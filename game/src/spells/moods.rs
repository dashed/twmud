//! The spells that change how somebody feels: afraid, calm, or fond of the caster. Each is an entry in
//! the table of [`gives`](super::gives).

use super::gives::Who::{Actor, Target};
use super::gives::{Gives, If, Potion, Step, finds, seen, tell};
use super::saving::Saving;
use crate::skills::{Ability, Contest};
use crate::telling::To;
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags};

pub(super) const FEAR: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::Undead(Target), &[]),
        Step::Stop(If::Saved(Saving::Petrification, 0), &[]),
        FLEES,
    ],
};

/// The same as a song, and a little harder to withstand.
pub(super) const TERROR: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(If::Undead(Target), &[]),
        Step::Stop(If::Saved(Saving::Petrification, -1), &[]),
        FLEES,
    ],
};

const FLEES: Step = Step::All(&[
    seen(Target, "$n flees in terror!"),
    tell(Target, "You flee in terror!"),
    Step::Flees,
]);

/// For a monster that attacks whom it meets. The better the spell, the more often it has to
/// withstand it, and if it does it attacks.
pub(super) const CALM: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Fights(Target), &[]),
        Step::Stop(
            If::Not(&If::Has(Target, MonsterFlags::AGGRESSIVE)),
            &[finds("$N is not aggressive to begin with.")],
        ),
        Step::Stop(
            If::Either(&If::Above, &If::Has(Target, MonsterFlags::META_AGG)),
            &[finds("You have no hope of calming $N.")],
        ),
        Step::Stop(
            If::Not(&If::HoldsOut(Saving::Spell)),
            &[
                Step::Calms,
                tell(Target, "You feel much more calm.\n\r"),
                seen(Target, "$n is not aggressive anymore."),
            ],
        ),
        Step::Attacks(Target),
    ],
};

/// A song after which a monster follows whoever sang it, or somebody a monster.
pub(super) const FRIENDS: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(
            If::Own,
            &[tell(Actor, "You like yourself even better!\n\r")],
        ),
        Step::Stop(
            If::Both(&If::Plays(Actor), &If::Plays(Target)),
            &[tell(Actor, "YOU CANT CHARM PLAYERS!\n\r")],
        ),
        Step::Stop(
            If::Affected(Actor, AffectFlags::CHARM),
            &[tell(Actor, "They are already CHARMED!\n\r")],
        ),
        Step::Stop(
            If::Either(&If::Sleeps(Target), &If::Borrowed(Target)),
            &[tell(Actor, "They are not paying any attention to you.\n\r")],
        ),
        Step::Stop(
            If::LeadsTheActor,
            &[tell(
                Actor,
                "Sorry, following in circles cannot be allowed.\n\r",
            )],
        ),
        Step::Stop(
            If::Either(
                &If::Outranked,
                &If::Loses(Contest {
                    between_equals: 15,
                    counts: &[Ability::Intelligence, Ability::Charisma],
                    armor: false,
                    against: Immunities::CHARM,
                }),
            ),
            &[Step::Either(
                If::Percent(33),
                &[
                    finds("$N thinks your a PHONY and attacks!"),
                    seen_by(To::Other, "You see through $n's attempt to be your friend!"),
                    seen_by(
                        To::Room,
                        "$N doesn't like $n anymore.. as a matter of fact...!",
                    ),
                    Step::Hates,
                    Step::When(If::Not(&If::Fights(Target)), &[Step::StrikesBack]),
                ],
                &[
                    finds("$N just gives you a funny look."),
                    seen_by(To::Other, "$n tries to be friends with you."),
                    seen_by(To::Room, "$n fails to make friends with $N."),
                ],
            )],
        ),
        Step::Between {
            by: Actor,
            text: "You are overwhelmed by $n's personality.",
            to: To::Other,
            hidden: false,
        },
        Step::Around {
            of: Target,
            text: "$n is just charmed to pieces.",
            hidden: false,
        },
        Step::Charms,
    ],
};

const fn seen_by(to: To, text: &'static str) -> Step {
    Step::Between {
        by: Actor,
        text,
        to,
        hidden: true,
    }
}

/// The gods have taken what it did.
pub(super) const CHARM: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        tell(Actor, "The gods have damned the art of charming.\n\r"),
        tell(Actor, "You have lost the power to control people!\n\r"),
    ],
};
