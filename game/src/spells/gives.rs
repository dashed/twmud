//! The spells that put somebody under something for a while: a shield, better eyes, a curse.
//!
//! Each is a short list of [`Step`]s, with what has to be so before. Nothing here says how long an
//! effect lasts in the end or what it changes: [`effects`](crate::effects) does.

use super::harm::{begin, poison};
use super::saving::Saving;
use super::working::{
    Around, Magic, Needs, Source, Working, is_under, level_of, reads, saves, show, show_actor,
};
use crate::class::Class;
use crate::effects::change::Change;
use crate::effects::lasting::{Effect, Joining, Lasts};
use crate::skills::Skill;
use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use crate::world::live::CharacterId;

/// One of the two whom a spell is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Caster,
    /// Whom the spell is for.
    Target,
}

/// What a spell gives.
#[derive(Clone, Copy, Debug)]
pub struct Gives {
    /// A fight comes of it, whether it works or not.
    pub attacks: bool,
    pub needs: Needs,
    /// Before it is known whether it can work.
    pub begins: &'static [Step],
    /// It does nothing to somebody who is under this already.
    pub unless: Unless,
    /// What is read then.
    pub in_vain: &'static [Step],
    /// Whether they can save themselves, with what helps them, and what is read then.
    pub saved: Option<(Saving, i32, &'static [Step])>,
    pub potion: Potion,
    pub steps: &'static [Step],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unless {
    Never,
    /// The spell itself.
    Itself(Who),
    /// The same, or they fight.
    ItselfOrAFight,
    Other(Who, Skill),
    Affected(Who, AffectFlags),
    More(Who, MoreAffectFlags),
}

/// How a potion differs from the same spell when it is cast.
#[derive(Clone, Copy, Debug)]
pub enum Potion {
    Same,
    /// Its level counts for one in so many.
    Weaker(u8),
    /// It lasts for so many hours, by its level.
    Lasts(fn(i32) -> i32),
}

/// One thing that happens.
#[derive(Clone, Copy, Debug)]
pub enum Step {
    Gift(Gift),
    Tell(Who, &'static str),
    /// Told in the way of what somebody does, which nobody reads who sleeps.
    Show(Who, &'static str),
    /// For everybody else in the room. Only whoever sees them reads it if `hidden`.
    Around {
        of: Who,
        text: &'static str,
        hidden: bool,
    },
    /// These only if the spell is of this level or a higher one.
    FromLevel(u8, &'static [Step]),
    /// These only if the caster is of this level or a higher one, in any class.
    ForCaster(u8, &'static [Step]),
    /// These only if it was no potion.
    UnlessDrunk(&'static [Step]),
    /// Whoever the spell is for is poisoned by it, if they are not immune.
    Poison,
}

/// Something that somebody is under from now on.
#[derive(Clone, Copy, Debug)]
pub struct Gift {
    pub to: Who,
    /// The skill whose name it has, if it is not the spell itself.
    pub of: Option<Skill>,
    /// `APPLY_*` in structs.h.
    pub on: i8,
    pub by: By,
    /// Of the first word of flags, or of the second if `on` says so.
    pub flags: i64,
    pub hours: fn(i32) -> i32,
    /// In each hour. Whoever casts it pays with this, for as long as they can, and the hours do not
    /// count. Those are for a spell from an item.
    pub mana: i32,
    /// It stands beside what they are under of the same already, and is not made one with it.
    pub is_another: bool,
}

/// By how much.
#[derive(Clone, Copy, Debug)]
pub enum By {
    /// By the level of the spell.
    Level(fn(i32) -> i32),
    /// The same, with another number for casters of a single class.
    Class {
        pure: fn(i32) -> i32,
        others: fn(i32) -> i32,
    },
    /// The same, with another number if whoever gets it is a warrior, a paladin or a ranger.
    Fighter {
        fighters: fn(i32) -> i32,
        others: fn(i32) -> i32,
    },
}

/// `APPLY_*` in structs.h.
mod on {
    pub const NOTHING: i8 = 0;
    pub const STRENGTH: i8 = 1;
    pub const ARMOR: i8 = 17;
    pub const SAVING_PARALYSIS: i8 = 20;
    pub const SAVING_ROD: i8 = 21;
    pub const SAVING_PETRIFICATION: i8 = 22;
    pub const SAVING_BREATH: i8 = 23;
    pub const SAVING_SPELL: i8 = 24;
    pub const ALL_SAVING: i8 = 25;
    pub const RESISTANT: i8 = 26;
    pub const IMMUNE: i8 = 28;
    pub const HIT_AND_DAMAGE: i8 = 40;
    pub const DICE_AND_SIDES: i8 = 41;
    pub const MORE_FLAGS: i8 = 49;
}

const ANYWHERE: Needs = Needs(&[]);
const NOBODY_ELSE: By = By::Level(|_| 0);

/// What nearly all have in common.
const PLAIN: Gives = Gives {
    attacks: false,
    needs: ANYWHERE,
    begins: &[],
    unless: Unless::Never,
    in_vain: &[],
    saved: None,
    potion: Potion::Same,
    steps: &[],
};

const GIFT: Gift = Gift {
    to: Who::Target,
    of: None,
    on: on::NOTHING,
    by: NOBODY_ELSE,
    flags: 0,
    hours: |_| 0,
    mana: 0,
    is_another: false,
};

const fn tell(who: Who, text: &'static str) -> Step {
    Step::Tell(who, text)
}

/// Whoever does not see them reads nothing.
const fn seen(of: Who, text: &'static str) -> Step {
    Step::Around {
        of,
        text,
        hidden: true,
    }
}

const fn felt(of: Who, text: &'static str) -> Step {
    Step::Around {
        of,
        text,
        hidden: false,
    }
}

const fn affected(flags: AffectFlags) -> Gift {
    Gift {
        flags: flags.0 as i64,
        ..GIFT
    }
}

const fn more(flags: MoreAffectFlags) -> Gift {
    Gift {
        on: on::MORE_FLAGS,
        flags: flags.0 as i64,
        ..GIFT
    }
}

use Who::{Caster, Target};

/// Better eyes.
const INFRAVISION: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::INFRAVISION),
    in_vain: &[tell(Caster, "Nothing seems to happen.\n\r")],
    potion: Potion::Weaker(20),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level,
            mana: 1,
            ..affected(AffectFlags::INFRAVISION)
        }),
        tell(Target, "$CrYour eyes glow red.\n\r"),
        felt(Target, "$Cg$n's$Cr eyes glow red.\n\r"),
    ],
    ..PLAIN
};

const NOTHING_SEEMS: &[Step] = &[Step::Show(Caster, "Nothing seems to happen.")];

const DETECT_INVISIBILITY: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::DETECT_INVISIBLE),
    in_vain: NOTHING_SEEMS,
    potion: Potion::Weaker(10),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::DETECT_INVISIBLE)
        }),
        felt(Target, "$CY$n's eyes briefly glow yellow"),
        tell(Target, "$CYYour eyes tingle.\n\r"),
    ],
    ..PLAIN
};

