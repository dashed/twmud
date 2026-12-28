//! Who may use a skill and what they pay for one attempt. See `can_do`, `set_target` and
//! `charge_mana` in skills.c.
//!
//! A player asks with a [`Call`]. A monster can enter through `decides`. A draw consumes the
//! [`Able`] it was given. The caller can still stop before drawing, and the skill chooses the
//! terms of the trial. See B9 in ASSURANCE.md for what each caller does itself.
//!
//! | | From here on | Or it ends here |
//! |---|---|---|
//! | [`Call`] | they may use the command, in the position that they are in | [refused](crate::commands::Refusal) |
//! | [`Able`] | they may try, normally with the base price in mana | [refused](Refusal) without a charge |
//! | [`Drawn`] | the trial charged its price and applied any wait for that outcome | |
//!
//! ```
//! use game::skills::{Able, Drawn, Trial, UserScene};
//! fn once<S: UserScene>(able: Able<'_>, scene: &mut S, trial: &Trial) -> Drawn {
//!     able.draw(scene, trial)
//! }
//! ```
//! Nobody draws twice for one command,
//! ```compile_fail,E0382
//! use game::skills::{Able, Drawn, Trial, UserScene};
//! fn twice<S: UserScene>(able: Able<'_>, scene: &mut S, trial: &Trial) -> [Drawn; 2] {
//!     [able.draw(scene, trial), able.draw(scene, trial)]
//! }
//! ```
//! keeps what they were allowed for another time,
//! ```compile_fail,E0599
//! use game::skills::Able;
//! fn again(able: Able<'_>) -> [Able<'_>; 2] {
//!     [able.clone(), able]
//! }
//! ```
//! asks twice for one command,
//! ```compile_fail,E0382
//! use game::commands::Call;
//! use game::skills::{Able, UserScene, ask};
//! fn twice<'a, S: UserScene>(call: Call<'a>, scene: &mut S) -> [Option<Able<'a>>; 2] {
//!     [ask(scene, call), ask(scene, call)]
//! }
//! ```
//! or draws without having asked.
//! ```compile_fail,E0451
//! use game::skills::{Able, Skill};
//! let skill = Skill::Levitate;
//! let able = Able { skill, terms: skill.terms(), argument: b"" };
//! ```

use super::chance::{Known, Learning};
use super::table::{Skill, Targets, Terms};
use crate::class::Classes;
use crate::commands::{Call, first_that_counts};
use crate::pulse::ROUND;
use crate::random::{Chances, Random};
use crate::spells::target::{self, Around, NoTarget, Target};
use crate::telling::{Connections, Line, Stage, Telling};
use crate::world::live::CharacterId;

#[cfg(kani)]
mod proofs;

/// What of somebody counts when they want to use a skill.
#[derive(Clone, Copy, Debug)]
pub struct User {
    /// A player or a monster.
    pub is_charmed: bool,
    /// Somebody else is in them: a god, who can do it in spite of the charm.
    pub is_a_gods: bool,
    /// The body is that of a monster. It needs no level, and neither does a player in its shape. It
    /// knows what its special procedure has given it, or what it began to know in a fight, and a
    /// player what they have learned themselves.
    pub is_a_monsters: bool,
    pub classes: Classes,
    pub mana: i32,
    /// Whether the room is a peaceful one.
    pub in_peace: bool,
}

/// What the game around it does for whoever uses a skill or casts a spell.
pub trait Scene: Connections + Around + Chances + crate::actions::FileLog {
    /// The one who uses it, as they are now.
    fn user(&self) -> User;

    /// How well they know a skill or a spell.
    fn known(&self, skill: Skill) -> Known;

    /// They get no other command for so many pulses:
    /// [`World::holds_back`](crate::world::live::World::holds_back).
    fn waits(&mut self, pulses: u32);

    fn takes_mana(&mut self, mana: i32);
}

/// Why somebody cannot use a skill now. They read [why](Refusal::text), and may try again at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Charmed,
    /// They have never learned it.
    Untrained,
    /// They have learned it, and have the level for it no more, in any class.
    Lost,
    InPeace,
    NoMana,
}

impl Refusal {
    pub fn text(self) -> Line<'static> {
        match self {
            Refusal::Charmed => Line::Plain(b"You are CHARMED.\n\r"),
            Refusal::Untrained => Line::Colored(b"$CcYou lack the training to do it.$CN\n\r"),
            Refusal::Lost => Line::Colored(b"$CcYou've lost the ability to do this skill.$CN\n\r"),
            Refusal::InPeace => {
                Line::Colored(b"$CwIt is too peaceful here for such an action.$CN\n\r")
            }
            Refusal::NoMana => {
                Line::Colored(b"$CcYou don't have the mental strength to do it.\n\r$CN")
            }
        }
    }
}

