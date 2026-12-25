//! The skills with which somebody attacks one other: with the mind, with a shield, with bare hands, by
//! a trick, or by holding them. They are entries of the same table as all [`feats`](super::feats).

use super::contest::{Ability, Contest, Race, Stun};
use super::feats::{FEAT, Feat, Whom, between, cost, of_the_mind, openly, own, stares, usual};
use super::table::Skill;
use super::using::{Draw, Mana, Trial};
use crate::slot::Slot;
use crate::spells::gives::Who::{Actor, Target};
use crate::spells::gives::{
    By, Dice, GIFT, Gift, HURT, Hurt, If, Pace, Points, Step, on, seen, tell,
};
use crate::spells::saving::Saving;
use crate::telling::To;
use crate::world::flags::{AffectFlags, Immunities};

/// Nothing is drawn before the steps, and they say what it costs.
const BY_THE_STEPS: Trial = Trial {
    draw: Draw::Nothing,
    well: cost(Mana::Nothing, 0),
    badly: cost(Mana::Nothing, 0),
};

/// It costs all that it can however it goes, and one more round has to be waited for in the end.
const ALL_OF_IT: Trial = Trial {
    draw: Draw::Known,
    well: cost(Mana::All, 0),
    badly: cost(Mana::All, 0),
};

const TOO_TIRED_TO_PINCH: &str = "You don't have enough energy left to perform this manuever.\n\r";

// ---- With the mind ----

/// `do_psi_attack` with 422. Water changes what is read, and nothing else.
pub(super) const COMBUSTION: Feat = Feat {
    draws: Some(Dice(|level| (level, 7))),
    whom: Whom::Named,
    begins: &[
        Step::When(
            If::UnderWater,
            &[
                own("You have trouble igniting $N, with all the water."),
                seen(Actor, "You notice the flames do not seem to catch as fast."),
            ],
        ),
        stares(),
    ],
    trial: ALL_OF_IT,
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

/// The same with 423. It throws down whoever does not save themselves.
pub(super) const THOUGHT_THROW: Feat = Feat {
    draws: Some(Dice(|level| (level, 5))),
    begins: &[stares()],
    well: &[
        Step::Hurts(&Hurt {
            unsaved: &[Step::Sits(Target)],
            ..of_the_mind(Points::Drawn)
        }),
        Step::Waits(Actor, 1),
    ],
    ..COMBUSTION
};

/// The same with 424.
pub(super) const CONSTRICT: Feat = Feat {
    draws: Some(Dice(|level| (level, 3))),
    begins: &[stares()],
    ..COMBUSTION
};

/// `do_ego_whip`
pub(super) const EGO: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Fights(Actor),
            &[tell(
                Actor,
                "$CgYou can't do that when you are fighting!\n\r",
            )],
        ),
        Step::Stop(
            If::UnderIt(Target),
            &[own("$N is already feeling pretty lousy.")],
        ),
    ],
    trial: usual(2),
    well: &[
        Step::Gift(Gift {
            on: on::HIT_AND_DAMAGE,
            by: By::ActorLevel(|level| -level / 10),
            mana: 4,
            ..GIFT
        }),
        Step::Gift(Gift {
            on: on::DEXTERITY,
            by: By::ActorLevel(|level| -level / 20),
            mana: 4,
            ..GIFT
        }),
        own("You demoralize $N!"),
        between("$n concentrates and emotionally whips $N...", To::Room),
        between("$N suddenly gets a depressed look in $s eyes!", To::Room),
        between("$n emotionally $CgDestroys $CYYOU!", To::Other),
        Step::Attacks(Actor),
    ],
    badly: &[
        openly("You try to whip $N emotionally, but fail.", To::Actor),
        between("$n tries to whip $N but fails.", To::Room),
        Step::Attacks(Actor),
    ],
    ..FEAT
};

const AWES: Contest = Contest {
    between_equals: 30,
    counts: &[
        Ability::Intelligence,
        Ability::Wisdom,
        Ability::Constitution,
    ],
    armor: false,
    against: Immunities::ENERGY,
};

