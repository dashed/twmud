//! The skills of the mind and of faith that neither strike nor change the own body: to take mana, to lay
//! hands on somebody, to cry out, and to call a phantasm. They are entries of the same table as all
//! [`feats`](super::feats).

use super::feats::{BY_ONE_DRAW, BY_THE_STEPS, FEAT, Feat, Whom, between, openly, own, usual};
use super::table::Skill;
use super::using::Drawn;
use crate::class::Class;
use crate::spells::gives::Who::{Actor, Target};
use crate::spells::gives::{Dice, HURT, Hurt, If, Points, Step, tell};
use crate::telling::To;

/// `do_drain_mana`. It costs the actor nothing.
pub(super) const DRAIN: Feat = Feat {
    whom: Whom::Named,
    trial: BY_THE_STEPS,
    well: &[
        Step::TakesMana {
            some: &[
                openly("You drain precious mana from $N!", To::Actor),
                between("$n drains precious mana from $N!", To::Room),
                between("$n drains precious mana from you!", To::Other),
            ],
            nothing: &[
                openly("You try to drain mana from $N but utterly fail!", To::Actor),
                between(
                    "$n tries to drain mana from $N but utterly fails!",
                    To::Room,
                ),
                between(
                    "$n tries to drain mana from you but utterly fails!",
                    To::Other,
                ),
            ],
        },
        Step::Attacks(Target),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

/// The paladin's command has its own cost. The spell with the same number is a potion.
pub(super) const BLESSING: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Worse(Actor, 350),
            &[tell(
                Actor,
                "Your diety doesn't like the way you've behaved.\n\r",
            )],
        ),
        Step::Stop(
            If::Worse(Target, 0),
            &[tell(
                Actor,
                "That person is too evil to deserve blessing.\n\r",
            )],
        ),
        Step::Stop(
            If::ManaBelowLevel,
            &[tell(
                Actor,
                "You haven't the spiritual resources to do that now.\n\r",
            )],
        ),
    ],
    trial: BY_ONE_DRAW,
    well: &[
        Step::PaysByLevel(Drawn::Well),
        Step::Blesses {
            some: &[
                between("$n blesses $N!", To::Room),
                own("You bless $N!"),
                between("$n blesses you!", To::Other),
            ],
            nothing: &[tell(Actor, "There's no one in your group to bless\n\r")],
        },
        Step::Waits(Actor, 1),
    ],
    badly: &[
        tell(Actor, "You fail in the bestowal of your blessing\n\r"),
        Step::PaysByLevel(Drawn::Badly),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// `do_lay_on_hands`
pub(super) const LAY_ON_HANDS: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Worse(Actor, 350),
            &[tell(
                Actor,
                "You better shape up or no help from your diety.\n\r",
            )],
        ),
        Step::Stop(
            If::Unhurt(Target),
            &[tell(Actor, "Don't try to heal what ain't hurt!\n\r")],
        ),
    ],
    trial: usual(1),
    well: &[
        openly("$n lays hands on $N.", To::Room),
        openly("You lay hands on $N.", To::Actor),
        openly("$n lays hands on you.", To::Other),
        Step::Either(
            If::Worse(Target, 0),
            &[
                openly(
                    "You are too evil to benefit from this treatment.",
                    To::Other,
                ),
                Step::Between {
                    by: Target,
                    text: "$n is too evil to benefit from this treatment.",
                    to: To::Room,
                    hidden: false,
                },
            ],
            &[Step::Either(
                If::Worse(Target, 350),
                &[Step::Heals {
                    by: Class::Paladin,
                    times: 1,
                }],
                &[Step::Heals {
                    by: Class::Paladin,
                    times: 3,
                }],
            )],
        ),
    ],
    badly: &[tell(
        Actor,
        "You never did get your First Aid Merit Badge did you?\n\r",
    )],
    ..FEAT
};

/// `do_holy_warcry`. The better the actor is, and the worse the other one, the more it hurts.
pub(super) const WARCRY: Feat = Feat {
    whom: Whom::NamedButNotAll("Your lungs are way too small for that kind of attack.\n\r"),
    trial: usual(0),
    well: &[
        Step::When(If::Overawed, &[Step::Also(Skill::Paralyze)]),
        Step::Hurts(&Hurt {
            points: Points::OfFaith(Dice(|level| (level, 10))),
            ..HURT
        }),
        Step::Waits(Actor, 2),
    ],
    badly: &[
        tell(
            Actor,
            "Your mighty warcry emerges from your throat as a tiny squeak.\n\r",
        ),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

/// `do_phantasmal_killer`
pub(super) const PHANTASM: Feat = Feat {
    before: &[Step::Stop(If::NoPlace, &[])],
    trial: usual(0),
    well: &[Step::CallsAPhantasm, Step::Waits(Actor, 2)],
    badly: &[
        tell(Actor, "You attempt to summon a ghost but you fail.\n\r"),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};