/// It asks the caster whether they are under it, and tells them.
const SENSE_LIFE: Gives = Gives {
    unless: Unless::Affected(Caster, AffectFlags::SENSE_LIFE),
    in_vain: NOTHING_SEEMS,
    potion: Potion::Weaker(10),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::SENSE_LIFE)
        }),
        tell(Caster, "Your feel your awareness improve.\n\r"),
        felt(Target, "$n seems to be more aware.\n\r"),
    ],
    ..PLAIN
};

const TRUE_SIGHT: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::TRUE_SIGHT),
    in_vain: NOTHING_SEEMS,
    potion: Potion::Weaker(10),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 2,
            ..affected(AffectFlags::TRUE_SIGHT)
        }),
        tell(Target, "Your eyes glow silver.\n\r"),
        felt(Target, "$n's eyes glow silver.\n\r"),
    ],
    ..PLAIN
};

const SENSE_AURA: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::SENSE_AURA),
    in_vain: NOTHING_SEEMS,
    potion: Potion::Weaker(10),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::SENSE_AURA)
        }),
        tell(Target, "$CyYour eyes blur and then refocus.\n\r"),
        felt(Target, "$n's eyes blur and then refocus.\n\r"),
    ],
    ..PLAIN
};

/// For people. What it does to things is told where things are changed.
const INVISIBILITY: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::INVISIBLE),
    in_vain: &[tell(Caster, "Nothing seems to happen.\n\r")],
    potion: Potion::Weaker(40),
    steps: &[
        seen(Target, "$Cw$n slowly fades out of existence."),
        tell(Target, "$CwYou vanish.\n\r"),
        Step::Gift(Gift {
            hours: |level| level * 2,
            mana: 1,
            ..affected(AffectFlags::INVISIBLE)
        }),
    ],
    ..PLAIN
};

