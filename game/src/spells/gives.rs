//! The spells that put somebody under something for a while: a shield, better eyes, a curse.
//!
//! Each is a short list of [`Step`]s, some of which end it. The cures are here too: they take such
//! things away again. Nothing here says how long an
//! effect lasts in the end or what it changes: [`effects`](crate::effects) does.

use super::company;
use super::forms;
use super::harm::{begin, for_all_around, is_under_water, poison};
use super::heals;
use super::moods;
use super::saving::Saving;
use super::songs::has_instrument;
use super::things::purify;
use super::working::{
    Around, Magic, Needs, Source, Working, also, classes_of, is_god, is_undead, is_under, level_of,
    reads, saves, show, show_actor, turns_on,
};
use crate::class::Class;
use crate::effects::change::{Change, Flags, On};
use crate::effects::lasting::{Effect, Form, Joining, Lasts};
use crate::fight::aims::{
    attacker, can_stab, diverts, faces, is_infuriated, people_around, provokes, relieves,
    relieves_all, stabs,
};
use crate::fight::{Blow, Fate, Means, shown, stop, sure, whirls, wields};
use crate::following::{by_magic, charm as charms, has_place, has_place_for_more};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::shapes::Guise;
use crate::skills::{Ability, Contest, Drawn, Mana, Race, Skill, Stun, outdoes};
use crate::slot::Slot;
use crate::telling::{Act, Line, Telling, To};
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags};
use crate::world::live::{
    CannotFollow, CharacterId, Charm, Condition, Down, Gone, Here, ItemId, Place, Unbound, World,
};
use crate::world::template::Immunity;
use rules::position::Position;

/// One of the two whom a spell is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Actor,
    /// Whom the spell is for.
    Target,
}

/// What a spell does to somebody, one thing after the other.
#[derive(Clone, Copy, Debug)]
pub struct Gives {
    pub potion: Potion,
    pub steps: &'static [Step],
}

