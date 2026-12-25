//! What each skill does: whom it is for, what keeps somebody from it, how it is drawn and what that
//! costs, and what comes of a good and of a bad draw.
//!
//! An entry has all of these, so none can be forgotten, and [`use_skill`] goes through every entry in
//! the same way. The steps are those of the spells: see [`Step`].

use super::table::Skill;
use super::user::Played;
use super::using::{Cost, Draw, Drawn, Mana, Trial, ask};
use super::{around, attacks, shifter};
use crate::attacking;
use crate::class::Class;
use crate::commands::{Call, without_space};
use crate::spells::gives::{
    Both, By, Dice, GIFT, Gift, HURT, Hurt, If, Points, Save, Step, Who, on,
};
use crate::spells::gives::{affected, change_nothing, more, seen, sets, tell, use_the_drawn};
use crate::spells::saving::Saving;
use crate::spells::working::{Goal, Source, Working};
use crate::telling::{Telling, To};
use crate::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use crate::world::live::CharacterId;

#[derive(Clone, Copy, Debug)]
pub struct Feat {
    /// How much it hurts is drawn before anything else, also if nothing comes of it then:
    /// [`Points::Drawn`].
    pub draws: Option<Dice>,
    pub whom: Whom,
    /// What is asked before the draw. If one of these ends it, it has cost nothing. They only say
    /// something: an entry in which they change anything does not compile.
    pub before: &'static [Step],
    pub off: Option<Off>,
    /// The first one of which it is so comes in the place of this one, once they may use the skill.
    pub instead: &'static [(If, &'static Feat)],
    /// What can be typed behind the command, if there is more than one thing that it can do.
    pub choice: Option<Choice>,
    /// The draw comes even before that. If it goes badly, nothing else is asked.
    pub draws_first: bool,
    /// These happen before the draw, once nothing keeps them from it.
    pub begins: &'static [Step],
    pub trial: Trial,
    pub well: &'static [Step],
    pub badly: &'static [Step],
}

/// How what a skill has given is taken away by using it again. Nothing else comes of it then.
#[derive(Clone, Copy, Debug)]
pub struct Off {
    /// It is there.
    pub is_on: If,
    pub steps: &'static [Step],
    /// Nobody is asked first whether they may use the skill now, and have the mana.
    pub freely: bool,
}

/// One of these has to be typed behind the command. Without any it ends what the skill has given, also
/// if there is nothing.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    /// What comes before the list of all, for whoever types `help`.
    pub names: &'static str,
    /// There is nothing like that.
    pub unknown: &'static [&'static str],
    /// The first one that begins with what was typed.
    pub kinds: &'static [(&'static str, &'static Feat)],
}

/// Whom a skill is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whom {
    /// Whoever uses it, whatever else they type.
    Oneself,
    /// Whoever is named behind the command. If they name nobody, the table of the skills says
    /// whether it is for whom they fight, for themselves or for nobody.
    Named,
    /// Whom they hold, whatever else they type. If they hold nobody, they read this.
    Held(&'static str),
}

/// Nothing here knows what this command does. TODO(#20): when all are here, this goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotHere;

use Who::{Actor, Target};

pub(super) const fn cost(mana: Mana, rounds: u8) -> Cost {
    Cost { mana, rounds }
}

/// Half the mana if it goes badly, and the same wait.
pub(super) const fn usual(rounds: u8) -> Trial {
    Trial {
        draw: Draw::Known,
        well: cost(Mana::All, rounds),
        badly: cost(Mana::Half, rounds),
    }
}

/// What the user does to the one whom it is for.
pub(super) const fn between(text: &'static str, to: To) -> Step {
    Step::Between {
        by: Who::Actor,
        text,
        to,
        hidden: true,
    }
}

/// The same, also for those who do not see it.
pub(super) const fn openly(text: &'static str, to: To) -> Step {
    Step::Between {
        by: Who::Actor,
        text,
        to,
        hidden: false,
    }
}