const WATER_BREATH: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::WATERBREATH),
    potion: Potion::Weaker(10),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level,
            mana: 1,
            ..affected(AffectFlags::WATERBREATH)
        }),
        tell(Target, "You make a face like a fish.\n\r"),
        seen(Target, "$n makes a face like a fish."),
    ],
    ..PLAIN
};

const REGENERATE: Gives = Gives {
    unless: Unless::Affected(Target, AffectFlags::REGENERATE),
    steps: &[
        tell(Target, "You feel a regenerative force enter your body.\n\r"),
        seen(Target, "A regenerative force is channeled into $n."),
        Step::Gift(Gift {
            hours: |_| 3,
            mana: 5,
            ..affected(AffectFlags::REGENERATE)
        }),
    ],
    ..PLAIN
};

const ARMOR: Gives = Gives {
    unless: Unless::Itself(Target),
    potion: Potion::Weaker(20),
    steps: &[
        Step::Gift(Gift {
            on: on::ARMOR,
            by: By::Level(|level| -10 - level),
            hours: |level| (level + 4) / 5,
            mana: 2,
            ..GIFT
        }),
        tell(Target, "$CwYou feel less vulnerable now.\n\r"),
        seen(Target, "$Cg$n $Cwis less vulnerable now."),
    ],
    ..PLAIN
};

/// Shields that burn whoever hits, and the like. A potion lasts for the longer the better it is.
macro_rules! shield {
    ($flags:expr, $gift:expr, $own:literal, $others:literal) => {
        Gives {
            unless: $flags,
            potion: Potion::Lasts(|level| level / 20),
            steps: &[
                tell(Target, $own),
                seen(Target, $others),
                Step::Gift(Gift {
                    hours: |_| 3,
                    mana: 10,
                    ..$gift
                }),
            ],
            ..PLAIN
        }
    };
}

macro_rules! more_shield {
    ($flag:ident, $own:literal, $others:literal) => {
        shield!(
            Unless::More(Target, MoreAffectFlags::$flag),
            more(MoreAffectFlags::$flag),
            $own,
            $others
        )
    };
}

const FIRE_SHIELD: Gives = shield!(
    Unless::Affected(Target, AffectFlags::FIRESHIELD),
    affected(AffectFlags::FIRESHIELD),
    "You start glowing red.\n\r",
    "$n is surrounded by a flaming red aura."
);

const SANCTUARY: Gives = shield!(
    Unless::Affected(Target, AffectFlags::SANCTUARY),
    affected(AffectFlags::SANCTUARY),
    "$CwYou start glowing white.\n\r",
    "$Cw$n is surrounded by a glowing white aura."
);

const ELECTRIC_SHIELD: Gives = more_shield!(
    ELECSHIELD,
    "You start electrifying.\n\r",
    "$n is surrounded by sparks."
);

const COLD_SHIELD: Gives = more_shield!(
    COLDSHIELD,
    "You start freezing.\n\r",
    "$n is surrounded by a wall of ice."
);

const ENERGY_SHIELD: Gives = more_shield!(
    ENERGYSHIELD,
    "You start energyzing.\n\r",
    "$n is surrounded by energy."
);

const ACID_SHIELD: Gives = more_shield!(
    ACIDSHIELD,
    "You start eroding.\n\r",
    "$n is surrounded by erosion."
);

const VAMPIRE_SHIELD: Gives = more_shield!(
    VAMPSHIELD,
    "You start growing fangs.\n\r",
    "$n has huge fangs."
);

const MANA_SHIELD: Gives = more_shield!(
    MANASHIELD,
    "You start vibrating.\n\r",
    "$n is surrounded by a purple aura."
);

const MOVE_SHIELD: Gives = more_shield!(
    MOVESHIELD,
    "You start shimmering.\n\r",
    "$n is surrounded by a neon aura."
);

/// Armor of the level and ten more, and from level 76 on they resist what pierces, too.
const HARD_SKIN: Gift = Gift {
    on: on::ARMOR,
    by: By::Level(|level| -10 - level),
    hours: |_| 6,
    mana: 1,
    is_another: true,
    ..GIFT
};
const NOT_PIERCED: Gift = Gift {
    on: on::RESISTANT,
    by: By::Level(|_| Immunities::PIERCE.0 as i32),
    mana: 3,
    ..HARD_SKIN
};

