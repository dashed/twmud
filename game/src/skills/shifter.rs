//! What shapeshifters make of their own body, for as long as they have the mana, or until they come back:
//! skills.c. How they become something that has died is in `shifting`.

use super::feats::{Choice, FEAT, Feat, Off, usual};
use super::table::Skill;
use super::using::{Cost, Mana, Trial};
use crate::class::Class;
use crate::effects::change::On;
use crate::effects::lasting::{Form, Hands};
use crate::shapes::{COCOON as A_COCOON, Guise, POOL};
use crate::slot::Slot;
use crate::spells::gives::Who::Actor;
use crate::spells::gives::{By, GIFT, Gift, If, Step, affected, seen, tell};
use crate::world::flags::{AffectFlags, MonsterFlags};

/// What hands hold and wear that are weapons: `shifter_form_test` in act.info.c.
pub const FORMED: &[Slot] = &[
    Slot::RightFinger,
    Slot::LeftFinger,
    Slot::Hands,
    Slot::Shield,
    Slot::RightWrist,
    Slot::LeftWrist,
    Slot::Wielded,
    Slot::Held,
    Slot::Loaded,
];

/// What is covered by armor plating: `shifter_plate_test`.
pub const PLATED: &[Slot] = &[Slot::Body, Slot::Legs, Slot::Arms];

/// What extra arms can hold.
pub const IN_ARMS: &[Slot] = &[Slot::Light, Slot::Shield, Slot::Wielded, Slot::Held];

/// From this level on they grow two of them instead of one.
pub const TWO_LIMBS_AT: u8 = 50;

/// How extra arms end, whether they are reabsorbed or there is no mana for them.
pub const ARMS_ARE_GONE: &str = "As your extra hands disappear and your normal hands reform, your \
                                 held items fall into your inventory.\n\r";

/// Whoever did it badly may try again at once.
const TRIAL: Trial = Trial {
    badly: Cost {
        mana: Mana::Half,
        rounds: 0,
    },
    ..usual(2)
};

/// Whoever did it well has to wait too, but in the new shape: that comes with it.
pub(super) const INTO_A_SHAPE: Trial = Trial {
    well: Cost {
        mana: Mana::All,
        rounds: 0,
    },
    ..TRIAL
};

pub(super) const MELT: Feat = Feat {
    for_players: true,
    before: &[Step::Stop(
        If::Has(Actor, MonsterFlags::LIQUID),
        &[tell(Actor, "You are already in a liquid state.\n\r")],
    )],
    trial: INTO_A_SHAPE,
    well: &[Step::Becomes(&Guise {
        kind: POOL,
        reads: [
            "Your flesh liquifies and melts into a formless pool!\n\r",
            "$n's flesh liquifies and melts into a formless pool!",
        ],
        drops_all: true,
    })],
    badly: &[
        tell(
            Actor,
            "You attempt to liquify but lose your concentration.\n\r",
        ),
        seen(Actor, "$n tries to liquify but loses $s concentration."),
    ],
    ..FEAT
};

pub(super) const COCOON: Feat = Feat {
    for_players: true,
    before: &[Step::Stop(
        If::Has(Actor, MonsterFlags::LIQUID),
        &[tell(Actor, "You are already in a regenerative state.\n\r")],
    )],
    trial: INTO_A_SHAPE,
    well: &[Step::Becomes(&Guise {
        kind: A_COCOON,
        reads: [
            "You liquify and withdraw into an opaque cocoon!\n\r",
            "$n liquifies and withdraws into an opaque cocoon!",
        ],
        drops_all: false,
    })],
    badly: &[
        tell(
            Actor,
            "You attempt to cocoon but lose your concentration.\n\r",
        ),
        seen(Actor, "$n tries to cocoon but loses $s concentration."),
    ],
    ..FEAT
};

/// With a tenth of their levels, and with one at least.
const fn tenth(level: i32) -> i32 {
    if level < 20 { 1 } else { level / 10 }
}