/// `do_awe`. It takes more mana than the table of the skills asks for, and whoever has less has none
/// left.
pub(super) const AWE: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::Not(&If::Fights(Actor)),
        &[tell(Actor, "$CrYou must be fighting someone!\n\r")],
    )],
    trial: BY_THE_STEPS,
    well: &[
        Step::Either(
            If::Loses(AWES),
            &[
                Step::Drains(10),
                openly("$CbYou try to subdue $N, but you fail!", To::Actor),
                openly("$Cr$n tried to subdue you, but failed!", To::Other),
                openly(
                    "$Cr$n tried to subdue $ with $s mind, but failed!",
                    To::Room,
                ),
                Step::Faces(Target),
            ],
            &[
                Step::Drains(20),
                own("$CbYou subdue $N, they no longer want to fight you!"),
                openly(
                    "$Cr$n is $cbamazing, $Cwyou don't want to fight anymore.",
                    To::Other,
                ),
                between("$Cr$n subdues $N with $s mind!", To::Room),
                Step::StopsFighting(Target),
            ],
        ),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

// ---- With a weapon, a shield or bare hands ----

/// The immunities that make it harder are those against cold and energy, as in the server.
const fn gouges(between_equals: i32) -> Contest {
    Contest {
        between_equals,
        counts: &[Ability::Dexterity, Ability::Strength, Ability::Constitution],
        armor: false,
        against: Immunities(Immunities::COLD.0 | Immunities::ENERGY.0),
    }
}

/// How well somebody still fights without eyes.
const fn blinded(by: fn(i32) -> i32) -> Step {
    Step::Gift(Gift {
        of: Some(Skill::Blindness),
        on: on::HIT_AND_DAMAGE,
        by: By::ActorLevel(by),
        hours: |_| 10,
        mana: 1,
        ..crate::spells::gives::affected(AffectFlags::BLIND)
    })
}

const FAILS_TO_GOUGE: &[Step] = &[
    Step::Tires(10),
    openly(
        "$CYYou tried to gouge $N's eyes out, but failed!",
        To::Actor,
    ),
    between("$CY$n tried to gouge your eyes out!", To::Other),
    between("$CY$n tried to gouge $N eyes out!", To::Room),
];

const GOUGES: &[Step] = &[
    openly("$CYYou gouge $N's eyes!", To::Actor),
    between("$CY$n gouges your eyes out! You can't see!", To::Other),
    between("$CY$n gouged $N's eyes out!", To::Room),
    Step::Either(
        If::Masters(Target, Skill::BlindFighting),
        &[
            blinded(|level| -(level / 15).max(1)),
            tell(Actor, "$CgThough blinded, they still fight well!\n\r"),
        ],
        &[blinded(|level| -(level / 5).max(1))],
    ),
];

/// `do_gouge`. Whoever wins the contest fails, as in the server: that may be an oversight, which is for
/// the owner to say. More of those who sneak win it there, but nobody sneaks by an effect of this name.
pub(super) const GOUGE: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Affected(Target, AffectFlags::BLIND),
            &[tell(Actor, "They don't have any eyes to gouge out!")],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[tell(Actor, "You will have to get down first.")],
        ),
        Step::Stop(
            If::Rides(Target),
            &[tell(
                Actor,
                "You can't reach them while they are on that horse!",
            )],
        ),
        Step::Stop(
            If::Both(
                &If::Wears(Actor, Slot::Wielded),
                &If::Not(&If::Stabs(Actor)),
            ),
            &[tell(
                Actor,
                "Only piercing or stabbing weapons can be used to gouge.\n\r",
            )],
        ),
    ],
    trial: BY_THE_STEPS,
    well: &[
        Step::Either(
            If::Crowded(Target, 6),
            &[Step::Either(If::Loses(gouges(30)), GOUGES, FAILS_TO_GOUGE)],
            &[Step::Either(If::Loses(gouges(20)), GOUGES, FAILS_TO_GOUGE)],
        ),
        Step::Attacks(Actor),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

const PUNCHES: Contest = Contest {
    between_equals: 10,
    counts: &[Ability::Dexterity, Ability::Strength],
    armor: true,
    against: Immunities::BLUNT,
};

/// `do_shield_punch`
pub(super) const SHIELD_PUNCH: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::Not(&If::Wears(Actor, Slot::Shield)),
        &[tell(
            Actor,
            "How can you do a shield punch without a shield!?  \n\r",
        )],
    )],
    trial: BY_THE_STEPS,
    well: &[
        Step::Hurts(&Hurt {
            points: Points::Shield,
            meanwhile: &[
                Step::Stop(
                    If::Loses(PUNCHES),
                    &[
                        Step::Tires(10),
                        Step::Counts {
                            text: "$CgYou tried to punch $N with your shield but you failed!$CN",
                            hits: false,
                        },
                        openly(
                            "$Cg$n tried to punch $N with $s shield, but failed!$CN",
                            To::Room,
                        ),
                        openly("$Cg$n just tried to punch YOU!$CN", To::Other),
                        Step::Attacks(Actor),
                        Step::Waits(Actor, 1),
                    ],
                ),
                Step::Counts {
                    text: "$CrPOW!$CN What a $CyPUNCH!$CN",
                    hits: true,
                },
                between("$n hits $N with $s shield! $CrPOW!$CN", To::Room),
                between(
                    "$n just $CyPUNCHED$CN you with $s shield! $CrPOW!$CN",
                    To::Other,
                ),
                Step::Tires(20),
            ],
            then: &[Step::Attacks(Actor)],
            ..HURT
        }),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// Some flags of the first word have the bits of the number of this skill, and whoever has one of them
/// does not strike back, as in the server.
const DOES_NOT_STRIKE_BACK: AffectFlags = AffectFlags(Skill::Pinch.number() as u64);

/// `do_pinch`
pub(super) const PINCH: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(If::Tired(Actor, 20), &[tell(Actor, TOO_TIRED_TO_PINCH)]),
        Step::Stop(
            If::Wears(Actor, Slot::Wielded),
            &[tell(
                Actor,
                "You can not pinch while wielding a weapon.\n\r",
            )],
        ),
    ],
    trial: BY_THE_STEPS,
    begins: &[Step::Tires(20)],
    well: &[Step::Either(
        If::Saved(Saving::Paralysis, 4),
        &[
            own("You fail to stun $N with a nerve pinch!"),
            between("$n just tried to stun you with a nerve pinch!", To::Other),
            between("$n fails to stun $N with a nerve pinch!", To::Room),
            Step::Attacks(Target),
            Step::When(
                If::Both(
                    &If::Not(&If::Stunned(Target)),
                    &If::Not(&If::Affected(Target, DOES_NOT_STRIKE_BACK)),
                ),
                &[Step::Hurts(&Hurt {
                    by: Target,
                    points: Points::Weapon { times: 1 },
                    ..HURT
                })],
            ),
            Step::Waits(Actor, 3),
        ],
        &[
            between("$n stuns $N with a nerve pinch!", To::Room),
            between("$n stuns you with a nerve pinch!", To::Other),
            own("You stun $N with a nerve pinch!"),
            Step::Paralyses(Stun::Pinch),
            Step::Drops,
            Step::Attacks(Actor),
            Step::Waits(Actor, 2),
        ],
    )],
    ..FEAT
};