/// What users read of themselves, if they see themselves: not if they are blind, or invisible to
/// their own eyes, or stand in the dark, as in the server.
pub(super) const fn own(text: &'static str) -> Step {
    between(text, To::Actor)
}

pub(super) const FEAT: Feat = Feat {
    draws: None,
    whom: Whom::Oneself,
    before: &[],
    off: None,
    instead: &[],
    choice: None,
    draws_first: false,
    begins: &[],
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
                    by: Who::Actor,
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
    off: Some(Off {
        is_on: If::Affected(Actor, AffectFlags::HIDE),
        steps: &[
            Step::Clears(Actor, AffectFlags::HIDE),
            own("You quietly step out the shadows."),
            seen(Actor, "$n quietly steps out the shadows."),
        ],
        freely: false,
    }),
    trial: BY_HAND,
    well: &[
        own("You hide in the shadows."),
        sets(Actor, AffectFlags::HIDE),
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
    off: Some(Off {
        is_on: If::Affected(Actor, AffectFlags::SNEAK),
        steps: &[
            Step::Clears(Actor, AffectFlags::SNEAK),
            own("You stop sneaking about."),
            seen(Actor, "$n stops sneaking about."),
        ],
        freely: false,
    }),
    trial: BY_HAND,
    well: &[
        own("You begin to sneak about."),
        sets(Actor, AffectFlags::SNEAK),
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
        sets(Actor, AffectFlags::BERSERK),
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

/// How somebody strikes whose lunge goes really well.
const LUNGE: Hurt = Hurt {
    points: Points::Weapon { times: 2 },
    meanwhile: &[
        between("You take a wild lunge at $N!", To::Actor),
        between("$n takes a wild lunge at $N!", To::Room),
        between("$n lunges at you!", To::Other),
    ],
    ..HURT
};

/// `do_thrust`
const THRUST: Feat = Feat {
    whom: Whom::Named,
    before: &[Step::Stop(
        If::Tired(Actor, 10),
        &[own("$CYYou don't have enough mobility to thrust.")],
    )],
    begins: &[Step::Tires(10)],
    trial: Trial {
        draw: Draw::Known,
        well: cost(Mana::Nothing, 2),
        badly: cost(Mana::Nothing, 1),
    },
    well: &[Step::Either(
        If::Outdoes(Class::Ranger),
        &[Step::Hurts(&LUNGE)],
        &[Step::Hurts(&Hurt {
            points: Points::Weapon { times: 1 },
            meanwhile: &[
                between(
                    "You take a wild lunge, but $N absorbs your blow!",
                    To::Actor,
                ),
                between("$n takes a wild lunge, but $N absorbs the blow!", To::Room),
                between("$n lunges at you, but you absorb the blow!", To::Other),
            ],
            ..HURT
        })],
    )],
    badly: &[
        tell(
            Actor,
            "You've botched the thrust, and run past your target!\n\r",
        ),
        between("$n takes a wild lunge at $N but misses!", To::Room),
        between("$n lunges at you but misses and runs past you!", To::Other),
        Step::When(
            If::Not(&If::Sleeps(Target)),
            &[
                // The user does not read it, as in the server.
                Step::Between {
                    by: Target,
                    text: "$n returns the attack!",
                    to: To::Room,
                    hidden: true,
                },
                Step::Hurts(&Hurt {
                    by: Target,
                    points: Points::Weapon { times: 1 },
                    ..HURT
                }),
            ],
        ),
    ],
    ..FEAT
};

/// Whoever is struck may save themselves, also if it goes badly and does nothing.
pub(super) const fn of_the_mind(points: Points) -> Hurt {
    Hurt {
        points,
        save: Some(Save {
            against: Saving::Spell,
            bonus: 0,
        }),
        ..HURT
    }
}

/// What is seen of an attack with the mind.
pub(super) const fn stares() -> Step {
    Step::All(&[
        own("You stare at $N intensely for a moment..."),
        between("$n stares at you intensely for a moment...", To::Other),
        between("$n stares intensely at $N for a moment...", To::Room),
    ])
}

/// `do_psi_attack`
const BLAST: Feat = Feat {
    draws: Some(Dice(|level| (level, 9))),
    whom: Whom::Named,
    begins: &[stares()],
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

/// None if nothing here knows it yet.
pub const fn feat(skill: Skill) -> Option<&'static Feat> {
    Some(match skill {
        Skill::Adrenalize => &ADRENALIZE,
        Skill::Awe => &attacks::AWE,
        Skill::Berserk => &BERSERK,
        Skill::Bind => &attacks::BIND,
        Skill::Blast => &BLAST,
        Skill::ChameleonSkin => &shifter::CHAMELEON,
        Skill::Combustion => &attacks::COMBUSTION,
        Skill::Constrict => &attacks::CONSTRICT,
        Skill::Contract => &attacks::CONTRACT,
        Skill::Ego => &attacks::EGO,
        Skill::Feint => &attacks::FEINT,
        Skill::Form => &shifter::FORM,
        Skill::Fury => &attacks::FURY,
        Skill::Gills => &shifter::GILLS,
        Skill::Gouge => &attacks::GOUGE,
        Skill::GreatSight => &GREAT_SIGHT,
        Skill::Hide => &HIDE,
        Skill::IllusionaryShroud => &ILLUSION,
        Skill::Levitate => &LEVITATE,
        Skill::Limb => &shifter::LIMB,
        Skill::Meditate => &MEDITATE,
        Skill::Pinch => &attacks::PINCH,
        Skill::Plate => &shifter::PLATE,
        Skill::ShieldPunch => &attacks::SHIELD_PUNCH,
        Skill::Sneak => &SNEAK,
        Skill::SpellShield => &SPELL_SHIELD,
        Skill::ThoughtThrow => &attacks::THOUGHT_THROW,
        Skill::Thrust => &THRUST,
        Skill::Tolerance => &TOLERANCE,
        Skill::Vanish => &VANISH,
        Skill::Wings => &shifter::WINGS,
        _ => return None,
    })
}

/// Whoever is asked for by name is a person, nothing changes as long as it can still come to nothing,
/// and what is drawn at the beginning is asked for where it is drawn, and nowhere else.
const _: () = {
    let mut place = 0;
    while place < Skill::ALL.len() {
        let skill = Skill::ALL[place];
        if let Some(feat) = feat(skill) {
            assert!(is_in_order(feat, skill));
        }
        place += 1;
    }
};

const fn is_in_order(feat: &Feat, skill: Skill) -> bool {
    let mut place = 0;
    while place < feat.instead.len() {
        if !can_come_instead(feat, feat.instead[place].1, skill) {
            return false;
        }
        place += 1;
    }
    if let Some(choice) = feat.choice {
        let mut place = 0;
        while place < choice.kinds.len() {
            if !can_come_instead(feat, choice.kinds[place].1, skill) {
                return false;
            }
            place += 1;
        }
    }
    let uses_the_drawn = use_the_drawn(feat.well) || use_the_drawn(feat.badly);
    (matches!(feat.whom, Whom::Oneself) || skill.is_for_a_person())
        && change_nothing(feat.before)
        && !use_the_drawn(feat.before)
        && !use_the_drawn(feat.begins)
        && uses_the_drawn == feat.draws.is_some()
}

/// What the first one is asked before the other one comes is not asked of that one again, so it may
/// have nothing of the kind, and what the first one has given ends before that.
const fn can_come_instead(first: &Feat, other: &Feat, skill: Skill) -> bool {
    let is_over_before = match first.off {
        Some(off) => off.freely,
        None => true,
    };
    is_over_before
        && other.off.is_none()
        && other.draws.is_none()
        && other.instead.is_empty()
        && other.choice.is_none()
        && is_in_order(other, skill)
}

/// What they have typed behind the command, or why it is nothing that there is.
fn choose(
    stage: &mut impl Telling,
    me: CharacterId,
    choice: &Choice,
    word: &[u8],
) -> Option<&'static Feat> {
    let begins = |name: &str| name.as_bytes().starts_with(&word.to_ascii_lowercase());
    if begins("help") {
        stage.tell(me, choice.names);
        for (name, _) in choice.kinds {
            stage.tell(me, &*format!("{name}\n\r"));
        }
        return None;
    }
    let kind = choice.kinds.iter().find(|(name, _)| begins(name));
    if kind.is_none() {
        for line in choice.unknown {
            stage.tell(me, *line);
        }
    }
    kind.map(|(_, feat)| *feat)
}

/// The skills of a fight that are for more than one other, or for whom somebody else fights: they are no
/// entries of the table.
fn by_itself<S: Played>(skill: Skill) -> Option<fn(&mut S, Call<'_>)> {
    Some(match skill {
        Skill::Backstab => attacking::backstab,
        Skill::Brainstorm => around::brainstorm,
        Skill::Circle => attacking::circle,
        Skill::Divert => attacking::divert,
        Skill::Explode => around::explode,
        Skill::Flail => around::flail,
        Skill::HeroicRescue => attacking::heroic_rescue,
        Skill::Rescue => attacking::rescue,
        Skill::Taunt => attacking::taunt,
        _ => return None,
    })
}

/// Somebody has typed a command for a skill, and all that comes of it happens.
pub fn use_skill<S: Played>(stage: &mut S, call: Call) -> Result<(), NotHere> {
    let skill = Skill::of(call.command()).ok_or(NotHere)?;
    if let Some(does) = by_itself(skill) {
        does(stage, call);
        return Ok(());
    }
    let mut feat = feat(skill).ok_or(NotHere)?;
    let me = stage.player();
    let drawn = feat.draws.map_or(0, |dice| dice.draw(stage, me));
    let working = Working {
        spell: skill,
        level: stage
            .world()
            .character(me)
            .map_or(0, |me| me.life().level()),
        source: Source::Spell,
        caster: me,
        on: Some(Goal::Somebody(me)),
    };
    let alone = Both::of_skill(working, me, drawn);
    let word = without_space(call.argument());
    if let Some(off) = feat.off.filter(|off| off.freely) {
        let has_no_word = feat.choice.is_some() && word.is_empty();
        if has_no_word || alone.is_so(stage, off.is_on) {
            alone.go_on(stage, off.steps);
            return Ok(());
        }
    }
    let Some(able) = ask(stage, call) else {
        return Ok(());
    };
    if let Some(choice) = &feat.choice {
        match choose(stage, me, choice, word) {
            Some(chosen) => feat = chosen,
            None => return Ok(()),
        }
    }
    let instead = feat.instead.iter();
    if let Some((_, other)) = { instead }.find(|(is_so, _)| alone.is_so(stage, *is_so)) {
        feat = other;
    }
    let target = match feat.whom {
        Whom::Oneself => me,
        Whom::Named => match able.target(stage) {
            Some(target) => target,
            None => return Ok(()),
        },
        Whom::Held(nobody) => match stage.world().captive(me) {
            Some(target) => target,
            None => {
                stage.tell(me, nobody);
                return Ok(());
            }
        },
    };
    let working = Working {
        on: Some(Goal::Somebody(target)),
        ..working
    };
    let both = Both::of_skill(working, target, drawn);
    let begins = |stage: &mut S| {
        both.go_on(stage, feat.before)
            && (feat.off).is_none_or(|off| both.go_on(stage, &[Step::Stop(off.is_on, off.steps)]))
            && both.go_on(stage, feat.begins)
    };
    let drawn = match feat.draws_first {
        true => able.draw_first(stage, &feat.trial, |stage| !begins(stage)),
        false if !begins(stage) => None,
        false => Some(able.draw(stage, &feat.trial)),
    };
    let steps = match drawn {
        Some(Drawn::Well) => feat.well,
        Some(Drawn::Badly) => feat.badly,
        None => return Ok(()),
    };
    both.go_on(stage, steps);
    Ok(())
}