impl User {
    /// The first reason that there is, if any, not to let them use a skill that they know so well.
    fn may_use(&self, terms: &Terms, known: Known) -> Result<(), Refusal> {
        if self.is_charmed && !self.is_a_gods {
            Err(Refusal::Charmed)
        } else if known.0 == 0 {
            Err(Refusal::Untrained)
        } else if !self.is_a_monsters && !self.classes.levels.reach(&terms.levels) {
            Err(Refusal::Lost)
        } else if terms.targets.has(Targets::VIOLENT) && self.in_peace {
            Err(Refusal::InPeace)
        } else if self.mana < i32::from(terms.mana) {
            Err(Refusal::NoMana)
        } else {
            Ok(())
        }
    }
}

/// How a skill is tried and what that costs. Every skill has to say all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Trial {
    pub draw: Draw,
    pub well: Cost,
    pub badly: Cost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Draw {
    /// As often in 101 times as they know it in percent.
    Known,
    /// The same of a hundred times, so that it can go well always.
    KnownOfAHundred,
    /// Once less than [`Draw::Known`].
    OnceLess,
    /// Once less, but it always goes well for those with a single class.
    KnownOrPure,
    /// It never does here: whatever comes of it draws for itself.
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Cost {
    pub mana: Mana,
    /// For how many rounds of a fight there is no other command.
    pub rounds: u8,
}

/// Of the mana that the skill takes, which they need to have in any case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Mana {
    /// They need not have more than all of it for that.
    Twice,
    All,
    Half,
    Nothing,
}

impl Mana {
    pub fn of(self, terms: &Terms) -> i32 {
        let all = i32::from(terms.mana);
        match self {
            Mana::Twice => all * 2,
            Mana::All => all,
            Mana::Half => all / 2,
            Mana::Nothing => 0,
        }
    }
}

/// Somebody may use a skill now. Only [`ask`] makes one, for the command that they typed, and
/// `decides` for a monster. Only the draw uses it up.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever may try has not tried yet"]
pub struct Able<'a> {
    skill: Skill,
    /// By these they were asked, and by these they pay.
    terms: &'a Terms,
    /// What they typed behind the command.
    argument: &'a [u8],
}

/// How it went. By the time the skill returns, it is paid for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "a skill that goes badly does something else"]
pub enum Drawn {
    Well,
    Badly,
}

/// Whether they may use the skill that this command is for. They read any refusal, even an immortal
/// who may still steal. A command for no skill does nothing here.
pub fn ask<'a, S: Scene>(scene: &mut S, call: Call<'a>) -> Option<Able<'a>> {
    let skill = Skill::of(call.command())?;
    let argument = call.argument();
    decides(scene, skill, argument).or_else(|| {
        // Only do_steal lets an immortal go on after reading a refusal.
        if skill != Skill::Steal {
            return None;
        }
        let world = scene.world();
        let who = scene.myself();
        crate::sight::is_immortal(world.character(who)?, &world.rank(who)).then_some(Able {
            skill,
            terms: skill.terms(),
            argument,
        })
    })
}

/// The same for a monster that uses a skill because its special procedure has it so. It types no
/// command, so nobody asks in which position it is.
pub(crate) fn decides<'a, S: Scene>(
    scene: &mut S,
    skill: Skill,
    argument: &'a [u8],
) -> Option<Able<'a>> {
    decides_by(scene, skill, skill.terms(), argument)
}

fn decides_by<'a, S: Scene>(
    scene: &mut S,
    skill: Skill,
    terms: &'a Terms,
    argument: &'a [u8],
) -> Option<Able<'a>> {
    scene.file_log(crate::actions::Action::Tried(scene.myself(), skill));
    match scene.user().may_use(terms, scene.known(skill)) {
        Ok(()) => Some(Able {
            skill,
            terms,
            argument,
        }),
        Err(refusal) => {
            scene.tell(scene.myself(), refusal.text());
            None
        }
    }
}

/// It has gone badly, and that has taught them something: `LearnFromMistake` in utility.c.
pub(crate) fn learns_by_mistake(stage: &mut impl Stage, who: CharacterId, skill: Skill) {
    let learned = stage.world().learned_of(who, skill);
    let Learning::Improved(now) = learned.after_a_mistake(stage.random()) else {
        return;
    };
    stage.tell(who, "You learn from your mistake.\n\r");
    stage.world_mut().teach(who, skill, now);
    if now >= Known::BY_MISTAKES {
        stage.tell(who, "You are now learned in this skill!\n\r");
    }
}