/// What may be so, and end a spell.
#[derive(Clone, Copy, Debug)]
pub enum If {
    Not(&'static If),
    /// The second one is not asked if the first one is not so.
    Both(&'static If, &'static If),
    /// The second one is not asked if the first one is so.
    Either(&'static If, &'static If),
    /// The caster has cast it on themselves.
    Own,
    Is(Who, Class),
    /// They are under the spell itself already.
    UnderIt(Who),
    Under(Who, Skill),
    Affected(Who, AffectFlags),
    /// They have a flag of the first word that is a bit of the number of this skill: so the server asks
    /// whether they are under it.
    Marked(Who),
    More(Who, MoreAffectFlags),
    Immune(Who, Immunities),
    Resists(Who, Immunities),
    Fights(Who),
    /// They sleep, or cannot even do that.
    Sleeps(Who),
    /// A player has gone into this monster.
    Borrowed(Who),
    /// They lie there stunned, or worse.
    Stunned(Who),
    God(Who),
    /// By their race.
    Undead(Who),
    /// One of the seven races that can be befriended.
    Animal,
    /// They are a player, also in another shape.
    Plays(Who),
    /// A monster is like that.
    Has(Who, MonsterFlags),
    /// Whoever it is for is of a higher level than the spell.
    Above,
    /// The same, than the caster.
    Outranked,
    /// Nobody else can follow the caster: [`has_place_for_more`].
    NoPlaceForMore,
    /// Whoever it is for leads the caster, or somebody who does.
    LeadsTheActor,
    /// The spell is of this level or a higher one.
    Level(u8),
    /// The caster is of this level or a higher one, in any class.
    ActorLevel(u8),
    /// It came out of a potion.
    Drunk,
    /// Whoever it is for saves themselves, with what helps them.
    Saved(Saving, i32),
    /// The same with what helps them against somebody who wants to be the master of their mind.
    KeepsTheirMind,
    /// They save themselves each time: once, and once more for each level that the spell is above
    /// theirs.
    HoldsOut(Saving),
    /// The actor is not good enough at it for whoever it is for.
    Loses(Contest),
    /// The actor gets the better of them by what this class has taught.
    Outdoes(Class),
    /// One chance in so many has not come.
    Unlucky(i32),
    /// It is drawn from 1 to 100, and is less than this.
    Percent(i32),
    /// They have their level in so many chances.
    ByLevel(Who, u8),
    /// The better whoever it is for is, the likelier: always for one who is as good as the actor.
    Dares,
    /// A song needs an instrument, and the caster has none that anybody can play. They have read so.
    NoInstrument,
    Rides(Who),
    /// They are hungry or thirsty, or have drunk too much.
    Needy(Who),
    /// They have less movement left than this.
    Tired(Who, i16),
    /// The actor is under water.
    UnderWater,
    /// So many or more fight them, wherever those are.
    Crowded(Who, usize),
    /// They wear or hold something there.
    Wears(Who, Slot),
    /// They are a monster, or a player in the shape of one.
    IsMonster(Who),
    /// The one whom it is for is too quick for the actor, by what the actor knows of it.
    TooQuick(Race),
    /// The actor has learned to keep their balance, and does it now.
    KeepsBalance,
    /// The actor may not attack whoever it is for, or the two are of one group.
    Spared,
    /// Whom they fight is not in this room any more.
    Escaped(Who),
    HasHands(Who),
    /// They are of this level or a higher one, in this class.
    LevelIn(Who, Class, u8),
    /// They have less mana left than this.
    Drained(Who, i16),
    /// The actor has less mana than their highest level.
    ManaBelowLevel,
    /// They have learned this, and one draw says that it helps them now. For who has not, nothing is drawn.
    Masters(Who, Skill),
    /// One draw says that the actor does not know well enough what they do.
    Fails,
    /// This one of the two fights the other one.
    Faces(Who),
    /// They hold somebody.
    Holds(Who),
    /// Somebody holds them.
    Held(Who),
    /// Whoever it is for gets out of the grip of the actor: [`World::escape`].
    GetsAway,
    /// Somebody fights whoever it is for, in the room of the actor.
    Attacked,
    /// Somebody fights in the room of the actor.
    Battle,
    /// They hold a weapon with which one can stab.
    Stabs(Who),
    /// They wield a weapon, and not something else.
    Armed(Who),
    /// The actor is not good enough at it for whom they fight.
    LosesToTheEnemy(Contest),
    /// Whoever it is for has noticed who struck them from behind, and can turn on them.
    Infuriated,
    /// They are less good than this.
    Worse(Who, i32),
    /// They have just as many hit points as they can have by their levels. With what their age gives them they
    /// have more, and so does somebody whom a spell has strengthened.
    Unhurt(Who),
    /// The further the actor is above whoever it is for, the likelier: 5 of 100 for each level.
    Overawed,
    /// Nobody more can follow the actor. They have read so.
    NoPlace,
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
    /// If it is so, these happen, and the spell goes on.
    When(If, &'static [Step]),
    /// If it is so, these happen and the spell is over.
    Stop(If, &'static [Step]),
    /// If it is so the first happen, and otherwise the second. It is asked once: what is drawn for it
    /// is drawn once.
    Either(If, &'static [Step], &'static [Step]),
    /// If it is not so around the caster, they read what is missing and the spell is over.
    Needs(Needs),
    All(&'static [Step]),
    /// One of the two turns on the other. If they fight already, they go on with that.
    Attacks(Who),
    Hurts(&'static Hurt),
    /// One or all charges after a successful kick.
    Releases,
    /// Everybody around whom the actor may hurt is hurt: [`bursts`].
    Bursts(&'static Burst),
    /// One of the two strikes the other, if they can, and may miss. These follow if neither is gone.
    Strikes {
        by: Who,
        blow: Blow,
        then: &'static [Step],
    },
    /// All read of the actor as of somebody who strikes the other one with this skill, and hits or
    /// misses. It hurts nobody, but whoever is struck may run away. These follow if neither is gone.
    Shows {
        hits: bool,
        then: &'static [Step],
    },
    /// What whoever it is for wields falls into the room, and then what they have loaded. `$p` is the
    /// first of the two in what the room, the actor and the other one read of it.
    Disarms {
        seen: &'static str,
        mine: &'static str,
        theirs: &'static str,
    },
    /// The actor reads this, with the name of whoever it is for between the two.
    Names(&'static str, &'static str),
    /// It takes so much of the mana that the skill asks for.
    Pays(Mana),
    /// One point of mana per level, half if the skill failed.
    PaysByLevel(Drawn),
    /// They cannot do anything else for so many rounds. That is the last word on it: a wait that
    /// something before this step gave them is over. Whoever has died of that does not wait.
    Waits(Who, u8),
    /// Nobody is under this spell or skill any more.
    Free(Who, Skill),
    Tell(Who, &'static str),
    /// The same by `cprintf`: the colors end with it, also if it has none.
    Print(Who, &'static str),
    /// Told in the way of what somebody does, which nobody reads who sleeps.
    Show(Who, &'static str),
    /// For everybody else in the room. Only whoever sees them reads it if `hidden`.
    Around {
        of: Who,
        text: &'static str,
        hidden: bool,
    },
    /// The same, and they also read it while they sleep.
    Feels(Who, &'static str),
    /// What one of the two does to the other: `$n` and `$N`. The other one does not count as somebody
    /// else in the room: what is for the room is not for them.
    Between {
        by: Who,
        text: &'static str,
        to: To,
        hidden: bool,
    },
    /// Whoever it is for cannot do anything for some rounds.
    Paralyses(Stun),
    /// They lie there stunned.
    Drops,
    /// They sit there, unless their wounds do not even let them do that.
    Sits(Who),
    FallsAsleep,
    /// They fight nobody any more, and nobody in the room fights them.
    Peace,
    /// Whoever it is for does not forget who did this.
    Hates,
    /// They turn on the caster, if they still can and there are not too many already.
    StrikesBack,
    /// Poison runs through whoever it is for: see [`poison`].
    Poison,
    /// Whoever it is for runs away.
    Flees,
    /// A monster no longer attacks whom it meets.
    Calms,
    /// They follow the caster and do what that one says, by this spell or skill.
    Charms(Skill),
    /// No thing that they wear or carry is cursed any more.
    Purify,
    /// They have these flags from now on, and no effect that could end gives them: see [`sets`].
    Sets(Who, Unbound),
    /// They have it no more, whatever gives it.
    Clears(Who, AffectFlags),
    /// The actor sits down to rest.
    Rests,
    /// It takes so much of the actor's movement.
    Tires(i32),
    /// What the actor wears or holds there goes into their inventory.
    TakesOff(&'static [Slot]),
    /// It takes so much of the actor's mana.
    Drains(i32),
    /// This one fights the other one from now on, and nobody else.
    Faces(Who),
    /// This one is told to fight the other one, and does unless they fight already. In either case neither
    /// hides any more: [`Magic::attacks`].
    Provokes(Who),
    /// The blows of their next turn change.
    Paces(Who, Pace),
    /// The actor reads this of whoever it is for, and behind it how much it hurts if they want to see
    /// that. What `hits` is only read by who sees themselves, as in the server.
    Counts {
        text: &'static str,
        hits: bool,
    },
    /// They fight nobody any more, whoever fights them. Whoever sat or slept stands.
    StopsFighting(Who),
    /// The actor holds whoever it is for, whom they fight.
    Holds,
    /// The actor lets go whom they hold.
    LetsGo,
    /// The actor takes the place of whoever it is for: [`relieves`].
    Relieves,
    /// The actor takes the place of each of their group: [`relieves_all`]. These come before that, and
    /// are about the one who was attacked.
    RelievesAll(&'static [Step]),
    /// Whom the actor fights reads this, of themselves and of whoever it is for.
    TellsTheEnemy(&'static str),
    /// Whom the actor fights fights whoever it is for from now on: [`diverts`].
    Diverts,
    /// The actor stabs whoever it is for from behind: [`stabs`].
    Stabs {
        circles: bool,
    },
    /// The actor takes mana from whoever it is for: [`takes_mana`](heals::takes_mana). The first happen if
    /// there was some to take, and otherwise the second.
    TakesMana {
        some: &'static [Step],
        nothing: &'static [Step],
    },
    /// The gifts of a paladin precede the first steps. The other steps end the skill without a wait.
    Blesses {
        some: &'static [Step],
        nothing: &'static [Step],
    },
    /// The actor heals whoever it is for, so many points for each of their levels in this class.
    Heals {
        by: Class,
        times: i32,
    },
    /// This spell happens as well, to whoever it is for.
    Also(Skill),
    /// A phantasm follows the actor: [`phantasm`](company::phantasm).
    CallsAPhantasm,
    /// The actor is in this body from now on. Nothing comes after it for the one that they had.
    Becomes(&'static Guise),
}

/// One of the two hurts the other, in this order: it is drawn how much it does, some things happen,
/// the other one may save themselves, and then it hurts.
#[derive(Clone, Copy, Debug)]
pub struct Hurt {
    pub by: Who,
    pub points: Points,
    /// These happen once it is drawn how much it does, and before it hurts.
    pub meanwhile: &'static [Step],
    /// If it is so it does nothing, and they read that.
    pub misses: Option<If>,
    pub save: Option<Save>,
    /// These happen to whoever does not save themselves, before it hurts and only if it does.
    pub unsaved: &'static [Step],
    /// These follow if neither of the two is gone. Each may have died of it: somebody may have a
    /// shield that hurts whoever strikes them.
    pub then: &'static [Step],
}

pub(crate) const HURT: Hurt = Hurt {
    by: Who::Actor,
    points: Points::Nothing,
    meanwhile: &[],
    misses: None,
    save: None,
    unsaved: &[],
    then: &[],
};

#[derive(Clone, Copy, Debug)]
pub enum Points {
    /// It misses, and they read that.
    Nothing,
    Dice(Dice),
    /// So many times what a blow does with what they wield, or with their bare hands. It is a blow
    /// that cannot miss.
    Weapon {
        times: i32,
    },
    /// What the weapon that they wield does to each, if they do not miss, as they whirl around with it.
    Whirl {
        hits: bool,
    },
    /// Dice again. How many of their points count is up to how good the actor is, and how bad the other one.
    OfFaith(Dice),
    /// What was drawn before anything was asked: [`Feat::draws`](crate::skills::feats::Feat::draws).
    Drawn,
    /// Half as many dice as the actor has levels. They have more sides the heavier their shield is, and
    /// the heavier they are themselves against the other one.
    Shield,
}

/// How the blows of a turn change.
#[derive(Clone, Copy, Debug)]
pub enum Pace {
    /// As many again, and one more for each 12 levels.
    Twice,
    /// Half as many again.
    More,
    /// They lose half as many, of those that they were to have besides their own.
    Fewer,
}

/// So many dice with so many sides, by the highest level of the actor.
#[derive(Clone, Copy, Debug)]
pub struct Dice(pub fn(i32) -> (i32, i32));

/// How somebody hurts all around at once.
#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub points: Points,
    /// These happen before each who is hurt.
    pub each: &'static [Step],
    /// Those elsewhere in the same zone read this.
    pub near: &'static str,
    pub save: Option<Save>,
    /// If it has hurt anybody, whoever did it reads this and is hurt as well: 50 points for each of their
    /// own levels that those had together.
    pub recoils: Option<&'static str>,
}

/// Whoever saves themselves is hurt half as much.
#[derive(Clone, Copy, Debug)]
pub struct Save {
    pub against: Saving,
    /// Helps against it: see [`Saver`](super::saving::Saver).
    pub bonus: i32,
}

/// Something that somebody is under from now on.
#[derive(Clone, Copy, Debug)]
pub struct Gift {
    pub to: Who,
    /// The skill whose name it has, if it is not the spell itself.
    pub of: Option<Skill>,
    pub on: On,
    pub by: By,
    /// Of the first word of flags, or of the second if `on` says so.
    pub flags: i64,
    pub hours: fn(i32) -> i32,
    /// In each hour. Whoever casts it pays with this, for as long as they can, and the hours do not
    /// count. Those are for a spell from an item.
    pub mana: i32,
    /// It stands beside what they are under of the same already, and is not made one with it.
    pub is_another: bool,
    /// What it makes of whoever gets it, for as long as there is mana for it.
    pub form: Form,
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
    /// By the highest level of the caster, even if it comes out of an item.
    ActorLevel(fn(i32) -> i32),
}

const NOBODY_ELSE: By = By::Level(|_| 0);

pub(crate) const GIFT: Gift = Gift {
    to: Who::Target,
    of: None,
    on: On::Nothing,
    by: NOBODY_ELSE,
    flags: 0,
    hours: |_| 0,
    mana: 0,
    is_another: false,
    form: Form::Unchanged,
};

pub(crate) const fn tell(who: Who, text: &'static str) -> Step {
    Step::Tell(who, text)
}

/// Whoever does not see them reads nothing.
pub(crate) const fn seen(of: Who, text: &'static str) -> Step {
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

/// What the caster reads about whoever it is for.
pub(super) const fn finds(text: &'static str) -> Step {
    Step::Between {
        by: Who::Actor,
        text,
        to: To::Actor,
        hidden: false,
    }
}

/// A step that charms somebody, or puts them into a group, does not compile: that is
/// [`World::charm`](crate::world::live::World::charm). Only constants may call this:
/// `nothing-stops-the-game` in `.semguard/rules`.
pub(crate) const fn sets(who: Who, affected: AffectFlags) -> Step {
    let (flags, bonds) = Unbound::split(Flags {
        affected,
        ..Flags::NONE
    });
    // semguard: -nothing-stops-the-game -- it stops the compiler, as only constants may call this
    assert!(bonds.0 == 0, "it takes somebody whom they follow");
    Step::Sets(who, flags)
}

/// Nobody wins over whoever sleeps, or a monster that a player has gone into: `pays_no_attention`.
pub(crate) const PAYS_ATTENTION: Step = Step::Stop(
    If::Either(&If::Sleeps(Target), &If::Borrowed(Target)),
    &[tell(Actor, "They are not paying any attention to you.\n\r")],
);

/// From now on this is so whatever they wear and are under.
pub(crate) const fn hardens(who: Who, immunity: Immunity) -> Step {
    let (flags, _) = Unbound::split(Flags {
        immunity,
        ..Flags::NONE
    });
    Step::Sets(who, flags)
}

pub(crate) const fn affected(flags: AffectFlags) -> Gift {
    Gift {
        flags: flags.0 as i64,
        ..GIFT
    }
}

pub(crate) const fn more(flags: MoreAffectFlags) -> Gift {
    Gift {
        on: On::FlagsOfMore,
        flags: flags.0 as i64,
        ..GIFT
    }
}

use Who::{Actor, Target};

/// Better eyes.
const INFRAVISION: Gives = Gives {
    potion: Potion::Weaker(20),
    steps: &[
        Step::Stop(
            If::Affected(Target, AffectFlags::INFRAVISION),
            &[tell(Actor, "Nothing seems to happen.\n\r")],
        ),
        Step::Gift(Gift {
            hours: |level| level,
            mana: 1,
            ..affected(AffectFlags::INFRAVISION)
        }),
        tell(Target, "$CrYour eyes glow red.\n\r"),
        felt(Target, "$Cg$n's$Cr eyes glow red.\n\r"),
    ],
};

const NOTHING_SEEMS: &[Step] = &[Step::Show(Actor, "Nothing seems to happen.")];

const DETECT_INVISIBILITY: Gives = Gives {
    potion: Potion::Weaker(10),
    steps: &[
        Step::Stop(
            If::Affected(Target, AffectFlags::DETECT_INVISIBLE),
            NOTHING_SEEMS,
        ),
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::DETECT_INVISIBLE)
        }),
        felt(Target, "$CY$n's eyes briefly glow yellow"),
        tell(Target, "$CYYour eyes tingle.\n\r"),
    ],
};

/// It asks the caster whether they are under it, and tells them.
const SENSE_LIFE: Gives = Gives {
    potion: Potion::Weaker(10),
    steps: &[
        Step::Stop(If::Affected(Actor, AffectFlags::SENSE_LIFE), NOTHING_SEEMS),
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::SENSE_LIFE)
        }),
        tell(Actor, "Your feel your awareness improve.\n\r"),
        felt(Target, "$n seems to be more aware.\n\r"),
    ],
};

const TRUE_SIGHT: Gives = Gives {
    potion: Potion::Weaker(10),
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::TRUE_SIGHT), NOTHING_SEEMS),
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 2,
            ..affected(AffectFlags::TRUE_SIGHT)
        }),
        tell(Target, "Your eyes glow silver.\n\r"),
        felt(Target, "$n's eyes glow silver.\n\r"),
    ],
};

const SENSE_AURA: Gives = Gives {
    potion: Potion::Weaker(10),
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::SENSE_AURA), NOTHING_SEEMS),
        Step::Gift(Gift {
            hours: |level| level / 2,
            mana: 1,
            ..affected(AffectFlags::SENSE_AURA)
        }),
        tell(Target, "$CyYour eyes blur and then refocus.\n\r"),
        felt(Target, "$n's eyes blur and then refocus.\n\r"),
    ],
};

