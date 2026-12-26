//! The skills that hurt all around whom somebody may hurt. They are entries of the same table as all
//! [`feats`](super::feats).

use super::feats::{BY_ONE_DRAW, FEAT, Feat, cost, own};
use super::using::{Draw, Mana, Trial};
use crate::slot::Slot;
use crate::spells::gives::Who::Actor;
use crate::spells::gives::{Burst, Dice, If, Points, Save, Step, seen, tell};
use crate::spells::saving::Saving;

const WHIRLS: Step = Step::All(&[
    own("You stretch out your arms, your weapon fully extended and start swinging in a circle!"),
    seen(
        Actor,
        "$n stretches out $s arms and start swinging around like a madman!",
    ),
    Step::Tires(40),
]);

const BLADES: Burst = Burst {
    points: Points::Whirl { hits: true },
    each: &[
        seen(
            Actor,
            "$n whirls around in a circle, hitting everyone with $s weapon!",
        ),
        own("Everyone around you gasp in pain from your insane flail!"),
    ],
    near: "Your a bit dizzy now.",
    save: None,
    recoils: None,
};

/// `do_flail`
pub(super) const FLAIL: Feat = Feat {
    before: &[
        Step::Stop(
            If::Not(&If::Wears(Actor, Slot::Wielded)),
            &[tell(
                Actor,
                "You swing around with your fingers extended...tickle, tickle\n\r",
            )],
        ),
        Step::Stop(
            If::Not(&If::Armed(Actor)),
            &[Step::Print(
                Actor,
                "You must have a proper weapon equipped to flail.\n\r",
            )],
        ),
    ],
    trial: BY_ONE_DRAW,
    well: &[WHIRLS, Step::Bursts(&BLADES), Step::Waits(Actor, 2)],
    badly: &[
        WHIRLS,
        Step::Bursts(&Burst {
            points: Points::Whirl { hits: false },
            ..BLADES
        }),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

const CLOSES_THEIR_EYES: Step = Step::All(&[
    own("You close your eyes and muster a blast of enormous psychic energy..."),
    seen(
        Actor,
        "$n closes $s eyes and musters a blast of enormous psychic energy...",
    ),
]);

const PAIN: Burst = Burst {
    points: Points::Dice(Dice(|level| (level, 9))),
    each: &[],
    near: "Your head throbs painfully for a moment.",
    save: Some(Save {
        against: Saving::Spell,
        bonus: 0,
    }),
    recoils: None,
};

/// `do_brainstorm`
pub(super) const BRAINSTORM: Feat = Feat {
    trial: Trial {
        draw: Draw::Known,
        well: cost(Mana::All, 0),
        badly: cost(Mana::All, 0),
    },
    well: &[
        CLOSES_THEIR_EYES,
        Step::Bursts(&PAIN),
        Step::Waits(Actor, 2),
    ],
    badly: &[
        CLOSES_THEIR_EYES,
        Step::Bursts(&Burst {
            points: Points::Nothing,
            ..PAIN
        }),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};

const FLIES_APART: Step = Step::All(&[
    own("You get an evil look in your eyes, as shards of your body fly around the room."),
    seen(
        Actor,
        "$n sends pieces of $s body flying in every direction!",
    ),
    // What a brainstorm costs, though the table asks for less.
    Step::Drains(50),
]);

const SHARDS: Burst = Burst {
    points: Points::Dice(Dice(|level| if level < 1 { (1, 1) } else { (level, 3) })),
    each: &[
        seen(Actor, "Pieces of $n's body fly around the room!"),
        own("Shards of your flesh fly around the room!"),
    ],
    near: "You hear the sound of exploding flesh nearby.",
    save: None,
    recoils: Some("\n\rYou are hurt from the effort of exploding yourself.\n\r"),
};

/// `do_explode`. Whoever explodes may die of it.
pub(super) const EXPLODE: Feat = Feat {
    trial: BY_ONE_DRAW,
    well: &[
        FLIES_APART,
        Step::Tires(20),
        Step::Bursts(&SHARDS),
        Step::Waits(Actor, 2),
    ],
    badly: &[
        FLIES_APART,
        Step::Tires(10),
        Step::Bursts(&Burst {
            points: Points::Nothing,
            ..SHARDS
        }),
        Step::Waits(Actor, 2),
    ],
    ..FEAT
};