const STONE_SKIN: Gives = Gives {
    unless: Unless::Itself(Target),
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        Step::Gift(HARD_SKIN),
        Step::FromLevel(76, &[Step::Gift(NOT_PIERCED)]),
        tell(Target, "Your skin hardens into a stone like substance.\n\r"),
        seen(Target, "$n's skin hardens into a stone like substance."),
    ],
    ..PLAIN
};

/// It asks the caster whether they are under it. Below level 76 nobody reads that it worked.
const PETRIFY: Gives = Gives {
    unless: Unless::Itself(Caster),
    steps: &[
        Step::Gift(HARD_SKIN),
        Step::FromLevel(
            76,
            &[
                Step::Gift(NOT_PIERCED),
                tell(Caster, "Your skin becomes very hard and petrifies.\n\r"),
                seen(Caster, "$n's skin becomes very hard and petrifies."),
            ],
        ),
    ],
    ..PLAIN
};

/// Who drinks it reads nothing of it.
const SHIELD: Gives = Gives {
    unless: Unless::Itself(Target),
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        Step::Gift(Gift {
            on: on::ARMOR,
            by: By::Class {
                pure: |level| -20 - level,
                others: |level| -10 - level,
            },
            hours: |_| 10,
            mana: 1,
            ..GIFT
        }),
        Step::UnlessDrunk(&[
            tell(Target, "You are surrounded by a force shield.\n\r"),
            seen(Target, "$n is surrounded by a force shield."),
        ]),
    ],
    ..PLAIN
};

const POISON_SHIELD: Gives = Gives {
    unless: Unless::More(Target, MoreAffectFlags::POISONSHIELD),
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        tell(Target, "You start growing snakes from your body.\n\r"),
        seen(Target, "$n is surrounded by hundreds of snakes."),
        Step::Poison,
        Step::Gift(Gift {
            hours: |_| 3,
            mana: 10,
            ..more(MoreAffectFlags::POISONSHIELD)
        }),
    ],
    ..PLAIN
};

const fn blessing(on: i8) -> Step {
    Step::Gift(Gift {
        on,
        by: By::Level(|level| -(level / 10).max(1)),
        hours: |level| level,
        mana: 1,
        ..GIFT
    })
}

const BLESS: Gives = Gives {
    unless: Unless::ItselfOrAFight,
    potion: Potion::Weaker(20),
    steps: &[
        blessing(on::SAVING_SPELL),
        tell(Target, "You feel truly blessed against magical energy.\n\r"),
        seen(Target, "$n is truly blessed against magical energy."),
        Step::ForCaster(
            50,
            &[
                blessing(on::SAVING_PARALYSIS),
                tell(Target, "You feel truly blessed by movement.\n\r"),
                seen(Target, "$n is truly blessed with a new gracefulness."),
            ],
        ),
        Step::ForCaster(
            75,
            &[
                blessing(on::SAVING_PETRIFICATION),
                tell(Target, "You feel truly blessed and less fearful.\n\r"),
                seen(Target, "$n is truly blessed with courage."),
            ],
        ),
        Step::ForCaster(
            100,
            &[
                blessing(on::SAVING_ROD),
                tell(
                    Target,
                    "You feel truly blessed and protected against instilled magiks.\n\r",
                ),
                seen(
                    Target,
                    "$n is truly blessed with a protection against instilled magiks.\n\r",
                ),
            ],
        ),
        Step::ForCaster(
            115,
            &[
                blessing(on::SAVING_BREATH),
                tell(
                    Target,
                    "You feel truly blessed and are protected from engulfing affects.\n\r",
                ),
                seen(
                    Target,
                    "$n is truly blesed and protected from engulfing forces.\n\r",
                ),
            ],
        ),
    ],
    ..PLAIN
};

const GREATER_STRENGTH: Gives = Gives {
    unless: Unless::Itself(Target),
    in_vain: NOTHING_SEEMS,
    potion: Potion::Lasts(|level| (level / 20).max(10)),
    steps: &[
        Step::Gift(Gift {
            on: on::STRENGTH,
            by: By::Fighter {
                fighters: |level| (level / 6).max(1),
                others: |level| (level / 11).max(1),
            },
            hours: |level| level.max(10),
            mana: 1,
            ..GIFT
        }),
        Step::Show(Target, "You feel stronger."),
        felt(Target, "$n seems stronger.\n\r"),
    ],
    ..PLAIN
};

