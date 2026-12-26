//! The skills with which somebody attacks one other. They are entries of the same table as all
//! [`feats`](super::feats).

use super::contest::{Ability, Contest, Race, Stun};
use super::feats::{BY_THE_STEPS, FEAT, Feat, Whom, between, cost, openly, own};
use super::using::{Draw, Mana, Trial};
use crate::slot::Slot;
use crate::spells::gives::Who::{Actor, Target};
use crate::spells::gives::{Dice, HURT, Hurt, If, Points, Save, Step, seen, tell};
use crate::spells::saving::Saving;
use crate::telling::To;
use crate::world::flags::{Immunities, MonsterFlags};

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

/// What all others in the room read of the actor, also those who do not see them, and also whoever it is
/// for.
const fn all_see(text: &'static str) -> Step {
    Step::Around {
        of: Actor,
        text,
        hidden: false,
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

// ---- With hands and feet ----

/// Whoever stands so firmly, or is lucky, is not thrown down.
const STANDS: If = If::Either(
    &If::God(Target),
    &If::Either(&If::Saved(Saving::Paralysis, 4), &If::Percent(25)),
);

/// Whoever fails may lose their own balance.
const MISSES: &[Step] = &[
    Step::Tires(10),
    Step::Shows {
        hits: false,
        then: &[],
    },
    Step::Either(
        If::KeepsBalance,
        &[
            Step::Print(
                Actor,
                "You quickly regain your balance, and right yourself.\n",
            ),
            Step::Waits(Actor, 2),
        ],
        &[Step::Sits(Actor), Step::Waits(Actor, 3)],
    ),
];

/// `bash`. Both fight from the first try on.
pub(super) const BASH: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Crowded(Actor, 4),
            &[own("$CYThere's no room to bash!$CN")],
        ),
        Step::Stop(
            If::Crowded(Target, 6),
            &[own("$CYYou can't get close enough to them to bash!")],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[own("$CYYou can't bash someone while you are mounted.")],
        ),
        Step::Stop(
            If::Rides(Target),
            &[own("$CYYou can't bash someone while they are mounted.")],
        ),
        Step::Stop(
            If::Has(Target, MonsterFlags::HUGE),
            &[own("$CYYou can't possibly bash such a huge being.")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[own("$CYYou don't have enough mobility to try and bash.")],
        ),
    ],
    begins: &[Step::StrikesBack, Step::Attacks(Actor)],
    trial: BY_THE_STEPS,
    well: &[Step::Either(
        STANDS,
        MISSES,
        &[
            Step::Tires(10),
            Step::Shows {
                hits: true,
                then: &[
                    Step::Sits(Target),
                    between("$n bashes $N!", To::Room),
                    between("$n bashes you to the ground!", To::Other),
                    own("You bash $N!"),
                    Step::Paralyses(Stun::Bash),
                    Step::Waits(Target, 6),
                ],
            },
            Step::Waits(Actor, 2),
        ],
    )],
    ..FEAT
};

