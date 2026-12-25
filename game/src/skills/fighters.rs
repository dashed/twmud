//! The skills of those who do not fight alone: to take the place of a friend, to make others fight each
//! other, and to stab somebody from behind who is busy. They are entries of the same table as all
//! [`feats`](super::feats). Who fights whom afterwards is said in [`fight::aims`](crate::fight::aims).

use super::contest::{Ability, Contest};
use super::feats::{FEAT, Feat, Whom, between, cost, own};
use super::table::Skill;
use super::using::{Draw, Mana, Trial};
use crate::slot::Slot;
use crate::spells::gives::Who::{Actor, Target};
use crate::spells::gives::{If, Step, tell};
use crate::telling::To;
use crate::world::flags::{Immunities, MonsterFlags};

/// Nothing is drawn before the steps, and they say what it costs.
const BY_THE_STEPS: Trial = Trial {
    draw: Draw::Nothing,
    ..BY_ONE_DRAW
};

/// One draw decides, and the steps say what it costs.
const BY_ONE_DRAW: Trial = Trial {
    draw: Draw::Known,
    well: cost(Mana::Nothing, 0),
    badly: cost(Mana::Nothing, 0),
};

/// Also whoever does not see who does it reads this.
const fn openly(text: &'static str, to: To) -> Step {
    Step::Between {
        by: Actor,
        text,
        to,
        hidden: false,
    }
}

// ---- Instead of somebody else ----

const NOBODY_FIGHTS_THEM: Step = Step::Stop(
    If::Not(&If::Attacked),
    &[openly("But nobody is fighting $M?", To::Actor)],
);

const TAKES_THEIR_PLACE: Step = Step::All(&[
    tell(Actor, "$CGBanzai!$Cw To the rescue...$CN\n\r"),
    Step::Between {
        by: Target,
        text: "$CGYou are rescued by $N, you are confused!",
        to: To::Actor,
        hidden: false,
    },
    openly("$Cg$n $CGheroically rescues $Cg$N.$CN", To::Room),
    Step::Relieves,
    Step::Waits(Target, 2),
]);

const STAYS_BEHIND: Step = Step::All(&[
    openly("$CYYou try to rescue $N but fail utterly.", To::Actor),
    between("$CY$n tries to rescue you but fails utterly.", To::Other),
    between("$CY$n tries to rescue $N but fails utterly.", To::Room),
]);

/// `do_rescue`
pub(super) const RESCUE: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Faces(Actor),
            &[tell(
                Actor,
                "How can you rescue someone you are trying to kill?\n\r",
            )],
        ),
        Step::Stop(
            If::Crowded(Target, 3),
            &[tell(
                Actor,
                "$CwYou can't get close enough to them to rescue!\n\r",
            )],
        ),
        NOBODY_FIGHTS_THEM,
        Step::Stop(
            If::Tired(Actor, 10),
            &[own("You don't have enough mobility to attempt a rescue.")],
        ),
    ],
    trial: BY_ONE_DRAW,
    well: &[Step::Tires(10), TAKES_THEIR_PLACE],
    badly: &[Step::Tires(5), STAYS_BEHIND],
    ..FEAT
};

/// `do_taunt`: a rescue in all but what it takes, also in what is read of it.
pub(super) const TAUNT: Feat = Feat {
    before: &[
        Step::Stop(
            If::Faces(Actor),
            &[tell(
                Actor,
                "How can you taunt someone you are trying to kill?\n\r",
            )],
        ),
        Step::Stop(
            If::Crowded(Target, 3),
            &[tell(
                Actor,
                "$CwYou can't get close enough for them to hear you!\n\r",
            )],
        ),
        NOBODY_FIGHTS_THEM,
        Step::Stop(
            If::Drained(Actor, 20),
            &[own("You don't have enough energy to taunt them")],
        ),
    ],
    well: &[Step::Drains(20), TAKES_THEIR_PLACE],
    badly: &[Step::Drains(10), STAYS_BEHIND],
    ..RESCUE
};

