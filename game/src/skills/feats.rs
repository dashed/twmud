//! What each skill does: whom it is for, what keeps somebody from it, how it is drawn and what that
//! costs, and what comes of a good and of a bad draw.
//!
//! An entry has all of these, so none can be forgotten, and [`use_skill`] goes through every entry in
//! the same way. The steps are those of the spells: see [`Step`].

use super::table::Skill;
use super::user::Played;
use super::using::{Cost, Draw, Drawn, Mana, Trial, ask};
use crate::commands::Call;
use crate::spells::gives::{By, GIFT, Gift, If, Step, Who, on};
use crate::spells::gives::{affected, change_nothing, go_on, more, seen, tell};
use crate::spells::working::{Goal, Source, Working};
use crate::telling::To;
use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags};

#[derive(Clone, Copy, Debug)]
pub struct Feat {
    pub whom: Whom,
    /// What is asked before the draw. If one of these ends it, it has cost nothing. They only say
    /// something: an entry in which they change anything does not compile.
    pub before: &'static [Step],
    /// What the skill has given is there already: then using it again only takes that away.
    pub off: Option<(If, &'static [Step])>,
    /// The draw comes even before that. If it goes badly, nothing else is asked.
    pub draws_first: bool,
    pub trial: Trial,
    pub well: &'static [Step],
    pub badly: &'static [Step],
}

/// Whom a skill is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whom {
    /// Whoever uses it, whatever else they type.
    Oneself,
    /// Whoever is named behind the command.
    Named,
}

/// Nothing here knows what this command does. TODO(#20): when all are here, this goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotHere;

use Who::{Actor, Target};

const fn cost(mana: Mana, rounds: u8) -> Cost {
    Cost { mana, rounds }
}

/// Half the mana if it goes badly, and the same wait.
const fn usual(rounds: u8) -> Trial {
    Trial {
        draw: Draw::Known,
        well: cost(Mana::All, rounds),
        badly: cost(Mana::Half, rounds),
    }
}

/// What the user does to the one whom it is for.
const fn between(text: &'static str, to: To) -> Step {
    Step::Between {
        text,
        to,
        hidden: true,
    }
}

/// What users read of themselves, if they see themselves: not if they are blind, or invisible to
/// their own eyes, or stand in the dark, as in the server.
const fn own(text: &'static str) -> Step {
    between(text, To::Actor)
}

const FEAT: Feat = Feat {
    whom: Whom::Oneself,
    before: &[],
    off: None,
    draws_first: false,
    trial: usual(2),
    well: &[],
    badly: &[],
};

const MEDITATE: Feat = Feat {
    draws_first: true,
    before: &[
        Step::Stop(
            If::Needy(Actor),
            &[tell(
                Actor,
                "You cannot meditate while your body needs sustenance.\n\r",
            )],
        ),
        Step::Stop(
            If::Affected(Actor, AffectFlags::MEDITATE),
            &[tell(
                Actor,
                "You are already in a meditative state of mind.\n\r",
            )],
        ),
    ],
    trial: Trial {
        draw: Draw::Known,
        well: cost(Mana::Nothing, 2),
        badly: cost(Mana::Nothing, 2),
    },
    well: &[
        Step::Rests,
        tell(
            Actor,
            "You sit down and start resting and clear your mind of all thoughts.\n\r",
        ),
        seen(Actor, "$n sits down and starts chanting relaxing mantras."),
        Step::Gift(Gift {
            hours: |_| 2,
            ..affected(AffectFlags::MEDITATE)
        }),
    ],
    badly: &[tell(Actor, "You can't clear your mind at this time.\n\r")],
    ..FEAT
};