// ---- By a trick ----

/// A monster that is awake, and has nobody to fight yet, turns on whoever did this.
const TAKES_IT_BADLY: Step = Step::When(
    If::Both(&If::IsMonster(Target), &If::Not(&If::Sleeps(Target))),
    &[Step::Attacks(Target)],
);

/// `do_feint`
pub(super) const FEINT: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Not(&If::Wears(Actor, Slot::Wielded)),
            &[tell(
                Actor,
                "You need a weapon first with which to feint.\n\r",
            )],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[tell(
                Actor,
                "You don't have enough mobility to try and feint\n\r.",
            )],
        ),
        Step::Stop(
            If::Crowded(Actor, 6),
            &[tell(Actor, "There is no room to feint!\n\r")],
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
    well: &[
        Step::Either(
            If::TooQuick(Race {
                harder: 25,
                quick: &[Ability::Dexterity],
            }),
            &[
                Step::Tires(5),
                openly(
                    "You try to make a feinting attack but fail miserably.",
                    To::Actor,
                ),
                Step::Around {
                    of: Actor,
                    text: "$n executes an odd fighting move.",
                    hidden: false,
                },
                openly("You see an openining in $n's defenses!.", To::Other),
                Step::Paces(Target, Pace::More),
            ],
            &[
                Step::Tires(15),
                Step::Around {
                    of: Actor,
                    text: "$n makes a feinting attack.",
                    hidden: false,
                },
                openly("You make a feinting attack and confuse $N.", To::Actor),
                openly(
                    "$N deftly dodges your attack. You are on the defensive!",
                    To::Other,
                ),
                Step::Waits(Target, 2),
                Step::Paces(Target, Pace::Fewer),
            ],
        ),
        TAKES_IT_BADLY,
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// `do_fury`. It gives as many blows if it goes badly, and only tires more.
pub(super) const FURY: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Tired(Actor, 155),
            &[tell(
                Actor,
                "Entering the state of fury with such low mobility would be too dangerous!\n\r.",
            )],
        ),
        Step::Stop(
            If::Crowded(Actor, 6),
            &[tell(
                Actor,
                "There is no room to enter a state of fury!\n\r",
            )],
        ),
        Step::Stop(
            If::Rides(Actor),
            &[tell(
                Actor,
                "That would be funny to see while you are mounted.\n\r",
            )],
        ),
    ],
    begins: &[Step::Tires(55)],
    trial: BY_THE_STEPS,
    well: &[
        Step::Either(
            If::TooQuick(Race {
                harder: 35,
                quick: &[Ability::Dexterity, Ability::Wisdom],
            }),
            &[
                openly(
                    "You enter the state of fury, but waste additional stamina!",
                    To::Actor,
                ),
                Step::Tires(100),
            ],
            &[openly("You enter the state of fury against $N!", To::Actor)],
        ),
        Step::Around {
            of: Actor,
            text: "$n enters the state of fury!",
            hidden: false,
        },
        openly("$N Enters the state of fury against you!", To::Other),
        Step::Paces(Actor, Pace::Twice),
        TAKES_IT_BADLY,
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

// ---- By holding somebody ----

const LETS_GO: Feat = Feat {
    whom: Whom::Held("You hold nobody.\n\r"),
    trial: BY_THE_STEPS,
    well: &[
        openly("You release $N from your binding grip!", To::Actor),
        openly("$n releases you from $s binding grip!", To::Other),
        between("$n releases $N from $s binding grip!", To::Room),
        Step::Releases(Actor),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

const IS_HELD: Feat = Feat {
    trial: BY_THE_STEPS,
    well: &[tell(
        Actor,
        "You're a little too tied up yourself to try that.\n\r",
    )],
    ..FEAT
};

/// `do_bind`. Whoever holds somebody lets them go by it.
pub(super) const BIND: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::Held(Target),
        &[openly("$N is already bound.", To::Actor)],
    )],
    instead: &[(If::Holds(Actor), &LETS_GO), (If::Held(Actor), &IS_HELD)],
    begins: &[
        Step::When(If::Fights(Actor), &[Step::StopsFighting(Actor)]),
        Step::Attacks(Actor),
    ],
    trial: Trial {
        draw: Draw::Nothing,
        ..ALL_OF_IT
    },
    well: &[
        Step::Either(
            If::GetsAway(0, Immunities::HOLD),
            &[
                openly("You try to bind $N but $E throws you off!", To::Actor),
                openly("$n tries to bind you but you throw $m off!", To::Other),
                between("$n tries to bind $N but gets thrown off!", To::Room),
                Step::Sits(Actor),
            ],
            &[
                openly(
                    "You pounce on $N and bind $M in a crushing grip!",
                    To::Actor,
                ),
                openly(
                    "$n pounces on you and binds you in a crushing grip!",
                    To::Other,
                ),
                between(
                    "$n pounces on $N and binds $M in a crushing grip!",
                    To::Room,
                ),
                Step::When(If::Fights(Target), &[Step::StopsFighting(Target)]),
                Step::Attacks(Target),
                Step::Holds,
            ],
        ),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// `do_contract`
pub(super) const CONTRACT: Feat = Feat {
    whom: Whom::Held("You need to be binding your victim first.\n\r"),
    trial: Trial {
        draw: Draw::Nothing,
        ..ALL_OF_IT
    },
    well: &[
        Step::Hurts(&Hurt {
            points: Points::Dice(Dice(|level| (10, level))),
            meanwhile: &[
                tell(Actor, "You contract...\n\r"),
                seen(Actor, "$n contracts..."),
            ],
            misses: Some(If::Fails),
            ..of_the_mind(Points::Nothing)
        }),
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};