/// `do_heroic_rescue`
pub(super) const HEROIC_RESCUE: Feat = Feat {
    before: &[
        Step::Stop(
            If::Not(&If::Battle),
            &[tell(Actor, "But there is no battle here!?!?\n\r")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[tell(
                Actor,
                "You are too low on mobility to attempt a rescue.\n\r",
            )],
        ),
    ],
    trial: BY_ONE_DRAW,
    well: &[
        Step::Tires(10),
        Step::Around {
            of: Actor,
            text: "$n leaps heroically to the front of the battle!",
            hidden: false,
        },
        tell(Actor, "You heroically leap to the front of the battle!\n\r"),
        Step::RelievesAll(&[
            between("$n leaps to your rescue, you are confused!", To::Other),
            own("You rescue $N!"),
            between("$n rescues $N!", To::Room),
        ]),
        Step::Waits(Actor, 2),
    ],
    badly: &[
        Step::Tires(5),
        tell(
            Actor,
            "You try to plow your way to the front of the battle but stumble.\n\r",
        ),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

// ---- Two others ----

const DIVERTS: Contest = Contest {
    between_equals: 10,
    counts: &[Ability::Dexterity, Ability::Intelligence, Ability::Wisdom],
    armor: false,
    against: Immunities(0),
};

/// Whoever fights nobody is not asked whom they mean.
const NOBODY_TO_DIVERT: Feat = Feat {
    trial: BY_THE_STEPS,
    well: &[tell(
        Actor,
        "You have to be fighting someone to divert them!",
    )],
    ..FEAT
};

/// `do_divert`
pub(super) const DIVERT: Feat = Feat {
    instead: Some((If::Not(&If::Fights(Actor)), &NOBODY_TO_DIVERT)),
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Plays(Target),
            &[tell(Actor, "$CgHey, no diverting to players!!!\n\r")],
        ),
        Step::Stop(
            If::Faces(Actor),
            &[tell(Actor, "You can't make someone fight themselves!")],
        ),
        Step::Stop(
            If::Rides(Target),
            &[tell(Actor, "$CYThey can't fight someone on a horse!\n\r")],
        ),
        Step::Stop(
            If::Crowded(Actor, 6),
            &[tell(
                Actor,
                "$CYThere are too many people watching you!\n\r",
            )],
        ),
        // The server also refuses somebody whom six attack, which nobody ever reads: `target.rs` finds
        // no such person.
    ],
    trial: BY_THE_STEPS,
    well: &[
        Step::Either(
            If::LosesToTheEnemy(DIVERTS),
            &[
                Step::Tires(10),
                openly(
                    "$CYYou try to divert the fight to $N but fail utterly.",
                    To::Actor,
                ),
                between(
                    "$CY$n tries to divert the fight over your way, but failed!.",
                    To::Other,
                ),
                between(
                    "$CY$n tries to divert the fight to $N but fails utterly.",
                    To::Room,
                ),
            ],
            &[
                Step::Tires(15),
                tell(Actor, "$CGYaa!$Cw they fell for it!$CN\n\r"),
                Step::TellsTheEnemy("$CG$n have turned to $N!"),
                openly("$Cg$n $CGdiverts the fight to $Cg$N.$CN", To::Room),
                Step::Diverts,
            ],
        ),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

// ---- From behind ----

/// What keeps somebody from the back of whom they want to stab.
const IS_OUT_OF_REACH: Step = Step::All(&[
    Step::Stop(
        If::Has(Target, MonsterFlags::HUGE),
        &[openly("$N is MUCH too large to backstab", To::Actor)],
    ),
    Step::Stop(
        If::Not(&If::Wears(Actor, Slot::Wielded)),
        &[tell(
            Actor,
            "You poke him in the ribs with your finger.\n\r",
        )],
    ),
    Step::Stop(
        If::Rides(Actor),
        &[tell(
            Actor,
            "You couldn't possibly sneak up on someone while riding this beast!\n\r",
        )],
    ),
    Step::Stop(
        If::Rides(Target),
        &[tell(
            Actor,
            "You can't possibly jump over their mount and backstab!\n\r",
        )],
    ),
    Step::Stop(
        If::Crowded(Target, 4),
        &[tell(
            Actor,
            "You can't get close enough to them to backstab!\n\r",
        )],
    ),
    Step::Stop(
        If::Not(&If::Stabs(Actor)),
        &[tell(
            Actor,
            "Only piercing or stabbing weapons can be used to backstab.\n\r",
        )],
    ),
]);

/// Whoever was stabbed and has not died of it may turn on who did it, and forgets it in no case.
const IS_NOTICED: Step = Step::When(
    If::Faces(Actor),
    &[
        Step::When(
            If::Infuriated,
            &[
                openly(
                    "$N is infuriated by your attack and turns to face you!",
                    To::Actor,
                ),
                between("$N is infuriated and turns to face $n!", To::Room),
                Step::Between {
                    by: Target,
                    text: "You are infuriated by $N's attack and turn to face them!",
                    to: To::Actor,
                    hidden: false,
                },
                Step::Faces(Target),
            ],
        ),
        Step::Hates,
    ],
);

/// `do_backstab`
pub(super) const BACKSTAB: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Crowded(Actor, 1),
            &[tell(
                Actor,
                "There's no way to reach that back while you're fighting!\n\r",
            )],
        ),
        Step::Stop(
            If::Fights(Actor),
            &[tell(Actor, "You're too busy to backstab.\n\r")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[tell(
                Actor,
                "You are too low on movement to sneak up and backstab.\n\r",
            )],
        ),
        IS_OUT_OF_REACH,
    ],
    trial: BY_THE_STEPS,
    well: &[
        Step::Stabs { circles: false },
        IS_NOTICED,
        Step::Waits(Actor, 1),
    ],
    ..FEAT
};

/// The same with 376, in the middle of a fight. Whom it is for is asked as for a backstab: they have to
/// be named.
pub(super) const CIRCLE: Feat = Feat {
    whom: Whom::NamedAsFor(Skill::Backstab),
    before: &[
        Step::Stop(
            If::Faces(Target),
            &[openly(
                "$E's paying far too much attention to you.",
                To::Actor,
            )],
        ),
        Step::Stop(
            If::Not(&If::Fights(Actor)),
            &[tell(
                Actor,
                "You would be better off to backstab first.\n\r",
            )],
        ),
        Step::Stop(
            If::Tired(Actor, 15),
            &[tell(
                Actor,
                "You are too low on movement to circle around for another backstab.\n\r",
            )],
        ),
        IS_OUT_OF_REACH,
    ],
    well: &[
        between("$n circles around behind $N for a backstab...", To::Room),
        own("You circle around behind $N for a backstab..."),
        tell(
            Target,
            "You notice some movement out of the corner of your eye.\n\r",
        ),
        Step::Stabs { circles: true },
        IS_NOTICED,
        Step::Waits(Actor, 1),
    ],
    ..BACKSTAB
};