const ADRENALIZE: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::UnderIt(Target),
        &[
            Step::When(If::Own, &[tell(Actor, "You are already adrenalized.\n\r")]),
            Step::When(
                If::Not(&If::Own),
                &[between("$N is already adrenalized.", To::Actor)],
            ),
        ],
    )],
    well: &[
        Step::Gift(Gift {
            on: on::HIT_AND_DAMAGE,
            by: By::ActorLevel(|level| level / 10),
            mana: 4,
            ..GIFT
        }),
        Step::When(
            If::Own,
            &[
                own("You adrenalize yourself!"),
                seen(Actor, "$n concentrates and gets a wild look in $s eyes!"),
            ],
        ),
        Step::When(
            If::Not(&If::Own),
            &[
                between("You adrenalize $N!", To::Actor),
                between("$n concentrates and looks at $N...", To::Room),
                // The eyes are the user's here, as in the server.
                between("$N suddenly gets a wild look in $s eyes!", To::Room),
                between("$n adrenalizes you!", To::Other),
            ],
        ),
    ],
    badly: &[
        Step::Show(Actor, "You try to adrenalize but fail."),
        seen(Actor, "$n tries to adrenalize but fails."),
    ],
    ..FEAT
};

const LEVITATE: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::Affected(Target, AffectFlags::FLYING),
        &[
            Step::When(If::Own, &[tell(Actor, "You are already levitating.\n\r")]),
            Step::When(
                If::Not(&If::Own),
                &[Step::Between {
                    text: "$N is already levitating.",
                    to: To::Actor,
                    hidden: false,
                }],
            ),
        ],
    )],
    trial: usual(1),
    well: &[
        tell(Actor, "You concentrate intensely for a moment...\n\r"),
        seen(Actor, "$n concentrates intensely for a moment..."),
        tell(Target, "You slowly levitate above the ground.\n\r"),
        seen(Target, "$n slowly rises above the ground."),
        Step::Gift(Gift {
            mana: 1,
            ..affected(AffectFlags::FLYING)
        }),
    ],
    badly: &[
        tell(Actor, "You try to levitate but fail.\n\r"),
        seen(Actor, "$n attempts to levitate but fails."),
    ],
    ..FEAT
};

const VANISH: Feat = Feat {
    before: &[Step::Stop(
        If::Affected(Actor, AffectFlags::INVISIBLE),
        &[tell(Actor, "You're already invisible.\n\r")],
    )],
    trial: usual(1),
    well: &[
        seen(Actor, "$n suddenly vanishes from sight!"),
        tell(Actor, "You fade from everyone's sight.\n\r"),
        Step::Gift(Gift {
            mana: 1,
            ..affected(AffectFlags::INVISIBLE)
        }),
    ],
    badly: &[
        tell(Actor, "You try to vanish but only fade for a moment.\n\r"),
        seen(Actor, "$n attempts to vanish, but only fades for a moment."),
    ],
    ..FEAT
};

/// The server takes mana for a bad draw only. It may be an oversight, which is for the owner to say.
const FREE_IF_IT_GOES_WELL: Trial = Trial {
    well: cost(Mana::Nothing, 2),
    ..usual(2)
};

const ILLUSION: Feat = Feat {
    before: &[Step::Stop(
        If::Affected(Actor, AffectFlags::ILLUSION),
        &[tell(
            Actor,
            "You are already enveloped in an illusionary shroud.\n\r",
        )],
    )],
    trial: FREE_IF_IT_GOES_WELL,
    well: &[
        tell(Actor, "You are enveloped in an illusionary shroud!\n\r"),
        seen(
            Actor,
            "$n creates an illusionary shroud and blurs in and out of existence!",
        ),
        Step::Gift(Gift {
            hours: |_| 5,
            mana: 10,
            ..affected(AffectFlags::ILLUSION)
        }),
    ],
    badly: &[
        tell(Actor, "You failed and blur for a moment.\n\r"),
        seen(Actor, "$n tries to create an illusionary shroud but fails."),
    ],
    ..FEAT
};