/// For people. What it does to things is in [`things`](super::things).
const INVISIBILITY: Gives = Gives {
    potion: Potion::Weaker(40),
    steps: &[
        Step::Stop(
            If::Affected(Target, AffectFlags::INVISIBLE),
            &[tell(Actor, "Nothing seems to happen.\n\r")],
        ),
        seen(Target, "$Cw$n slowly fades out of existence."),
        tell(Target, "$CwYou vanish.\n\r"),
        Step::Gift(Gift {
            hours: |level| level * 2,
            mana: 1,
            ..affected(AffectFlags::INVISIBLE)
        }),
    ],
};

const WATER_BREATH: Gives = Gives {
    potion: Potion::Weaker(10),
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::WATERBREATH), &[]),
        Step::Gift(Gift {
            hours: |level| level,
            mana: 1,
            ..affected(AffectFlags::WATERBREATH)
        }),
        tell(Target, "You make a face like a fish.\n\r"),
        seen(Target, "$n makes a face like a fish."),
    ],
};

const REGENERATE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::REGENERATE), &[]),
        tell(Target, "You feel a regenerative force enter your body.\n\r"),
        seen(Target, "A regenerative force is channeled into $n."),
        Step::Gift(Gift {
            hours: |_| 3,
            mana: 5,
            ..affected(AffectFlags::REGENERATE)
        }),
    ],
};

const ARMOR: Gives = Gives {
    potion: Potion::Weaker(20),
    steps: &[
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Gift(Gift {
            on: On::Armor,
            by: By::Level(|level| -10 - level),
            hours: |level| (level + 4) / 5,
            mana: 2,
            ..GIFT
        }),
        tell(Target, "$CwYou feel less vulnerable now.\n\r"),
        seen(Target, "$Cg$n $Cwis less vulnerable now."),
    ],
};

/// Shields that burn whoever hits, and the like. A potion lasts for the longer the better it is.
macro_rules! shield {
    ($has:expr, $gift:expr, $own:literal, $others:literal) => {
        Gives {
            potion: Potion::Lasts(|level| level / 20),
            steps: &[
                Step::Stop($has, &[]),
                tell(Target, $own),
                seen(Target, $others),
                Step::Gift(Gift {
                    hours: |_| 3,
                    mana: 10,
                    ..$gift
                }),
            ],
        }
    };
}

macro_rules! more_shield {
    ($flag:ident, $own:literal, $others:literal) => {
        shield!(
            If::More(Target, MoreAffectFlags::$flag),
            more(MoreAffectFlags::$flag),
            $own,
            $others
        )
    };
}

const FIRE_SHIELD: Gives = shield!(
    If::Affected(Target, AffectFlags::FIRESHIELD),
    affected(AffectFlags::FIRESHIELD),
    "You start glowing red.\n\r",
    "$n is surrounded by a flaming red aura."
);

const SANCTUARY: Gives = shield!(
    If::Affected(Target, AffectFlags::SANCTUARY),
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
    on: On::Armor,
    by: By::Level(|level| -10 - level),
    hours: |_| 6,
    mana: 1,
    is_another: true,
    ..GIFT
};
const NOT_PIERCED: Gift = Gift {
    on: On::Resistant,
    by: By::Level(|_| Immunities::PIERCE.0 as i32),
    mana: 3,
    ..HARD_SKIN
};

const STONE_SKIN: Gives = Gives {
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Gift(HARD_SKIN),
        Step::When(If::Level(76), &[Step::Gift(NOT_PIERCED)]),
        tell(Target, "Your skin hardens into a stone like substance.\n\r"),
        seen(Target, "$n's skin hardens into a stone like substance."),
    ],
};

/// It asks the caster whether they are under it. Below level 76 nobody reads that it worked.
const PETRIFY: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::UnderIt(Actor), &[]),
        Step::Gift(HARD_SKIN),
        Step::When(
            If::Level(76),
            &[
                Step::Gift(NOT_PIERCED),
                tell(Actor, "Your skin becomes very hard and petrifies.\n\r"),
                seen(Actor, "$n's skin becomes very hard and petrifies."),
            ],
        ),
    ],
};

/// Who drinks it reads nothing of it.
const SHIELD: Gives = Gives {
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Gift(Gift {
            on: On::Armor,
            by: By::Class {
                pure: |level| -20 - level,
                others: |level| -10 - level,
            },
            hours: |_| 10,
            mana: 1,
            ..GIFT
        }),
        Step::When(
            If::Not(&If::Drunk),
            &[
                tell(Target, "You are surrounded by a force shield.\n\r"),
                seen(Target, "$n is surrounded by a force shield."),
            ],
        ),
    ],
};

const POISON_SHIELD: Gives = Gives {
    potion: Potion::Lasts(|level| level / 20),
    steps: &[
        Step::Stop(If::More(Target, MoreAffectFlags::POISONSHIELD), &[]),
        tell(Target, "You start growing snakes from your body.\n\r"),
        seen(Target, "$n is surrounded by hundreds of snakes."),
        Step::When(
            If::Not(&If::Immune(Target, Immunities::POISON)),
            &[Step::Poison],
        ),
        Step::Gift(Gift {
            hours: |_| 3,
            mana: 10,
            ..more(MoreAffectFlags::POISONSHIELD)
        }),
    ],
};

const fn blessing(on: On) -> Step {
    Step::Gift(Gift {
        on,
        by: By::Level(|level| -(level / 10).max(1)),
        hours: |level| level,
        mana: 1,
        ..GIFT
    })
}