const STONE_FIST: Gives = Gives {
    unless: Unless::Itself(Target),
    steps: &[
        Step::Gift(Gift {
            on: on::DICE_AND_SIDES,
            by: By::Level(|level| level / 10 - 1),
            hours: |_| 3,
            mana: 10,
            ..GIFT
        }),
        tell(
            Target,
            "Your fists become lethally hard and stone like.\n\r",
        ),
        seen(Target, "$n's fists become lethally hard and stone like."),
    ],
    ..PLAIN
};

const WIND_WALK: Gives = Gives {
    needs: Needs(&[(
        Around::Outdoors,
        "You must be outdoors to call upon the winds.\n\r",
    )]),
    begins: &[
        tell(Caster, "You call upon the winds for assistance!\n\r"),
        seen(Caster, "$n calls upon the winds for assistance!"),
    ],
    unless: Unless::Affected(Caster, AffectFlags::FLYING),
    steps: &[
        Step::Gift(Gift {
            to: Caster,
            hours: |level| level,
            mana: 2,
            ..affected(AffectFlags::FLYING)
        }),
        tell(Caster, "You rise up off the ground.\n\r"),
        seen(Caster, "$n rises off the ground."),
    ],
    ..PLAIN
};

const CAMOUFLAGE: Gives = Gives {
    needs: Needs(&[
        (
            Around::Outdoors,
            "You must be outside to blend with the foliage.\n\r",
        ),
        (
            Around::OnFoot,
            "You cannot camouflage yourself and your mount.\n\r",
        ),
    ]),
    potion: Potion::Weaker(4),
    steps: &[
        Step::Gift(Gift {
            hours: |level| level / 5,
            mana: 1,
            ..affected(AffectFlags::SNEAK)
        }),
        seen(
            Caster,
            "$n blends into the surrounding foliage and disappears!",
        ),
        tell(
            Caster,
            "You blend in with the surrounding foliage, moving undetected!\n\r",
        ),
    ],
    ..PLAIN
};

const fn track(mana: i32) -> Gift {
    Gift {
        hours: |level| level / 10,
        mana,
        ..GIFT
    }
}
const AWARENESS: [Step; 2] = [
    tell(Target, "You feel your awareness grow!\n\r"),
    felt(Target, "$n's eyes become brighter and more alert!"),
];
const MINOR_TRACK: Gives = Gives {
    steps: &[Step::Gift(track(1)), AWARENESS[0], AWARENESS[1]],
    ..PLAIN
};
const MAJOR_TRACK: Gives = Gives {
    steps: &[Step::Gift(track(2)), AWARENESS[0], AWARENESS[1]],
    ..PLAIN
};

const BLINDNESS: Gives = Gives {
    attacks: true,
    unless: Unless::Itself(Target),
    saved: Some((
        Saving::Spell,
        0,
        &[
            tell(Target, "You avoid being blinded!\n\r"),
            seen(Target, "$n avoids being blinded!"),
        ],
    )),
    steps: &[
        Step::Gift(Gift {
            of: Some(Skill::Blindness),
            on: on::HIT_AND_DAMAGE,
            by: By::Level(|level| -(level / 15).max(1)),
            hours: |_| 10,
            mana: 1,
            ..affected(AffectFlags::BLIND)
        }),
        tell(Target, "You have been blinded!\n\r"),
        seen(Target, "$n seems to be blinded!"),
    ],
    ..PLAIN
};

/// Blindness, by the light of the sun.
const SUNRAY: Gives = Gives {
    needs: Needs(&[
        (
            Around::Outdoors,
            "You must be outdoors to call upon the sun.\n\r",
        ),
        (Around::Daylight, "The sun is not out to help you.\n\r"),
    ]),
    begins: &[
        tell(Caster, "You call upon the sun for assistance!\n\r"),
        seen(Caster, "$n calls upon the sun for assistance!"),
    ],
    unless: Unless::Other(Target, Skill::Blindness),
    ..BLINDNESS
};

/// For people, as with [`INVISIBILITY`].
const CURSE: Gives = Gives {
    attacks: true,
    unless: Unless::Itself(Target),
    saved: Some((Saving::Spell, 0, &[])),
    steps: &[
        Step::Gift(Gift {
            on: on::ALL_SAVING,
            by: By::Level(|level| (level / 10).max(1)),
            hours: |_| 10,
            mana: 1,
            ..GIFT
        }),
        tell(Target, "You feel very uncomfortable!\n\r"),
        seen(Target, "$n is cursed!"),
    ],
    ..PLAIN
};