impl<'a> Able<'a> {
    pub fn skill(&self) -> Skill {
        self.skill
    }

    /// What they typed behind the command.
    pub fn argument(&self) -> &'a [u8] {
        self.argument
    }

    /// The first thing they mean. What follows names the person.
    pub(super) fn take_word(&mut self) -> Vec<u8> {
        let (word, rest) = first_that_counts(self.argument);
        self.argument = rest;
        word
    }

    /// The one in this room whom they mean by what they typed, if the table says of this skill whom it is
    /// for. It is their own, but for a skill that asks as another one does. If there is none, they read
    /// why.
    pub fn target<S: Scene>(&self, scene: &mut S, by: Skill) -> Option<CharacterId> {
        let me = scene.myself();
        let (name, _) = first_that_counts(self.argument);
        let name = Some(name.as_slice()).filter(|name| !name.is_empty());
        let why = match target::find(by.terms().targets, name, scene) {
            Ok(Target::Character(who)) => {
                let world = scene.world();
                if world.room_of(who) == world.room_of(me) {
                    return Some(who);
                }
                Line::Colored(b"$CrYour victim is no longer here.$CN\n\r")
            }
            // The skill is for no person. No entry in the table of feats is like that.
            Ok(_) => Line::Plain(NoTarget::Who.text().as_bytes()),
            Err(why) => Line::Plain(why.text().as_bytes()),
        };
        scene.tell(me, why);
        None
    }

    /// Keep a single word for the usual choice of target, and return what follows it.
    pub(super) fn take_rest(&mut self) -> &'a [u8] {
        let (word, rest) = crate::commands::halves(self.argument);
        self.argument = word;
        rest
    }

    /// Whether it goes well. They pay for it either way, and wait.
    pub fn draw<S: Scene>(self, scene: &mut S, trial: &Trial) -> Drawn {
        self.before_cost(scene, trial, |_, drawn| drawn)
    }

    /// A throw or a shot reaches its mark before the round of waiting begins. Even when
    /// the item drops at their feet the cost comes due.
    pub(super) fn before_cost<S: Scene, T>(
        self,
        scene: &mut S,
        trial: &Trial,
        act: impl FnOnce(&mut S, Drawn) -> T,
    ) -> T {
        let drawn = self.number(scene, trial.draw);
        let done = act(scene, drawn);
        self.pay(scene, trial, drawn);
        done
    }

    /// The same for a skill that draws before it asks what keeps them from it, and asks only if the
    /// draw went well. It may still go badly then, or cost nothing: None.
    pub fn draw_first<S: Scene>(
        self,
        scene: &mut S,
        trial: &Trial,
        asks: impl FnOnce(&mut S) -> Option<Drawn>,
    ) -> Option<Drawn> {
        let drawn = match self.number(scene, trial.draw) {
            Drawn::Well => asks(scene)?,
            Drawn::Badly => Drawn::Badly,
        };
        self.pay(scene, trial, drawn);
        Some(drawn)
    }

    /// `do_brew` takes half the cost before a mishap and the full cost afterwards.
    /// A god rolls too but cannot spoil the brew.
    pub(super) fn pay_for_brew<S: Scene>(
        self,
        scene: &mut S,
        is_god: bool,
        wait: u32,
        mishap: impl FnOnce(&mut S),
    ) {
        if self.number(scene, Draw::Known) == Drawn::Badly && !is_god {
            scene.takes_mana(Mana::Half.of(self.terms));
            mishap(scene);
            scene.waits(wait);
        }
        scene.takes_mana(Mana::All.of(self.terms));
    }

    fn number<S: Scene>(&self, scene: &mut S, draw: Draw) -> Drawn {
        let known = i32::from(scene.known(self.skill).0);
        let is_pure = scene.user().classes.is_pure();
        let mut number = |most| scene.random().number(1, most);
        let goes_well = match draw {
            Draw::Known => number(101) <= known,
            Draw::KnownOfAHundred => number(100) <= known,
            Draw::OnceLess => number(101) < known,
            Draw::KnownOrPure => number(101) < known || is_pure,
            Draw::Nothing => true,
        };
        match goes_well {
            true => Drawn::Well,
            false => Drawn::Badly,
        }
    }

    fn pay<S: Scene>(self, scene: &mut S, trial: &Trial, drawn: Drawn) {
        let cost = match drawn {
            Drawn::Well => trial.well,
            Drawn::Badly => trial.badly,
        };
        scene.takes_mana(cost.mana.of(self.terms));
        if cost.rounds > 0 {
            scene.waits(u32::from(cost.rounds) * ROUND);
        }
    }
}