const TOLERANCE: Feat = Feat {
    before: &[Step::Stop(
        If::More(Actor, MoreAffectFlags::TOLERANCE),
        &[tell(
            Actor,
            "You are already encased in a psi particle shield!\n\r",
        )],
    )],
    trial: FREE_IF_IT_GOES_WELL,
    well: &[
        tell(Actor, "You are encased in a psi particle shield!\n\r"),
        seen(
            Actor,
            "$n creates a psi particle shield of tolerance that encases them!",
        ),
        Step::Gift(Gift {
            hours: |_| 5,
            mana: 15,
            ..more(MoreAffectFlags::TOLERANCE)
        }),
    ],
    badly: &[
        tell(
            Actor,
            "A psi particle shield of tolerance appears, but collapses.\n\r",
        ),
        seen(
            Actor,
            "$n tries to create a psi particle shield of tolerance but fails.",
        ),
    ],
    ..FEAT
};

const GREAT_SIGHT: Feat = Feat {
    before: &[Step::Stop(
        If::Affected(Actor, AffectFlags::GREAT_SIGHT),
        &[tell(Actor, "You have already achieved great sight.\n\r")],
    )],
    well: &[
        Step::Show(
            Actor,
            "Your eyes flare brightly as you achieve great sight.",
        ),
        seen(
            Actor,
            "$n's eyes flare brightly as $e achieves great sight.",
        ),
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 5,
            ..affected(AffectFlags::GREAT_SIGHT)
        }),
    ],
    badly: &[
        Step::Show(Actor, "You try to achieve great sight but fail."),
        seen(Actor, "$n tries to achieve great sight but fails."),
    ],
    ..FEAT
};

/// Whoever is in the shield resists these.
const SHIELDED: Immunities = Immunities(
    Immunities::FIRE.0
        | Immunities::ELEC.0
        | Immunities::DRAIN.0
        | Immunities::SLEEP.0
        | Immunities::HOLD.0
        | Immunities::ENERGY.0,
);

const SPELL_SHIELD: Feat = Feat {
    before: &[Step::Stop(
        If::UnderIt(Actor),
        &[tell(
            Actor,
            "You already have spell shield in operation.\n\r",
        )],
    )],
    well: &[
        tell(
            Actor,
            "You erect a transparent anti-magic sphere about your person.\n\r",
        ),
        seen(
            Actor,
            "$n is surounded by a magical globe which is tranparent.",
        ),
        Step::Gift(Gift {
            on: on::RESISTANT,
            by: By::Level(|_| SHIELDED.0 as i32),
            mana: 5,
            ..GIFT
        }),
    ],
    badly: &[tell(Actor, "You failed to errect a spell barrier!\n\r")],
    ..FEAT
};

/// Once less in 101 times, never badly for a single class, no mana, and only a bad draw takes time.
const BY_HAND: Trial = Trial {
    draw: Draw::KnownOrPure,
    well: cost(Mana::Nothing, 0),
    badly: cost(Mana::Nothing, 1),
};

/// Whoever hides, and does it again, steps out.
const HIDE: Feat = Feat {
    before: &[Step::Stop(
        If::Rides(Actor),
        &[tell(
            Actor,
            "You can't possibly hide while riding this beast.\n\r",
        )],
    )],
    off: Some((
        If::Affected(Actor, AffectFlags::HIDE),
        &[
            Step::Clears(Actor, AffectFlags::HIDE),
            own("You quietly step out the shadows."),
            seen(Actor, "$n quietly steps out the shadows."),
        ],
    )),
    trial: BY_HAND,
    well: &[
        own("You hide in the shadows."),
        Step::Sets(Actor, AffectFlags::HIDE),
    ],
    badly: &[
        own("You think you are hidden in the shadows."),
        seen(Actor, "$n tries to slip into the shadows but trips."),
    ],
    ..FEAT
};

const SNEAK: Feat = Feat {
    before: &[Step::Stop(
        If::Rides(Actor),
        &[tell(
            Actor,
            "You can't possibly sneak while riding this beast?\n\r",
        )],
    )],
    off: Some((
        If::Affected(Actor, AffectFlags::SNEAK),
        &[
            Step::Clears(Actor, AffectFlags::SNEAK),
            own("You stop sneaking about."),
            seen(Actor, "$n stops sneaking about."),
        ],
    )),
    trial: BY_HAND,
    well: &[
        own("You begin to sneak about."),
        Step::Sets(Actor, AffectFlags::SNEAK),
    ],
    badly: &[
        own("You think you are being sneaky."),
        seen(Actor, "$n attempts to be sneaky."),
    ],
    ..FEAT
};