/// The mana of the caster keeps it up also when it comes from an item.
const FAERIE_FIRE: Gives = Gives {
    attacks: true,
    unless: Unless::Itself(Target),
    saved: Some((Saving::Spell, 0, &[])),
    steps: &[
        Step::Gift(Gift {
            on: on::ARMOR,
            by: By::Level(|level| 10 + level),
            hours: |_| 0,
            mana: 1,
            ..GIFT
        }),
        tell(Target, "You are briefly surrounded by a redish glow!\n\r"),
        seen(Target, "$n is briefly surrounded by a redish glow!"),
    ],
    ..PLAIN
};

const WEAKNESS: Gives = Gives {
    attacks: true,
    unless: Unless::Itself(Target),
    saved: Some((Saving::Spell, 0, &[])),
    steps: &[
        Step::Gift(Gift {
            on: on::STRENGTH,
            by: By::Level(|level| -(level / 10).max(1)),
            hours: |_| 1,
            mana: 1,
            is_another: true,
            ..GIFT
        }),
        tell(Target, "You feel weakend!\n\r"),
        seen(Target, "$n is weakened!"),
    ],
    ..PLAIN
};

/// What druids brew so that somebody breathes like a dragon. Only who drinks it can have it: they
/// are the caster, too.
macro_rules! breath {
    ($flag:ident, $own:literal, $others:literal) => {
        Gives {
            unless: Unless::More(Caster, MoreAffectFlags::$flag),
            potion: Potion::Weaker(20),
            steps: &[
                tell(Target, $own),
                seen(Target, $others),
                Step::Gift(Gift {
                    to: Caster,
                    hours: |level| level,
                    mana: 10,
                    ..more(MoreAffectFlags::$flag)
                }),
            ],
            ..PLAIN
        }
    };
}

const FROST_BREATH: Gives = breath!(
    FROST_BREATH,
    "Your skin turns blue, your hair freezes and you feel really cold\n\r",
    "$n's skin seems to be turning blue. His teeth are chattering."
);

const ACID_BREATH: Gives = breath!(
    ACID_BREATH,
    "You start drewling, you get a very bad taste in your mouth and you are coughing up green \
     stuff, that potion was not good.\n\r",
    "$n starts drewling, and his saliva looks green - thats disgusting!."
);

const POISON_GAS_BREATH: Gives = breath!(
    POISONGAS_BREATH,
    "Phew, that stinks! You suddenly realize that the smell is your breath..\n\r",
    "$n obviously forgot to brush this morning, his breath is REALLY bad!."
);

const LIGHTNING_BREATH: Gives = breath!(
    LIGHTNING_BREATH,
    "OUCH! You feel like you just bit down hard on an electrical wire, that is painful!\n\r",
    "$n's teeth starts looking really weird, you look closer and realize that small lightning \
     bolts are jumping between his teeth!"
);

/// A ward against one kind of harm. Whoever has it resists that kind. With a second one on top of
/// it they are immune, which costs more: `spell_ward_fire` and its like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ward {
    pub against: Immunities,
    /// In each hour, for the second one: if casters of a single class have it themselves, and
    /// otherwise.
    pub mana: (i32, i32),
    pub own: &'static str,
    pub others: &'static str,
}

const FIRE_WARD: Ward = Ward {
    against: Immunities::FIRE,
    mana: (20, 40),
    own: "You are protected by a fire ward.\n\r",
    others: "$n is protected by a fire ward.",
};

const COLD_WARD: Ward = Ward {
    against: Immunities::COLD,
    mana: (20, 40),
    own: "You are protected by a cold ward.\n\r",
    others: "$n is protected by a cold ward.",
};

const ELECTRIC_WARD: Ward = Ward {
    against: Immunities::ELEC,
    mana: (20, 40),
    own: "You are protected by an electric ward.\n\r",
    others: "$n is protected by an electric ward.",
};

const ENERGY_WARD: Ward = Ward {
    against: Immunities::ENERGY,
    mana: (20, 40),
    own: "You are protected by an energy ward.\n\r",
    others: "$n is protected by an energy ward.",
};

/// The second one costs the same for everybody.
const ACID_WARD: Ward = Ward {
    against: Immunities::ACID,
    mana: (20, 20),
    own: "You are protected by an acid ward.\n\r",
    others: "$n is protected by an acid ward.",
};