const BLESS: Gives = Gives {
    potion: Potion::Weaker(20),
    steps: &[
        Step::Stop(If::Fights(Target), &[]),
        Step::Stop(If::UnderIt(Target), &[]),
        blessing(Saving::Spell.throw()),
        tell(Target, "You feel truly blessed against magical energy.\n\r"),
        seen(Target, "$n is truly blessed against magical energy."),
        Step::When(
            If::ActorLevel(50),
            &[
                blessing(Saving::Paralysis.throw()),
                tell(Target, "You feel truly blessed by movement.\n\r"),
                seen(Target, "$n is truly blessed with a new gracefulness."),
            ],
        ),
        Step::When(
            If::ActorLevel(75),
            &[
                blessing(Saving::Petrification.throw()),
                tell(Target, "You feel truly blessed and less fearful.\n\r"),
                seen(Target, "$n is truly blessed with courage."),
            ],
        ),
        Step::When(
            If::ActorLevel(100),
            &[
                blessing(Saving::Rod.throw()),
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
        Step::When(
            If::ActorLevel(115),
            &[
                blessing(Saving::Breath.throw()),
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
};

const GREATER_STRENGTH: Gives = Gives {
    potion: Potion::Lasts(|level| (level / 20).max(10)),
    steps: &[
        Step::Stop(If::UnderIt(Target), NOTHING_SEEMS),
        Step::Gift(Gift {
            on: On::Strength,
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
};

const STONE_FIST: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Gift(Gift {
            on: On::DiceAndSides,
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
};

const WIND_WALK: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Needs(Needs(&[(
            Around::Outdoors,
            "You must be outdoors to call upon the winds.\n\r",
        )])),
        tell(Actor, "You call upon the winds for assistance!\n\r"),
        seen(Actor, "$n calls upon the winds for assistance!"),
        Step::Stop(If::Affected(Actor, AffectFlags::FLYING), &[]),
        Step::Gift(Gift {
            to: Actor,
            hours: |level| level,
            mana: 2,
            ..affected(AffectFlags::FLYING)
        }),
        tell(Actor, "You rise up off the ground.\n\r"),
        seen(Actor, "$n rises off the ground."),
    ],
};

const CAMOUFLAGE: Gives = Gives {
    potion: Potion::Weaker(4),
    steps: &[
        Step::Needs(Needs(&[
            (
                Around::Outdoors,
                "You must be outside to blend with the foliage.\n\r",
            ),
            (
                Around::OnFoot,
                "You cannot camouflage yourself and your mount.\n\r",
            ),
        ])),
        Step::Gift(Gift {
            hours: |level| level / 5,
            mana: 1,
            ..affected(AffectFlags::SNEAK)
        }),
        seen(
            Actor,
            "$n blends into the surrounding foliage and disappears!",
        ),
        tell(
            Actor,
            "You blend in with the surrounding foliage, moving undetected!\n\r",
        ),
    ],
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
    potion: Potion::Same,
    steps: &[Step::Gift(track(1)), AWARENESS[0], AWARENESS[1]],
};
const MAJOR_TRACK: Gives = Gives {
    potion: Potion::Same,
    steps: &[Step::Gift(track(2)), AWARENESS[0], AWARENESS[1]],
};

/// Whoever is not saved is blind for a while.
const BLINDS: &[Step] = &[
    Step::Stop(
        If::Saved(Saving::Spell, 0),
        &[
            tell(Target, "You avoid being blinded!\n\r"),
            seen(Target, "$n avoids being blinded!"),
        ],
    ),
    Step::Gift(Gift {
        of: Some(Skill::Blindness),
        on: On::HitAndDamage,
        by: By::Level(|level| -(level / 15).max(1)),
        hours: |_| 10,
        mana: 1,
        ..affected(AffectFlags::BLIND)
    }),
    tell(Target, "You have been blinded!\n\r"),
    seen(Target, "$n seems to be blinded!"),
];

const BLINDNESS: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::UnderIt(Target), &[]),
        Step::All(BLINDS),
    ],
};

/// Blindness, by the light of the sun.
const SUNRAY: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Needs(Needs(&[
            (
                Around::Outdoors,
                "You must be outdoors to call upon the sun.\n\r",
            ),
            (Around::Daylight, "The sun is not out to help you.\n\r"),
        ])),
        tell(Actor, "You call upon the sun for assistance!\n\r"),
        seen(Actor, "$n calls upon the sun for assistance!"),
        Step::Attacks(Target),
        Step::Stop(If::Under(Target, Skill::Blindness), &[]),
        Step::All(BLINDS),
    ],
};

/// For people, as with [`INVISIBILITY`].
const CURSE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Stop(If::Saved(Saving::Spell, 0), &[]),
        Step::Gift(Gift {
            on: On::SavingThrows,
            by: By::Level(|level| (level / 10).max(1)),
            hours: |_| 10,
            mana: 1,
            ..GIFT
        }),
        tell(Target, "You feel very uncomfortable!\n\r"),
        seen(Target, "$n is cursed!"),
    ],
};

/// The mana of the caster keeps it up also when it comes from an item.
const FAERIE_FIRE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Stop(If::Saved(Saving::Spell, 0), &[]),
        Step::Gift(Gift {
            on: On::Armor,
            by: By::Level(|level| 10 + level),
            hours: |_| 0,
            mana: 1,
            ..GIFT
        }),
        tell(Target, "You are briefly surrounded by a redish glow!\n\r"),
        seen(Target, "$n is briefly surrounded by a redish glow!"),
    ],
};

const WEAKNESS: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::UnderIt(Target), &[]),
        Step::Stop(If::Saved(Saving::Spell, 0), &[]),
        Step::Gift(Gift {
            on: On::Strength,
            by: By::Level(|level| -(level / 10).max(1)),
            hours: |_| 1,
            mana: 1,
            is_another: true,
            ..GIFT
        }),
        tell(Target, "You feel weakend!\n\r"),
        seen(Target, "$n is weakened!"),
    ],
};

/// What druids brew so that somebody breathes like a dragon. Only who drinks it can have it: they
/// are the caster, too.
macro_rules! breath {
    ($flag:ident, $own:literal, $others:literal) => {
        Gives {
            potion: Potion::Weaker(20),
            steps: &[
                Step::Stop(If::More(Actor, MoreAffectFlags::$flag), &[]),
                tell(Target, $own),
                seen(Target, $others),
                Step::Gift(Gift {
                    to: Actor,
                    hours: |level| level,
                    mana: 10,
                    ..more(MoreAffectFlags::$flag)
                }),
            ],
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

/// Those that end what another spell has begun. What gives the same in another way stays.
const CURE_BLIND: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Not(&If::Under(Target, Skill::Blindness)), &[]),
        Step::Free(Target, Skill::Blindness),
        tell(Target, "Your clarity of vision returns.\n\r"),
        seen(Target, "$n's clarity of vision returns."),
    ],
};

/// For people. What it does to things is in [`things`](super::things), as with all that follow here
/// and can be cast on both.
const REMOVE_CURSE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(
            If::Not(&If::Under(Target, Skill::Curse)),
            &[finds("$N is not cursed!")],
        ),
        Step::Free(Target, Skill::Curse),
        tell(Target, "You feel better now.\n\r"),
        seen(Target, "$n is not cursed anymore."),
    ],
};

/// It also says so when they are poisoned by something else, which stays.
const REMOVE_POISON: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Not(&If::Affected(Target, AffectFlags::POISON)), &[]),
        Step::Free(Target, Skill::Poison),
        tell(Target, "A pleasant feeling runs through your body.\n\r"),
        seen(Target, "$n looks much healthier."),
    ],
};

/// The same, with what bashes and pinches leave.
const REMOVE_PARALYSIS: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Not(&If::Affected(Target, AffectFlags::PARALYSIS)), &[]),
        Step::Free(Target, Skill::Paralyze),
        Step::Free(Target, Skill::Stun),
        tell(
            Target,
            "A warm feeling penetrates your body and you are able to move again.",
        ),
        seen(Target, "$n is able to move again."),
    ],
};

const DETECT_POISON: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(
            If::Affected(Target, AffectFlags::POISON),
            &[
                Step::Stop(
                    If::Own,
                    &[tell(Actor, "You can sense poison in your blood!\n\r")],
                ),
                finds("You sense that $N is poisoned."),
            ],
        ),
        Step::Stop(If::Own, &[tell(Actor, "You sense no poison.\n\r")]),
        finds("You sense that $N is not poisoned."),
    ],
};

const RAY_OF_PURIFICATION: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Between {
            by: Who::Actor,
            text: "$n raises a hand and a cleansing ray of light strikes $N.",
            to: To::Room,
            hidden: false,
        },
        finds("You call upon the power of your deity to purify $N"),
        Step::Purify,
    ],
};

const POISON: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Attacks(Target),
        Step::Stop(If::Saved(Saving::Paralysis, 4), &[]),
        Step::Poison,
    ],
};

const FLIES: Gift = Gift {
    hours: |level| level,
    mana: 2,
    ..affected(AffectFlags::FLYING)
};

/// Bards sing it, unless it comes out of a potion.
const FLY: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::FLYING), &[]),
        Step::When(
            If::Not(&If::Drunk),
            &[Step::Stop(
                If::Is(Actor, Class::Bard),
                &[
                    Step::Stop(If::NoInstrument, &[]),
                    Step::Gift(FLIES),
                    tell(Target, "Your song causes you to float off the ground.\n\r"),
                    seen(Target, "$n's feet rise off the ground."),
                ],
            )],
        ),
        Step::Gift(FLIES),
        tell(Target, "Your feet rise up off the ground.\n\r"),
        seen(Target, "$n's feet rise off the ground."),
    ],
};

const BLUR: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(
            If::Unlucky(3),
            &[finds(
                "Your attempt at singing left something to be desired.",
            )],
        ),
        Step::Gift(Gift {
            of: Some(Skill::IllusionaryShroud),
            hours: |_| 25,
            mana: 10,
            ..affected(AffectFlags::ILLUSION)
        }),
        tell(Target, "Your shape starts to waver and blur!\n\r"),
        seen(Target, "$n starts to waver and blur!"),
    ],
};

const SILENCE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(If::UnderIt(Target), &[finds("$N is already silenced.")]),
        Step::Stop(
            If::Saved(Saving::Spell, -1),
            &[
                finds("$N seems disinterested in your lousy attempt at singing."),
                Step::Between {
                    by: Who::Actor,
                    text: "$N seems disinterested in $s's singing.",
                    to: To::Room,
                    hidden: false,
                },
            ],
        ),
        Step::Gift(Gift {
            hours: |_| 25,
            mana: 10,
            ..affected(AffectFlags::SILENCE)
        }),
        tell(
            Target,
            "Your mouth suddenly seems sealed shut - you cannot speak!\n\r",
        ),
        seen(Target, "$n suddenly has trouble speaking!"),
    ],
};

const PARALYZE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Affected(Target, AffectFlags::PARALYSIS), &[]),
        Step::Attacks(Target),
        Step::Stop(
            If::Saved(Saving::Paralysis, 4),
            &[tell(Actor, "Your attempt to paralyze failed!\n\r")],
        ),
        Step::Paralyses(Stun::Paralysis),
        Step::Feels(Target, "Your limbs freeze in place!"),
        seen(Target, "$n is paralyzed!"),
        Step::Drops,
    ],
};