pub(super) const CHAMELEON: Feat = Feat {
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: true,
        steps: &[
            tell(
                Actor,
                "You become visible as your skin returns to normal.\n\r",
            ),
            seen(Actor, "$n becomes visible as $s skin returns to normal."),
            Step::Free(Actor, Skill::ChameleonSkin),
        ],
    }),
    trial: TRIAL,
    well: &[
        tell(
            Actor,
            "Your skin takes on chameleon properties and melds into the scenery.\n\r",
        ),
        seen(
            Actor,
            "$n's skin takes on chameleon properties and melds into the scenery.",
        ),
        Step::Gift(Gift {
            mana: 5,
            form: Form::Body,
            ..affected(AffectFlags::HIDE)
        }),
    ],
    badly: &[
        tell(Actor, "You try to meld into the background but fail.\n\r"),
        seen(Actor, "$n tries to meld into the background but fails."),
    ],
    ..FEAT
};

pub(super) const PLATE: Feat = Feat {
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: true,
        steps: &[
            tell(Actor, "Your armor plating returns to normal skin.\n\r"),
            seen(Actor, "$n's armor plating return to normal skin."),
            Step::Free(Actor, Skill::Plate),
        ],
    }),
    trial: TRIAL,
    well: &[
        Step::TakesOff(PLATED),
        Step::Gift(Gift {
            on: On::Armor,
            by: By::ActorLevel(|level| -25 * tenth(level)),
            mana: 5,
            form: Form::Body,
            ..GIFT
        }),
        tell(
            Actor,
            "You form your skin into defensive armor plating.\n\r",
        ),
        seen(Actor, "$n forms $s skin into defensive armor plating."),
    ],
    badly: &[
        tell(
            Actor,
            "You try to form your skin into armor plating but lose your concentration.\n\r",
        ),
        seen(
            Actor,
            "$n tries to form $s skin into armor plating but loses $s concentration.",
        ),
    ],
    ..FEAT
};

/// Whoever has wings has to be able to use the skill still, to be rid of them.
pub(super) const WINGS: Feat = Feat {
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: false,
        steps: &[
            tell(Actor, "You reasorb your mighty wings!\n\r"),
            seen(Actor, "$n's mighty wings are reasorbed into his body."),
            Step::Free(Actor, Skill::Wings),
        ],
    }),
    well: &[
        Step::Show(Actor, "Powerful wings sprout from your back."),
        seen(Actor, "Powerful wings sprout from $n's back."),
        Step::Gift(Gift {
            mana: 5,
            ..affected(AffectFlags::FLYING)
        }),
    ],
    badly: &[
        Step::Show(
            Actor,
            "You try to form wings, but can't seem to concentrate.",
        ),
        seen(
            Actor,
            "Wings start to sprout from $n's back, but then they suddenly retract.",
        ),
    ],
    ..FEAT
};

pub(super) const GILLS: Feat = Feat {
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: false,
        steps: &[
            tell(Actor, "You breathe easier as your gills close up!\n\r"),
            seen(Actor, "$n's gills are reasorbed into his neck."),
            Step::Free(Actor, Skill::Gills),
        ],
    }),
    well: &[
        Step::Show(Actor, "You form scaly gills on your neck."),
        seen(Actor, "$n forms scaly gills on $s neck."),
        Step::Gift(Gift {
            mana: 5,
            ..affected(AffectFlags::WATERBREATH)
        }),
    ],
    badly: &[
        Step::Show(
            Actor,
            "You try to form gills, but can't seem to concentrate.",
        ),
        seen(
            Actor,
            "Gills start to open on $n's neck, but then they suddenly close.",
        ),
    ],
    ..FEAT
};

const ARMS: Step = Step::Gift(Gift {
    mana: 5,
    is_another: true,
    form: Form::Body,
    ..GIFT
});