/// What a spell gives to people, if that is all that it does to them.
pub fn of(spell: Skill) -> Option<&'static Gives> {
    Some(match spell {
        Skill::Infravision => &INFRAVISION,
        Skill::DetectInvisibility => &DETECT_INVISIBILITY,
        Skill::SenseLife => &SENSE_LIFE,
        Skill::TrueSight => &TRUE_SIGHT,
        Skill::SenseAura => &SENSE_AURA,
        Skill::Invisibility => &INVISIBILITY,
        Skill::WaterBreath => &WATER_BREATH,
        Skill::Regenerate => &REGENERATE,
        Skill::Armor => &ARMOR,
        Skill::FireShield => &FIRE_SHIELD,
        Skill::Sanctuary => &SANCTUARY,
        Skill::ElectricShield => &ELECTRIC_SHIELD,
        Skill::ColdShield => &COLD_SHIELD,
        Skill::EnergyShield => &ENERGY_SHIELD,
        Skill::AcidShield => &ACID_SHIELD,
        Skill::PoisonShield => &POISON_SHIELD,
        Skill::VampireShield => &VAMPIRE_SHIELD,
        Skill::ManaShield => &MANA_SHIELD,
        Skill::MoveShield => &MOVE_SHIELD,
        Skill::StoneSkin => &STONE_SKIN,
        Skill::Petrify => &PETRIFY,
        Skill::Shield => &SHIELD,
        Skill::Bless => &BLESS,
        Skill::Strength => &GREATER_STRENGTH,
        Skill::StoneFist => &STONE_FIST,
        Skill::WindWalk => &WIND_WALK,
        Skill::Camouflage => &CAMOUFLAGE,
        Skill::MinorTrack => &MINOR_TRACK,
        Skill::MajorTrack => &MAJOR_TRACK,
        Skill::Blindness => &BLINDNESS,
        Skill::Sunray => &SUNRAY,
        Skill::Curse => &CURSE,
        Skill::FaerieFire => &FAERIE_FIRE,
        Skill::Weakness => &WEAKNESS,
        Skill::FrostBreath => &FROST_BREATH,
        Skill::AcidBreath => &ACID_BREATH,
        Skill::PoisonGasBreath => &POISON_GAS_BREATH,
        Skill::LightningBreath => &LIGHTNING_BREATH,
        _ => return None,
    })
}

pub fn ward(spell: Skill) -> Option<&'static Ward> {
    Some(match spell {
        Skill::FireWard => &FIRE_WARD,
        Skill::ColdWard => &COLD_WARD,
        Skill::ElectricWard => &ELECTRIC_WARD,
        Skill::EnergyWard => &ENERGY_WARD,
        Skill::AcidWard => &ACID_WARD,
        _ => return None,
    })
}

/// The caster and whom it is for, while it works.
#[derive(Clone, Copy)]
struct Both {
    working: Working,
    target: CharacterId,
    /// What the level counts for, which is less in many potions.
    level: i32,
}

impl Both {
    fn new(working: Working, target: CharacterId, potion: Potion) -> Both {
        let level = i32::from(working.level);
        let level = match potion {
            Potion::Weaker(by) if working.source == Source::Potion => level / i32::from(by),
            _ => level,
        };
        Both {
            working,
            target,
            level,
        }
    }

    fn who(&self, who: Who) -> CharacterId {
        match who {
            Caster => self.working.caster,
            Target => self.target,
        }
    }
}

pub(super) fn carry_out(
    stage: &mut impl Magic,
    working: Working,
    target: CharacterId,
    gives: &Gives,
) {
    let both = Both::new(working, target, gives.potion);
    if !gives.needs.are_met(stage, working.caster) {
        return;
    }
    go_through(stage, &both, gives, gives.begins);
    if gives.attacks {
        stage.attacks(target, working.caster);
    }
    if is_in_vain(stage, &both, gives.unless) {
        go_through(stage, &both, gives, gives.in_vain);
        return;
    }
    if let Some((saving, bonus, steps)) = gives.saved
        && saves(stage, target, saving, bonus)
    {
        go_through(stage, &both, gives, steps);
        return;
    }
    go_through(stage, &both, gives, gives.steps);
}

fn is_in_vain(stage: &impl Magic, both: &Both, unless: Unless) -> bool {
    let world = stage.world();
    let flags = |who| world.flags_of(both.who(who)).unwrap_or_default();
    match unless {
        Unless::Never => false,
        Unless::Itself(who) => is_under(world, both.who(who), both.working.spell),
        Unless::ItselfOrAFight => {
            stage.is_fighting(both.target) || is_under(world, both.target, both.working.spell)
        }
        Unless::Other(who, spell) => is_under(world, both.who(who), spell),
        Unless::Affected(who, flag) => flags(who).affected.has(flag),
        Unless::More(who, flag) => flags(who).more.has(flag),
    }
}