/// They sleep until it is over, or until they begin to fight.
const SLEEP: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::Sleeps(Target), &[]),
        Step::Stop(If::Saved(Saving::Spell, 4), &[Step::Attacks(Target)]),
        Step::When(If::Fights(Target), &[Step::Peace]),
        Step::Gift(Gift {
            hours: |level| level.min(5),
            ..affected(AffectFlags::SLEEP)
        }),
        SLEEPY[0],
        SLEEPY[1],
        Step::FallsAsleep,
    ],
};

const SLEEPY: [Step; 2] = [
    tell(Target, "You suddenly feel very sleepy... zzz...\n\r"),
    seen(Target, "$n lets out a big yawn and goes to sleep."),
];

/// All three read of a song that does nothing.
const fn in_vain(actor: &'static str, target: &'static str, others: &'static str) -> [Step; 3] {
    [
        finds(actor),
        Step::Between {
            by: Who::Actor,
            text: target,
            to: To::Other,
            hidden: true,
        },
        Step::Between {
            by: Who::Actor,
            text: others,
            to: To::Room,
            hidden: true,
        },
    ]
}

const NOT_NOW: &[Step] = &[finds("$N cannot enjoy your music right now.")];

/// The better they are, the likelier they do not like it at all. It does not end when they begin to
/// fight, as [`SLEEP`] does.
const LULLABYE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(If::Sleeps(Target), NOT_NOW),
        Step::Stop(If::Fights(Target), NOT_NOW),
        Step::Stop(
            If::Both(&If::Not(&If::God(Actor)), &If::Saved(Saving::Spell, 4)),
            &[
                Step::Stop(
                    If::ByLevel(Target, 125),
                    &[
                        Step::All(&in_vain(
                            "The now angry $N does not like your lullabye!",
                            "You are angered by $n's attempt to sing you to sleep!",
                            "$N becomes very critical of $n's singing - and attacks!",
                        )),
                        Step::Hates,
                        Step::StrikesBack,
                    ],
                ),
                Step::All(&in_vain(
                    "$N fails to enjoy your music.",
                    "$n sings an annyoing lullabye at you - with no effect.",
                    "$N ignores $n's lullabye.",
                )),
            ],
        ),
        Step::Gift(Gift {
            hours: |level| level.min(5),
            mana: 1,
            ..affected(AffectFlags::SLEEP)
        }),
        SLEEPY[0],
        SLEEPY[1],
        Step::FallsAsleep,
    ],
};

/// It is the mana of whoever plays that keeps it up, also if it comes out of an item.
const INSPIRE: Gives = Gives {
    potion: Potion::Same,
    steps: &[
        Step::Stop(If::NoInstrument, &[]),
        Step::Stop(
            If::Loses(Contest {
                between_equals: 50,
                counts: &[Ability::Intelligence, Ability::Charisma, Ability::Wisdom],
                armor: false,
                against: Immunities(0),
            }),
            &in_vain(
                "$N fails to be inspired by your music.",
                "$n sings a song of inspiration for you.",
                "$N ignores $n's lousy attempt at singing.",
            ),
        ),
        Step::Stop(
            If::Under(Target, Skill::Adrenalize),
            &[finds("Ooo I think $N is inspired enough already!.")],
        ),
        Step::Gift(Gift {
            of: Some(Skill::Adrenalize),
            on: On::HitAndDamage,
            by: By::ActorLevel(|level| level / 10),
            mana: 4,
            ..GIFT
        }),
        tell(Target, "You feel inspired!\n\r"),
        seen(Target, "$n suddenly gets a wild look in his eyes!."),
    ],
};

/// A song that changes how fast somebody is, or how sad.
macro_rules! song {
    ($flag:ident, $likely:literal by $($ability:ident)*, not if $($not_now:ident)*;
     $in_vain:expr, $already:literal, $own:literal, $others:literal) => {
        Gives {
            potion: Potion::Same,
            steps: &[
                Step::Stop(If::NoInstrument, &[]),
                $(Step::Stop(If::$not_now(Target), NOT_NOW),)*
                Step::Stop(
                    If::Loses(Contest {
                        between_equals: $likely,
                        counts: &[$(Ability::$ability),*],
                        armor: false,
                        against: Immunities::BARD,
                    }),
                    &$in_vain,
                ),
                Step::Stop(
                    If::More(Target, MoreAffectFlags::$flag),
                    &[finds($already)],
                ),
                Step::Gift(Gift {
                    hours: |level| level.min(5),
                    mana: 1,
                    ..more(MoreAffectFlags::$flag)
                }),
                tell(Target, $own),
                seen(Target, $others),
            ],
        }
    };
}

const SLOW: Gives = song!(
    SLOW, 30 by Dexterity Intelligence Charisma, not if Fights;
    in_vain(
        "$N fails to enjoy your music.",
        "$n sings a languid song - with no effect.",
        "$N ignores $n's slowing song.",
    ),
    "$N is already moving like a turtle....",
    "You suddenly feel very legtharic.. you ..slow... down....\n\r",
    "$n seems to be moving much more slowly now."
);

const HASTE: Gives = song!(
    HASTE, 30 by Dexterity Intelligence Charisma, not if Fights;
    in_vain(
        "$N fails to enjoy your music.",
        "$n's song does not seem to hasten you.",
        "$N ignores $n's hastening song.",
    ),
    "$N is already moving as fast as possible",
    "You suddenly feel yourself speeding up.\n\r",
    "$n seems to be moving much more quickly now."
);

const DESPAIR: Gives = song!(
    DESPAIR, 25 by Intelligence Wisdom, not if Sleeps Fights;
    in_vain(
        "$N fails to enjoy your music.",
        "$n sings a saddening song - with no effect.",
        "$N ignores $n's depressive song.",
    ),
    "$N is already crying their eyes out!",
    "You feel the weight of despair on your shoulders.\n\r",
    "$n's shoulders bend with despair."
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
pub const fn of(spell: Skill) -> Option<&'static Gives> {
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
        Skill::CureBlind => &CURE_BLIND,
        Skill::RemoveCurse => &REMOVE_CURSE,
        Skill::RemovePoison => &REMOVE_POISON,
        Skill::RemoveParalysis => &REMOVE_PARALYSIS,
        Skill::DetectPoison => &DETECT_POISON,
        Skill::RayOfPurification => &RAY_OF_PURIFICATION,
        Skill::Poison => &POISON,
        Skill::Fly => &FLY,
        Skill::Blur => &BLUR,
        Skill::Silence => &SILENCE,
        Skill::Paralyze => &PARALYZE,
        Skill::Sleep => &SLEEP,
        Skill::Lullabye => &LULLABYE,
        Skill::Inspire => &INSPIRE,
        Skill::Slow => &SLOW,
        Skill::Haste => &HASTE,
        Skill::Despair => &DESPAIR,
        Skill::Fear => &moods::FEAR,
        Skill::Terror => &moods::TERROR,
        Skill::Calm => &moods::CALM,
        Skill::Friends => &moods::FRIENDS,
        Skill::Charm => &moods::CHARM,
        _ => return None,
    })
}

pub const fn ward(spell: Skill) -> Option<&'static Ward> {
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
pub(crate) struct Both<'a> {
    working: Working<'a>,
    target: CharacterId,
    /// What the level counts for, which is less in many potions.
    level: i32,
    /// See [`Points::Drawn`].
    drawn: i32,
    /// The monk asked to spend every charge.
    all: bool,
}

impl<'a> Both<'a> {
    fn new(working: Working<'a>, target: CharacterId, potion: Potion) -> Both<'a> {
        let level = i32::from(working.level);
        let level = match potion {
            Potion::Weaker(by) if working.source == Source::Potion => level / i32::from(by),
            _ => level,
        };
        Both {
            working,
            target,
            level,
            drawn: 0,
            all: false,
        }
    }

    /// Somebody who uses a skill. `drawn` is what was drawn before anything was asked, if this skill
    /// does so.
    pub(crate) fn of_skill(
        working: Working<'a>,
        target: CharacterId,
        drawn: i32,
        all: bool,
    ) -> Both<'a> {
        Both {
            drawn,
            all,
            ..Both::new(working, target, Potion::Same)
        }
    }

    fn who(&self, who: Who) -> CharacterId {
        match who {
            Actor => self.working.caster,
            Target => self.target,
        }
    }

    fn other(&self, who: Who) -> CharacterId {
        match who {
            Actor => self.target,
            Target => self.working.caster,
        }
    }

    /// How well the actor knows what they do, in percent.
    fn known(&self, world: &World) -> i32 {
        let known = world.skill_of(self.working.caster, self.working.spell);
        known.unwrap_or(0).into()
    }

    /// Some of the steps of a skill. False if one of them ends it.
    pub(crate) fn go_on(&self, stage: &mut impl Magic, steps: &[Step]) -> bool {
        go_through(stage, self, Potion::Same, steps) == Goes::On
    }

    pub(crate) fn is_so(&self, stage: &mut impl Magic, what: If) -> bool {
        is_so(stage, self, what)
    }
}

impl Dice {
    pub(crate) fn draw(self, stage: &mut impl Magic, who: CharacterId) -> i32 {
        let Dice(of_level) = self;
        let (count, sides) = of_level(level_of(stage.world(), who).into());
        stage.random().dice(count, sides)
    }
}

pub(super) fn carry_out(
    stage: &mut impl Magic,
    working: Working,
    target: CharacterId,
    gives: &Gives,
) {
    let both = Both::new(working, target, gives.potion);
    let _: Goes = go_through(stage, &both, gives.potion, gives.steps);
}