const BERSERK: Feat = Feat {
    before: &[
        Step::Stop(
            If::Affected(Actor, AffectFlags::BERSERK),
            &[tell(Actor, "You are already berserk!\n\r")],
        ),
        Step::Stop(
            If::Not(&If::Fights(Actor)),
            &[tell(
                Actor,
                "That would be a waste since you are not fighting.\n\r",
            )],
        ),
        Step::Stop(
            If::Escaped(Actor),
            &[tell(Actor, "Your opponent isn't here anymore...\n\r")],
        ),
        Step::Stop(
            If::Tired(Actor, 10),
            &[tell(Actor, "You are too low on movement to berserk.\n\r")],
        ),
    ],
    well: &[
        Step::Tires(6),
        Step::Sets(Actor, AffectFlags::BERSERK),
        tell(Actor, "$CwYou go $CRBERSERK!$CN\n\r"),
        seen(Actor, "$Cg$n $Cwgoes $CRBERSERK!$CN\n\r"),
    ],
    badly: &[
        seen(Actor, "$n tries to berserk but fails."),
        tell(Actor, "$CYYou try to go berserk but fail.$CN\n\r"),
        Step::Tires(3),
    ],
    ..FEAT
};

/// None if nothing here knows it yet.
pub const fn feat(skill: Skill) -> Option<&'static Feat> {
    Some(match skill {
        Skill::Adrenalize => &ADRENALIZE,
        Skill::Berserk => &BERSERK,
        Skill::GreatSight => &GREAT_SIGHT,
        Skill::Hide => &HIDE,
        Skill::IllusionaryShroud => &ILLUSION,
        Skill::Levitate => &LEVITATE,
        Skill::Meditate => &MEDITATE,
        Skill::Sneak => &SNEAK,
        Skill::SpellShield => &SPELL_SHIELD,
        Skill::Tolerance => &TOLERANCE,
        Skill::Vanish => &VANISH,
        _ => return None,
    })
}

/// Whoever is asked for by name is a person, and nothing changes before the draw.
const _: () = {
    let mut place = 0;
    while place < Skill::ALL.len() {
        let skill = Skill::ALL[place];
        if let Some(feat) = feat(skill) {
            assert!(matches!(feat.whom, Whom::Oneself) || skill.is_for_a_person());
            assert!(change_nothing(feat.before));
        }
        place += 1;
    }
};

/// Somebody has typed a command for a skill, and all that comes of it happens.
pub fn use_skill<S: Played>(stage: &mut S, call: Call) -> Result<(), NotHere> {
    let feat = Skill::of(call.command()).and_then(feat).ok_or(NotHere)?;
    let me = stage.player();
    let Some(able) = ask(stage, call) else {
        return Ok(());
    };
    let target = match feat.whom {
        Whom::Oneself => me,
        Whom::Named => match able.target(stage) {
            Some(target) => target,
            None => return Ok(()),
        },
    };
    let working = Working {
        spell: able.skill(),
        level: stage
            .world()
            .character(me)
            .map_or(0, |me| me.life().level()),
        source: Source::Spell,
        caster: me,
        on: Some(Goal::Somebody(target)),
    };
    let is_kept = |stage: &mut S| {
        !go_on(stage, working, target, feat.before)
            || feat.off.is_some_and(|(is_on, steps)| {
                !go_on(stage, working, target, &[Step::Stop(is_on, steps)])
            })
    };
    let drawn = match feat.draws_first {
        true => able.draw_first(stage, &feat.trial, is_kept),
        false if is_kept(stage) => None,
        false => Some(able.draw(stage, &feat.trial)),
    };
    let steps = match drawn {
        Some(Drawn::Well) => feat.well,
        Some(Drawn::Badly) => feat.badly,
        None => return Ok(()),
    };
    go_on(stage, working, target, steps);
    Ok(())
}