fn go_through(stage: &mut impl Magic, both: &Both, gives: &Gives, steps: &[Step]) {
    let Working {
        caster,
        source,
        level,
        ..
    } = both.working;
    for step in steps {
        match step {
            Step::Gift(gift) => give(stage, both, gives.potion, gift),
            Step::Tell(who, text) => reads(stage, both.who(*who), text),
            Step::Show(who, text) => {
                show_actor(stage, text, both.who(*who));
            }
            Step::Around { of, text, hidden } => {
                show(stage, text, both.who(*of), *hidden);
            }
            Step::FromLevel(least, steps) if level >= *least => {
                go_through(stage, both, gives, steps);
            }
            Step::ForCaster(least, steps) if level_of(stage.world(), caster) >= *least => {
                go_through(stage, both, gives, steps);
            }
            Step::UnlessDrunk(steps) if source != Source::Potion => {
                go_through(stage, both, gives, steps);
            }
            Step::FromLevel(..) | Step::ForCaster(..) | Step::UnlessDrunk(_) => (),
            Step::Poison => {
                let flags = stage.world().flags_of(both.target).unwrap_or_default();
                if !flags.immunity.immune.has(Immunities::POISON) {
                    poison(stage, level, caster, both.target);
                }
            }
        }
    }
}

/// `MakeAffect`
fn give(stage: &mut impl Magic, both: &Both, potion: Potion, gift: &Gift) {
    let Working {
        caster,
        source,
        spell,
        ..
    } = both.working;
    let to = both.who(gift.to);
    let by = match gift.by {
        By::Level(by) => by(both.level),
        By::Class { pure, .. } if stage.classes(caster).is_pure() => pure(both.level),
        By::Class { others, .. } => others(both.level),
        By::Fighter { fighters, others } => {
            let set = stage.classes(to).set;
            let fights = [Class::Warrior, Class::Paladin, Class::Ranger];
            match fights.into_iter().any(|class| set.has(class)) {
                true => fighters(both.level),
                false => others(both.level),
            }
        }
    };
    let hours = match potion {
        Potion::Lasts(hours) if source == Source::Potion => hours(both.level),
        _ => (gift.hours)(both.level),
    };
    let change = Change {
        on: gift.on,
        by: by.into(),
        flags: gift.flags,
    };
    let of = gift.of.unwrap_or(spell);
    let joining = (!gift.is_another).then(Joining::default);
    begin(
        stage,
        to,
        lasting(of, change, hours, gift.mana, both.working),
        joining,
    );
}

/// It lasts for some hours, or for as long as the caster has the mana. If both are given it is by
/// mana when somebody cast it, and otherwise by hours, whoever used the item.
///
/// Where the hours come to 0, as in a weak potion, the mana of whoever drank it keeps it up.
fn lasting(of: Skill, change: Change, hours: i32, mana: i32, working: Working) -> Effect {
    let by_hours = hours != 0 && mana != 0 && working.source != Source::Spell;
    let (hours, mana) = match (hours, mana) {
        (hours, _) if by_hours => (hours, 0),
        (_, mana) if mana != 0 => (0, mana),
        other => other,
    };
    Effect {
        of: of.number() as i16,
        left: hours as i16,
        change,
        lasts: match mana {
            0 => Lasts::Hours,
            cost => Lasts::Mana { cost, form: false },
        },
        bonus: 0,
        caster: (!by_hours).then_some(working.caster),
    }
}

pub(super) fn put_ward(stage: &mut impl Magic, working: Working, target: CharacterId, ward: &Ward) {
    let Working { caster, spell, .. } = working;
    let flags = stage.world().flags_of(target).unwrap_or_default();
    if flags.immunity.immune.has(ward.against) {
        return;
    }
    let (on, mana) = if is_under(stage.world(), target, spell) {
        if let Some(mut effects) = stage.world_mut().effects_mut(target) {
            effects.end_all_of(spell.number() as i16);
        }
        let is_own = caster == target && stage.classes(caster).is_pure();
        let (own, others) = ward.mana;
        (on::IMMUNE, if is_own { own } else { others })
    } else {
        (on::RESISTANT, 10)
    };
    let change = Change {
        on,
        by: ward.against.0.into(),
        flags: 0,
    };
    let effect = lasting(spell, change, 3, mana, working);
    begin(stage, target, effect, Some(Joining::default()));
    reads(stage, target, ward.own);
    show(stage, ward.others, target, true);
}