impl Step {
    /// The steps inside this one, each of which may happen as well.
    pub const fn inside(&self) -> [&'static [Step]; 3] {
        match self {
            Step::When(_, steps)
            | Step::Stop(_, steps)
            | Step::All(steps)
            | Step::RelievesAll(steps)
            | Step::Shows { then: steps, .. }
            | Step::Strikes { then: steps, .. } => [steps, &[], &[]],
            Step::Either(_, first, second) => [first, second, &[]],
            Step::TakesMana { some, nothing } | Step::Blesses { some, nothing } => {
                [some, nothing, &[]]
            }
            Step::Hurts(hurt) => [hurt.meanwhile, hurt.unsaved, hurt.then],
            Step::Bursts(burst) => [burst.each, &[], &[]],
            Step::Gift(_)
            | Step::Needs(_)
            | Step::Attacks(_)
            | Step::Disarms { .. }
            | Step::Names(..)
            | Step::Pays(_)
            | Step::PaysByLevel(_)
            | Step::Releases
            | Step::Waits(..)
            | Step::Free(..)
            | Step::Tell(..)
            | Step::Print(..)
            | Step::Show(..)
            | Step::Around { .. }
            | Step::Between { .. }
            | Step::Feels(..)
            | Step::Paralyses(_)
            | Step::Drops
            | Step::Sits(_)
            | Step::FallsAsleep
            | Step::Peace
            | Step::Hates
            | Step::StrikesBack
            | Step::Poison
            | Step::Flees
            | Step::Calms
            | Step::Charms(_)
            | Step::Purify
            | Step::Sets(..)
            | Step::Clears(..)
            | Step::Rests
            | Step::TakesOff(_)
            | Step::Becomes(_)
            | Step::Tires(_)
            | Step::Drains(_)
            | Step::Faces(_)
            | Step::Provokes(_)
            | Step::Paces(..)
            | Step::Counts { .. }
            | Step::StopsFighting(_)
            | Step::Holds
            | Step::LetsGo
            | Step::Relieves
            | Step::TellsTheEnemy(_)
            | Step::Diverts
            | Step::Heals { .. }
            | Step::Also(_)
            | Step::CallsAPhantasm
            | Step::Stabs { .. } => [&[]; 3],
        }
    }

    /// Whether it changes nothing by itself.
    const fn only_says(&self) -> bool {
        matches!(
            self,
            Step::When(..)
                | Step::Stop(..)
                | Step::All(_)
                | Step::Either(..)
                | Step::Needs(_)
                | Step::Tell(..)
                | Step::Print(..)
                | Step::Show(..)
                | Step::Feels(..)
                | Step::Around { .. }
                | Step::Between { .. }
                | Step::TellsTheEnemy(_)
        )
    }
}

/// Whether these only say something, whatever is so.
pub(crate) const fn change_nothing(steps: &[Step]) -> bool {
    let mut place = 0;
    while place < steps.len() {
        let [first, second, third] = steps[place].inside();
        let says = steps[place].only_says()
            && change_nothing(first)
            && change_nothing(second)
            && change_nothing(third);
        if !says {
            return false;
        }
        place += 1;
    }
    true
}

/// Whether any of these asks for what was drawn at the beginning.
pub(crate) const fn use_the_drawn(steps: &[Step]) -> bool {
    let mut place = 0;
    while place < steps.len() {
        let is_one = match &steps[place] {
            Step::Hurts(Hurt { points, .. }) | Step::Bursts(Burst { points, .. }) => {
                matches!(points, Points::Drawn)
            }
            _ => false,
        };
        let [first, second, third] = steps[place].inside();
        if is_one || use_the_drawn(first) || use_the_drawn(second) || use_the_drawn(third) {
            return true;
        }
        place += 1;
    }
    false
}

fn is_so(stage: &mut impl Magic, both: &Both, what: If) -> bool {
    let world = stage.world();
    let flags = |who| world.flags_of(both.who(who)).unwrap_or_default();
    match what {
        If::Not(what) => !is_so(stage, both, *what),
        If::Both(first, second) => is_so(stage, both, *first) && is_so(stage, both, *second),
        If::Either(first, second) => is_so(stage, both, *first) || is_so(stage, both, *second),
        If::Own => both.target == both.working.caster,
        If::Is(who, class) => classes_of(stage.world(), both.who(who)).set.has(class),
        If::UnderIt(who) => is_under(world, both.who(who), both.working.spell),
        If::Under(who, spell) => is_under(world, both.who(who), spell),
        If::Affected(who, flag) => flags(who).affected.has(flag),
        If::Marked(who) => {
            let number = both.working.spell.number();
            flags(who).affected.has(AffectFlags(number.into()))
        }
        If::More(who, flag) => flags(who).more.has(flag),
        If::Immune(who, against) => flags(who).immunity.immune.has(against),
        If::Resists(who, against) => flags(who).immunity.resistant.has(against),
        If::Level(least) => both.working.level >= least,
        If::ActorLevel(least) => level_of(world, both.working.caster) >= least,
        If::Drunk => both.working.source == Source::Potion,
        If::Fights(who) => world.opponent(both.who(who)).is_some(),
        If::Sleeps(who) => {
            let one = world.character(both.who(who));
            one.is_none_or(|one| !one.life().position().is_above(Position::Sleeping))
        }
        If::Borrowed(who) => world.is_borrowed(both.who(who)),
        If::Stunned(who) => {
            let one = world.character(both.who(who));
            one.is_none_or(|one| !one.life().position().is_above(Position::Stunned))
        }
        If::God(who) => is_god(stage, both.who(who)),
        If::Undead(who) => is_undead(world, both.who(who)),
        // Reptiles through carnivores and omnivores. Herbivores (14) are absent in skills.c.
        If::Animal => world
            .character(both.target)
            .is_some_and(|one| matches!(one.traits().race, 8..=13 | 15)),
        If::Plays(who) => {
            let one = world.character(both.who(who));
            one.is_some_and(|one| one.is_player())
        }
        If::Has(who, flag) => {
            let one = world.character(both.who(who));
            one.is_some_and(|one| one.traits().flags.has(flag))
        }
        If::Above => level_of(world, both.target) > both.working.level,
        If::Outranked => level_of(world, both.target) > level_of(world, both.working.caster),
        If::NoPlaceForMore => !has_place_for_more(world, both.working.caster),
        If::LeadsTheActor => {
            let follows = world.may_follow(both.target, both.working.caster);
            follows == Err(CannotFollow::Circle)
        }
        If::Saved(saving, bonus) => saves(stage, both.target, saving, bonus),
        If::KeepsTheirMind => {
            let hold = world.hold_of_their_mind(both.target, both.working.caster);
            hold.is_none_or(|bonus| saves(stage, both.target, Saving::Spell, bonus))
        }
        If::HoldsOut(saving) => {
            let theirs = level_of(world, both.target);
            (theirs..=both.working.level).all(|_| saves(stage, both.target, saving, 0))
        }
        If::Loses(contest) => loses(stage, both, both.target, contest),
        If::Outdoes(class) => {
            let caster = both.working.caster;
            let levels = world.character(caster).map(|is| is.life().levels());
            let level = levels.map_or(0, |levels| levels.of(class));
            let (one, other) = (world.contender(caster), world.contender(both.target));
            let (Some(one), Some(other)) = (one, other) else {
                return false;
            };
            outdoes(level, &one, &other, stage.random())
        }
        If::ByLevel(who, out_of) => {
            let level = level_of(world, both.who(who));
            stage.random().number(1, out_of.into()) <= level.into()
        }
        If::Dares => {
            let level = level_of(world, both.target);
            let most = level_of(world, both.working.caster);
            stage.random().number(1, most.into()) <= level.into()
        }
        If::Unlucky(one_in) => stage.random().number(1, one_in) != 1,
        If::Percent(below) => stage.random().percent() < below,
        If::NoInstrument => !has_instrument(stage, both.working.caster),
        If::Rides(who) => world.mount(both.who(who)).is_some(),
        If::Needy(who) => world.character(both.who(who)).is_some_and(|one| {
            let now = one.conditions();
            now.of(Condition::Full) == 0
                || now.of(Condition::Quenched) == 0
                || now.of(Condition::Drunk) > 7
        }),
        If::Tired(who, least) => {
            let one = world.character(both.who(who));
            one.is_none_or(|one| one.energy().movement() < least)
        }
        If::UnderWater => is_under_water(stage, both.working.caster),
        If::Crowded(who, least) => world.attacker_count(both.who(who)) >= least,
        If::Wears(who, slot) => world.worn(both.who(who), slot).is_some(),
        If::IsMonster(who) => {
            let one = world.character(both.who(who));
            one.is_some_and(|one| one.player().is_none())
        }
        If::Masters(who, skill) => {
            let known = world.skill_of(both.who(who), skill).unwrap_or(0);
            known > 0 && stage.random().number(1, 101) < known.into()
        }
        If::Fails => {
            let known = both.known(world);
            stage.random().number(1, 101) > known
        }
        If::TooQuick(race) => {
            let (known, caster) = (both.known(world), both.working.caster);
            let (one, other) = (world.contender(caster), world.contender(both.target));
            let (Some(one), Some(other)) = (one, other) else {
                return true;
            };
            race.is_lost(known, &one, &other, stage.random())
        }
        If::Spared => {
            let (one, other) = (both.working.caster, both.target);
            world.are_grouped(one, other) || world.may_attack(one, other).is_err()
        }
        If::KeepsBalance => {
            let known = world.skill_of(both.working.caster, Skill::Balance);
            stage.random().percent() < i32::from(known.unwrap_or(0)) * 9 / 10
        }
        If::Escaped(who) => {
            let other = world.opponent(both.who(who));
            other.is_some_and(|other| world.room_of(other) != world.room_of(both.who(who)))
        }
        If::HasHands(who) => {
            let one = world.character(both.who(who));
            one.is_some_and(|one| one.has_hands())
        }
        If::LevelIn(who, class, least) => {
            classes_of(world, both.who(who)).levels.of(class) >= least
        }
        If::Drained(who, least) => {
            let one = world.character(both.who(who));
            one.is_none_or(|one| one.energy().mana() < least)
        }
        If::ManaBelowLevel => is_so(
            stage,
            both,
            If::Drained(Who::Actor, both.working.level.into()),
        ),
        If::Faces(who) => world.opponent(both.who(who)) == Some(both.other(who)),
        If::Holds(who) => world.captive(both.who(who)).is_some(),
        If::Held(who) => world.captor(both.who(who)).is_some(),
        If::GetsAway => {
            let Working { caster, spell, .. } = both.working;
            let escape = world.escape(both.target, caster, spell, 0, Immunities::HOLD);
            escape.comes(stage.random())
        }
        If::Attacked => attacker(world, both.working.caster, both.target).is_some(),
        If::Battle => {
            let mut all = people_around(world, both.working.caster);
            all.any(|one| world.opponent(one).is_some())
        }
        If::Stabs(who) => can_stab(world, both.who(who)),
        If::Armed(who) => wields(world, both.who(who)).is_some(),
        If::LosesToTheEnemy(contest) => {
            let enemy = world.opponent(both.working.caster);
            enemy.is_none_or(|enemy| loses(stage, both, enemy, contest))
        }
        If::Infuriated => is_infuriated(stage, both.target),
        If::Worse(who, than) => alignment(world, both.who(who)) < than,
        If::Unhurt(who) => heals::is_unhurt(stage, both.who(who)),
        If::Overawed => {
            let [actor, other] = [both.working.caster, both.target].map(|who| level_of(world, who));
            let above = i32::from(actor) - i32::from(other);
            100 - 5 * above < stage.random().number(1, 101)
        }
        If::NoPlace => !has_place(stage, both.working.caster),
    }
}