/// The same with other words, and another stun.
pub(super) const TRIP: Feat = Feat {
    before: &[
        Step::Stop(
            If::Crowded(Actor, 4),
            &[own("$CYThere's no room to trip!$CN")],
        ),
        Step::Stop(
            If::Crowded(Target, 6),
            &[own("$CYYou can't get close enough to them to trip!")],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[own("$CYYou can't trip someone while you are mounted.")],
        ),
        Step::Stop(
            If::Rides(Target),
            &[own("$CYYou can't trip someone while they are mounted.")],
        ),
        Step::Stop(
            If::Has(Target, MonsterFlags::HUGE),
            &[own("$CYYou can't possibly trip such a huge being.")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[own("$CYYou don't have enough mobility to try and trip.")],
        ),
    ],
    well: &[Step::Either(
        STANDS,
        MISSES,
        &[
            Step::Tires(10),
            Step::Shows {
                hits: true,
                then: &[
                    Step::Sits(Target),
                    between("$n trips $N!", To::Room),
                    between("$n trips you to the ground!", To::Other),
                    own("You trip $N!"),
                    Step::Paralyses(Stun::Trip),
                    Step::Waits(Target, 6),
                ],
            },
            Step::Waits(Actor, 2),
        ],
    )],
    ..BASH
};

/// `do_kick`
pub(super) const KICK: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Crowded(Actor, 4),
            &[tell(Actor, "$CYThere's no room to kick!\n\r")],
        ),
        Step::Stop(
            If::Crowded(Target, 4),
            &[tell(
                Actor,
                "$CYYou can't get close enough to them to kick!\n\r",
            )],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[tell(
                Actor,
                "You can't kick someone while you are mounted.\n\r",
            )],
        ),
        Step::Stop(
            If::Rides(Target),
            &[tell(
                Actor,
                "What are you going to do?  Jump up in the air, and kick them off their mount?\n\r",
            )],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[own("$CYYou don't have enough mobility to kick.")],
        ),
    ],
    begins: &[Step::Tires(10)],
    trial: BY_THE_STEPS,
    well: &[
        Step::Either(
            If::Loses(Contest {
                between_equals: 40,
                counts: &[Ability::Dexterity, Ability::Strength],
                armor: true,
                against: Immunities::BLUNT,
            }),
            &[
                own("You fail your kick."),
                between("$n just tried to kick you!!", To::Other),
                between("$n attempts to kick $N!", To::Room),
                Step::Attacks(Actor),
            ],
            &[
                between("$n KICKS $N!", To::Room),
                between("$n KICKS you!", To::Other),
                own("You kick $N!"),
                Step::Hurts(&Hurt {
                    points: Points::Dice(Dice(|level| (8 * level / 125 + 2, level))),
                    then: &[Step::Attacks(Actor)],
                    ..HURT
                }),
            ],
        ),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

/// `do_mkick`.
///
/// TODO(#20): what a monk has gathered with `charge` goes off with the kick, and all of it at once if they
/// type `all`. Nobody can gather anything yet.
pub(super) const MONK_KICK: Feat = Feat {
    whom: Whom::Seen("Nobody here by that name.\n\r"),
    before: &[
        Step::Stop(
            If::Own,
            &[Step::Print(
                Actor,
                "It would be very unwise to kick yourself...\n\r",
            )],
        ),
        Step::Stop(
            If::Spared,
            &[Step::Print(Actor, "You can't attack that person.\n\r")],
        ),
    ],
    trial: BY_THE_STEPS,
    well: &[Step::Either(
        If::Loses(Contest {
            between_equals: 100,
            counts: &[Ability::Dexterity, Ability::Strength],
            armor: false,
            against: Immunities::BLUNT,
        }),
        &[
            Step::Names("You attempt to kick ", ", but fall flat on your face.\n\r"),
            Step::Pays(Mana::Half),
        ],
        &[
            Step::Pays(Mana::All),
            Step::Hurts(&Hurt {
                points: Points::Dice(Dice(|level| (level, 15 * level / 125 + 1))),
                ..HURT
            }),
            Step::Waits(Actor, 2),
        ],
    )],
    ..FEAT
};

/// A monster that has lost its weapon, or was meant to, turns on the actor.
const TURNS_ON_THEM: Step = Step::When(
    If::Both(&If::IsMonster(Target), &If::Not(&If::Sleeps(Target))),
    &[Step::Attacks(Target)],
);

/// `do_disarm`
pub(super) const DISARM: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Not(&If::Wears(Actor, Slot::Wielded)),
            &[tell(Actor, "You need a weapon for this maneuver.\n\r")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[tell(
                Actor,
                "You don't have enough mobility to try and disarm.\n\r",
            )],
        ),
        Step::Stop(
            If::Crowded(Actor, 4),
            &[tell(Actor, "There is no room to disarm!\n\r")],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[tell(
                Actor,
                "That would be funny to see while you are mounted.\n\r",
            )],
        ),
    ],
    trial: BY_THE_STEPS,
    well: &[Step::Either(
        If::TooQuick(Race {
            by_level: |above| if above < 0 { above / 3 } else { above * 3 },
            by_reaction: 10,
        }),
        &[
            Step::Tires(5),
            openly("You try to disarm $N, but fail miserably.", To::Actor),
            all_see("$n does a nifty fighting move, but then falls on $s butt."),
            Step::Sits(Actor),
            TURNS_ON_THEM,
            Step::Waits(Actor, 3),
        ],
        &[
            Step::Tires(10),
            Step::Either(
                If::Wears(Target, Slot::Wielded),
                &[
                    Step::Disarms {
                        seen: "$n makes an impressive fighting move.",
                        mine: "You send $p flying from $N's grasp.",
                        theirs: "$p flies from your grasp.",
                    },
                    Step::Waits(Target, 2),
                ],
                &[
                    openly(
                        "You try to disarm $N, but $E doesn't have a weapon.",
                        To::Actor,
                    ),
                    all_see("$n makes an impressive fighting move, but does little more."),
                ],
            ),
            TURNS_ON_THEM,
            Step::Waits(Actor, 1),
        ],
    )],
    ..FEAT
};