pub(super) const LIMB: Feat = Feat {
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: true,
        steps: &[
            tell(Actor, "You reabsorb all your limbs.\n\r"),
            seen(Actor, "$n reabsorbs all $s limbs and they disappear."),
            Step::TakesOff(IN_ARMS),
            tell(Actor, ARMS_ARE_GONE),
            Step::Free(Actor, Skill::Limb),
        ],
    }),
    instead: &[(If::LevelIn(Actor, Class::Shifter, TWO_LIMBS_AT), &TWO_LIMBS)],
    trial: Trial {
        well: Cost {
            mana: Mana::All,
            rounds: 1,
        },
        ..TRIAL
    },
    well: &[
        tell(Actor, "An extra arm protrudes from your body.\n\r"),
        seen(Actor, "An extra arm protrudes from $n's body.\n\r"),
        ARMS,
    ],
    badly: &[
        tell(Actor, "You try to grow an extra arm, but fail."),
        seen(Actor, "$n tries to grow an extra arm, but fails."),
    ],
    ..FEAT
};

/// Twice the price, and all of the one if it goes badly.
const TWO_LIMBS: Feat = Feat {
    trial: Trial {
        well: Cost {
            mana: Mana::Twice,
            rounds: 1,
        },
        badly: Cost {
            mana: Mana::All,
            rounds: 0,
        },
        ..TRIAL
    },
    well: &[
        tell(Actor, "Two extra arms protrude from your body.\n\r"),
        seen(Actor, "Two extra arms protrude from $n's body.\n\r"),
        ARMS,
    ],
    badly: &[
        tell(Actor, "You try to grow two extra arms, but fail."),
        seen(Actor, "$n tries to grow two extra arms, but fails."),
    ],
    ..FEAT
};

/// Whoever types no form has their hands back, also if there was nothing to give back.
pub(super) const FORM: Feat = Feat {
    choice: Some(Choice {
        names: "The following forms are possible:\n\r",
        unknown: &[
            "Sorry, that is not an available form.\n\r",
            "Try typing \"form help\" to get a listing.\n\r",
        ],
        kinds: &[
            ("hammers", &HAMMERS),
            ("blades", &BLADES),
            ("lances", &LANCES),
            ("claws", &CLAWS),
        ],
    }),
    off: Some(Off {
        is_on: If::UnderIt(Actor),
        freely: true,
        steps: &[
            tell(
                Actor,
                "Your arms and hands melt and shift, returning to normal.\n\r",
            ),
            seen(
                Actor,
                "$n's arms and hands melt and shift, returning to normal.",
            ),
            Step::Free(Actor, Skill::Form),
        ],
    }),
    ..FEAT
};

const fn weapon(form: Form, on: On, mana: i32, is_another: bool) -> Step {
    Step::Gift(Gift {
        on,
        by: By::ActorLevel(tenth),
        mana,
        is_another,
        form,
        ..GIFT
    })
}

/// Hands that are weapons. Two effects make them so, which can end one after the other.
macro_rules! formed {
    ($name:ident, $word:literal, $hands:ident) => {
        const $name: Feat = Feat {
            before: &[Step::When(
                If::Not(&If::HasHands(Actor)),
                &[
                    tell(
                        Actor,
                        "You grow some arms and hands to form into weapons...\n\r",
                    ),
                    seen(
                        Actor,
                        "$n grows some arms and hands to form into weapons...",
                    ),
                ],
            )],
            trial: TRIAL,
            well: &[
                Step::TakesOff(FORMED),
                weapon(Form::Hands(Hands::$hands), On::DiceAndSides, 3, false),
                weapon(Form::Hands(Hands::$hands), On::HitAndDamage, 2, true),
                tell(
                    Actor,
                    concat!(
                        "Your arms and hands melt and shift, reforming as deadly ",
                        $word,
                        "!\n\r"
                    ),
                ),
                seen(
                    Actor,
                    concat!(
                        "$n's arms and hands melt and shift, reforming as deadly ",
                        $word,
                        "!"
                    ),
                ),
            ],
            badly: &[
                tell(
                    Actor,
                    "You try to form your arms and hands but lose your concentration.\n\r",
                ),
                seen(
                    Actor,
                    "$n tries to form $s arms and hands but loses $s concentration.",
                ),
            ],
            ..FEAT
        };
    };
}

formed!(HAMMERS, "hammers", Hammers);
formed!(BLADES, "blades", Blades);
formed!(LANCES, "lances", Lances);
formed!(CLAWS, "claws", Claws);