fn alignment(world: &World, who: CharacterId) -> i32 {
    let one = world.character(who);
    one.map_or(0, |one| one.traits().alignment)
}

/// Whether the actor is not good enough for this one.
fn loses(stage: &mut impl Magic, both: &Both, whom: CharacterId, contest: Contest) -> bool {
    let world = stage.world();
    let Working { caster, spell, .. } = both.working;
    let (Some(one), other) = (world.contender(caster), world.contender(whom)) else {
        return true;
    };
    let chance = contest.chance(world.chance_of(caster, spell), &one, other.as_ref());
    !chance.comes(stage.random())
}

/// Whether a spell goes on, or something has ended it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Goes {
    On,
    NoFurther,
}

fn go_through(stage: &mut impl Magic, both: &Both, potion: Potion, steps: &[Step]) -> Goes {
    for step in steps {
        if take(stage, both, potion, step) == Goes::NoFurther {
            return Goes::NoFurther;
        }
    }
    Goes::On
}

fn take(stage: &mut impl Magic, both: &Both, potion: Potion, step: &Step) -> Goes {
    let Working { caster, level, .. } = both.working;
    match *step {
        Step::All(steps) => return go_through(stage, both, potion, steps),
        Step::When(what, steps) => {
            if is_so(stage, both, what) {
                return go_through(stage, both, potion, steps);
            }
        }
        Step::Stop(what, steps) => {
            if is_so(stage, both, what) {
                let _: Goes = go_through(stage, both, potion, steps);
                return Goes::NoFurther;
            }
        }
        Step::Either(what, first, second) => {
            let steps = if is_so(stage, both, what) {
                first
            } else {
                second
            };
            return go_through(stage, both, potion, steps);
        }
        Step::Hurts(hurt) => return hurts(stage, both, potion, hurt),
        Step::Releases => {
            crate::skills::charging::release(stage, both.working, both.target, both.all)
        }
        Step::TakesMana { some, nothing } => {
            let steps = match heals::takes_mana(stage, both.working, both.target) {
                true => some,
                false => nothing,
            };
            return go_through(stage, both, potion, steps);
        }
        Step::Bursts(burst) => bursts(stage, both, potion, burst),
        Step::Strikes { by, blow, then } => {
            let struck = stage.strikes(both.who(by), both.other(by), blow);
            if struck.is_ok() && are_there(stage, both) {
                return go_through(stage, both, potion, then);
            }
        }
        Step::Waits(who, rounds) => {
            let pulses = u32::from(rounds) * ROUND;
            stage.world_mut().holds_back(both.who(who), pulses);
        }
        Step::Needs(needs) => {
            if !needs.are_met(stage, caster) {
                return Goes::NoFurther;
            }
        }
        Step::Gift(gift) => give(stage, both, potion, &gift),
        Step::Attacks(who) => turns_on(stage, both.who(who), both.other(who)),
        Step::Shows { hits, then } => {
            stage.shows(caster, both.target, hits.into(), both.working.spell);
            if are_there(stage, both) {
                return go_through(stage, both, potion, then);
            }
        }
        Step::Names(before, after) => {
            if let Some(target) = stage.world().character(both.target) {
                let name = target.about().short_description.as_bytes();
                let text = [before.as_bytes(), name, after.as_bytes()].concat();
                stage.tell(caster, Line::Colored(&text));
            }
        }
        Step::Pays(mana) => {
            let mana = mana.of(both.working.spell.terms());
            stage.world_mut().pay_mana(caster, mana);
        }
        Step::PaysByLevel(outcome) => {
            let cost = match outcome {
                Drawn::Well => i32::from(level),
                Drawn::Badly => i32::from(level) / 2,
            };
            stage.world_mut().pay_mana(caster, cost);
        }
        Step::Disarms { seen, mine, theirs } => {
            let Some(weapon) = falls_from(stage, both.target, Slot::Wielded) else {
                return Goes::On;
            };
            show(stage, seen, caster, false);
            let act = |text| Act::new(text, caster).towards(both.target).with(weapon);
            stage.act(&act(mine), To::Actor);
            stage.act(&act(theirs), To::Other);
            falls_from(stage, both.target, Slot::Loaded);
        }
        Step::Free(who, spell) => {
            if let Some(mut effects) = stage.world_mut().effects_mut(both.who(who)) {
                effects.end_all_of(spell.number() as i16);
            }
        }
        Step::Tell(who, text) => reads(stage, both.who(who), text),
        Step::Print(who, text) => {
            stage.tell(both.who(who), Line::Colored(text.as_bytes()));
        }
        Step::Show(who, text) => show_actor(stage, text, both.who(who)),
        Step::Feels(who, text) => stage.act(&Act::new(text, both.who(who)).felt(), To::Actor),
        Step::Around { of, text, hidden } => show(stage, text, both.who(of), hidden),
        Step::Between {
            by,
            text,
            to,
            hidden,
        } => {
            let act = Act {
                hidden,
                ..Act::new(text, both.who(by)).towards(both.other(by))
            };
            stage.act(&act, to);
        }
        Step::Poison => poison(stage, level, classes_of(stage.world(), caster), both.target),
        Step::Flees => {
            // Nothing comes after it that would be for them.
            let _: Result<Here, Gone> = stage.flees(both.target);
        }
        Step::Calms => stage.world_mut().calms_down(both.target),
        Step::Charms(by) => {
            let charm = match by {
                Skill::Befriend => Some(Charm::ForGood),
                _ => by_magic(stage.world(), both.target, caster, by, 0),
            };
            if let Some(charm) = charm {
                // Nobody comes here who leads the caster.
                let _: Result<(), CannotFollow> = charms(stage, both.target, caster, charm);
            }
        }
        Step::Purify => purify(stage, caster, both.target),
        Step::Paralyses(how) => stage.world_mut().paralyse(caster, both.target, how),
        Step::Drops => {
            stage.world_mut().stun(both.target);
        }
        Step::Sits(who) => {
            let world = stage.world_mut();
            world.goes_down(both.who(who), Down::Sitting);
        }
        Step::FallsAsleep => {
            stage.world_mut().goes_down(both.target, Down::Sleeping);
        }
        Step::Peace => stage.leaves_the_fight(both.target),
        Step::Hates => stage.hates(both.target, caster),
        Step::StrikesBack => stage.strikes_back(both.target, caster),
        Step::Sets(who, flags) => {
            if let Some(mut effects) = stage.world_mut().effects_mut(both.who(who)) {
                effects.set(flags);
            }
        }
        Step::Clears(who, flag) => {
            if let Some(mut effects) = stage.world_mut().effects_mut(both.who(who)) {
                effects.clear(Flags::affected(flag));
            }
        }
        Step::Rests => {
            stage.world_mut().goes_down(caster, Down::Resting);
        }
        Step::Tires(movement) => stage.world_mut().pay_movement(caster, movement),
        Step::TakesOff(slots) => stage.world_mut().take_off(caster, slots),
        Step::Drains(mana) => stage.world_mut().pay_mana(caster, mana),
        Step::Faces(who) => faces(stage, both.who(who), both.other(who)),
        Step::Provokes(who) => provokes(stage, both.who(who), both.other(who)),
        Step::Paces(who, pace) => paces(stage, both.who(who), pace),
        Step::Counts { text, hits } => {
            let points = if hits { both.drawn } else { 0 };
            let act = Act {
                hidden: hits,
                ..Act::new(shown(stage.world(), caster, text.into(), points), caster)
            };
            stage.act(&act.towards(both.target), To::Actor);
        }
        Step::StopsFighting(who) => stop(stage, both.who(who)),
        Step::Holds => {
            // Nobody comes here who could not.
            let _: bool = stage.world_mut().hold(caster);
        }
        Step::LetsGo => stage.world_mut().releases(caster),
        Step::Relieves => relieves(stage, caster, both.target),
        Step::RelievesAll(steps) => relieves_all(stage, caster, |stage, friend| {
            let friend = Both {
                target: friend,
                ..*both
            };
            let _: Goes = go_through(stage, &friend, potion, steps);
        }),
        Step::TellsTheEnemy(text) => {
            if let Some(enemy) = stage.world().opponent(caster) {
                stage.act(&Act::new(text, enemy).towards(both.target), To::Actor);
            }
        }
        Step::Diverts => diverts(stage, caster, both.target),
        Step::Stabs { circles } => stabs(stage, caster, both.target, circles),
        Step::Blesses { some, nothing } => {
            let world = stage.world();
            let target = both.target;
            let level = classes_of(world, caster).levels.of(Class::Paladin);
            let others = people_around(world, caster)
                .filter(|&one| one != caster && world.are_grouped(caster, one))
                .count();
            let rating = heals::blessing(
                level,
                alignment(world, caster),
                caster == target,
                alignment(world, target),
                others,
            );
            if rating == 0 {
                let _ = go_through(stage, both, potion, nothing);
                return Goes::NoFurther;
            }
            heals::bestow(
                stage,
                Working {
                    level,
                    ..both.working
                },
                target,
                rating,
            );
            if are_there(stage, both) {
                let _ = go_through(stage, both, potion, some);
                // update_pos after the messages, even when no spell healed them.
                stage.world_mut().heal(target, 0, i32::MAX);
            }
        }
        Step::Heals { by, times } => {
            let level = classes_of(stage.world(), caster).levels.of(by);
            heals::heal(stage, both.target, i32::from(level) * times);
        }
        Step::Also(spell) => also(stage, both.working, spell, both.target),
        Step::CallsAPhantasm => {
            if company::phantasm(stage, &both.working).is_none() {
                return Goes::NoFurther;
            }
        }
        Step::Becomes(guise) => forms::becomes(stage, &both.working, guise),
    }
    Goes::On
}

/// What they have on there lies in the room now. None if there is nothing.
fn falls_from(stage: &mut impl Magic, who: CharacterId, slot: Slot) -> Option<ItemId> {
    let world = stage.world_mut();
    let (item, room) = (world.worn(who, slot)?, world.room_of(who)?);
    world.put(item, Place::Room(room)).ok()?;
    Some(item)
}

/// Whether neither of the two has died, or has left the game in another way.
fn are_there(stage: &impl Magic, both: &Both) -> bool {
    let world = stage.world();
    [both.working.caster, both.target]
        .into_iter()
        .all(|who| world.character(who).is_some())
}

fn paces(stage: &mut impl Magic, who: CharacterId, pace: Pace) {
    let world = stage.world_mut();
    let Some(is) = world.character(who) else {
        return;
    };
    let (own, level) = (is.traits().attacks, i16::from(is.life().level()));
    let half = (own / 2).max(1);
    let more = match pace {
        Pace::Twice => own.max(1).saturating_add(level / 12),
        Pace::More => half,
        Pace::Fewer => world.takes_blows(who).saturating_sub(half).max(0),
    };
    world.gains_blows(who, more);
}

fn drawn_for_a_shield(stage: &mut impl Magic, by: CharacterId, who: CharacterId) -> Option<i32> {
    let world = stage.world();
    let shield = world.weight(world.worn(by, Slot::Shield)?);
    let [one, other] = [by, who].map(|one| world.numbers_of(one).map(|has| has.weight));
    let sides = shield.wrapping_add(one?.wrapping_sub(other?).max(1));
    let dice = i32::from(world.character(by)?.life().level()) / 2;
    Some(stage.random().dice(dice, sides))
}

/// How much it does to whoever is struck, and with what. None if whoever strikes is gone, or if it hangs on
/// the one who is struck and there is not one alone.
fn points(
    stage: &mut impl Magic,
    both: &Both,
    by: CharacterId,
    who: Option<CharacterId>,
    points: Points,
) -> Option<(i32, Means)> {
    let with = Means::Skill(both.working.spell);
    Some(match points {
        Points::Nothing => (0, with),
        Points::Drawn => (both.drawn, with),
        Points::Shield => (drawn_for_a_shield(stage, by, who?)?, with),
        Points::Dice(dice) => (dice.draw(stage, both.working.caster), with),
        Points::OfFaith(dice) => {
            let points = dice.draw(stage, both.working.caster);
            let world = stage.world();
            let good = f64::from(alignment(world, both.working.caster));
            let bad = -f64::from(alignment(world, both.target));
            let [good, bad] = [good, bad].map(|thousandths| 4f64.powf(thousandths / 1000.0) / 2.0);
            ((f64::from(points) * good * bad) as i32, with)
        }
        Points::Weapon { times } => {
            let (points, strike) = sure(stage, by)?;
            (points.wrapping_mul(times), Means::Strike(strike))
        }
        Points::Whirl { hits } => {
            let (weapon, strike) = wields(stage.world(), by)?;
            let points = match hits {
                true => whirls(stage, by, weapon)?,
                false => 0,
            };
            (points, Means::Strike(strike))
        }
    })
}

/// The actor hurts all around. What it does is drawn once, and is the same for each who does not save
/// themselves.
fn bursts<S: Magic>(stage: &mut S, both: &Both, potion: Potion, burst: &Burst) {
    let caster = both.working.caster;
    let Some((points, with)) = points(stage, both, caster, None, burst.points) else {
        return;
    };
    let mut levels = 0;
    for_all_around(stage, caster, burst.near, |stage: &mut S, who| {
        let _: Goes = go_through(stage, both, potion, burst.each);
        let is_saved = { burst.save }.is_some_and(|by| saves(stage, who, by.against, by.bonus));
        let points = if is_saved { points / 2 } else { points };
        levels += i32::from(level_of(stage.world(), who));
        let _: Fate = stage.hurt(caster, who, points, with);
    });
    if let Some(text) = burst.recoils.filter(|_| levels > 0)
        && stage.world().character(caster).is_some()
    {
        stage.tell(caster, text);
        let level = i32::from(level_of(stage.world(), caster)).max(1);
        stage.hurts_oneself(caster, levels * 50 / level, with);
    }
}

fn hurts(stage: &mut impl Magic, both: &Both, potion: Potion, hurt: &Hurt) -> Goes {
    let (by, who) = (both.who(hurt.by), both.other(hurt.by));
    let drawn = points(stage, both, by, Some(who), hurt.points);
    let meanwhile = Both {
        drawn: drawn.map_or(0, |(points, _)| points),
        ..*both
    };
    if go_through(stage, &meanwhile, potion, hurt.meanwhile) == Goes::NoFurther {
        return Goes::NoFurther;
    }
    let Some((mut points, with)) = drawn else {
        return Goes::On;
    };
    if hurt.misses.is_some_and(|misses| is_so(stage, both, misses)) {
        points = 0;
    }
    if let Some(save) = hurt.save {
        if saves(stage, who, save.against, save.bonus) {
            points /= 2;
        } else if points != 0 && go_through(stage, both, potion, hurt.unsaved) == Goes::NoFurther {
            return Goes::NoFurther;
        }
    }
    // Whoever dies in the arena is still in the world, and yet nothing follows for them.
    let fate = stage.hurt(by, who, points, with);
    match fate == Fate::Lives && are_there(stage, both) {
        true => go_through(stage, both, potion, hurt.then),
        false => Goes::On,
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
        By::Class { pure, .. } if classes_of(stage.world(), caster).is_pure() => pure(both.level),
        By::Class { others, .. } => others(both.level),
        By::ActorLevel(by) => by(level_of(stage.world(), caster).into()),
        By::Fighter { fighters, others } => {
            let set = classes_of(stage.world(), to).set;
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
        on: gift.on.number(),
        by: by.into(),
        flags: gift.flags,
    };
    let of = gift.of.unwrap_or(spell);
    let joining = (!gift.is_another).then(Joining::default);
    begin(
        stage,
        to,
        lasting(of, change, hours, (gift.mana, gift.form), both.working),
        joining,
    );
}

/// It lasts for some hours, or for as long as the caster has the mana. If both are given it is by
/// mana when somebody cast it, and otherwise by hours, whoever used the item.
///
/// Where the hours come to 0, as in a weak potion, the mana of whoever drank it keeps it up.
fn lasting(
    of: Skill,
    change: Change,
    hours: i32,
    (mana, form): (i32, Form),
    working: Working,
) -> Effect {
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
            cost => Lasts::Mana { cost, form },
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
        let is_own = caster == target && classes_of(stage.world(), caster).is_pure();
        let (own, others) = ward.mana;
        (On::Immune, if is_own { own } else { others })
    } else {
        (On::Resistant, 10)
    };
    let change = Change {
        on: on.number(),
        by: ward.against.0.into(),
        flags: 0,
    };
    let effect = lasting(spell, change, 3, (mana, Form::Unchanged), working);
    begin(stage, target, effect, Some(Joining::default()));
    reads(stage, target, ward.own);
    show(stage, ward.others, target, true);
}
