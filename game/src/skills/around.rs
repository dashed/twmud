//! The skills that strike everybody around who may be hurt: `flail`, `brainstorm` and `explode`.

use super::contest::Ability;
use super::table::Skill;
use super::user::Played;
use super::using::{Cost, Draw, Drawn, Mana, Trial, ask};
use crate::commands::Call;
use crate::fight::{self, Means, Power, Strike};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::slot::Slot;
use crate::spells::harm::{Near, how_near, may_hurt};
use crate::spells::saving::Saving;
use crate::spells::working::{Magic, saves};
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::live::CharacterId;

/// What is seen of it.
struct Burst {
    /// By whoever does it, and by the others, before anybody is hurt.
    begins: [&'static str; 2],
    /// The same for each who is hurt.
    each: Option<[&'static str; 2]>,
    /// By all in the other rooms of the zone.
    near: &'static str,
    /// Whoever saves themselves is hurt half as much.
    can_save: bool,
}

/// They get no other command for so long.
const WAITS: u32 = 2 * ROUND;

const FREE: Cost = Cost {
    mana: Mana::Nothing,
    rounds: 0,
};

const TRIAL: Trial = Trial {
    draw: Draw::Known,
    well: FREE,
    badly: FREE,
};

impl Burst {
    fn begins(&self, stage: &mut impl Magic, me: CharacterId) {
        shows(stage, me, self.begins);
    }

    /// Everybody is hurt so much. Says how many levels they had together.
    fn strikes(&self, stage: &mut impl Magic, me: CharacterId, points: i32, with: Means) -> i32 {
        let mut levels = 0;
        let all: Vec<_> = stage.world().characters().map(|(who, _)| who).collect();
        for who in all {
            match how_near(stage.world(), me, who) {
                Some(Near::Here) if may_hurt(stage, me, who) => {
                    if let Some(texts) = self.each {
                        let [own, others] = texts;
                        shown(stage, me, others, To::Room);
                        shown(stage, me, own, To::Actor);
                    }
                    let points = match self.can_save && saves(stage, who, Saving::Spell, 0) {
                        true => points / 2,
                        false => points,
                    };
                    let is = stage.world().character(who);
                    levels += is.map_or(0, |is| i32::from(is.life().level()));
                    stage.hurt(me, who, points, with);
                }
                Some(Near::Here) | None => (),
                Some(Near::InTheZone) => stage.act(&Act::new(self.near, who), To::Actor),
            }
        }
        levels
    }
}

fn shown(stage: &mut impl Magic, me: CharacterId, text: &'static str, to: To) {
    stage.act(&Act::new(text, me).hidden(), to);
}

fn shows(stage: &mut impl Magic, me: CharacterId, [own, others]: [&'static str; 2]) {
    shown(stage, me, own, To::Actor);
    shown(stage, me, others, To::Room);
}

const FLAIL: Burst = Burst {
    begins: [
        "You stretch out your arms, your weapon fully extended and start swinging in a circle!",
        "$n stretches out $s arms and start swinging around like a madman!",
    ],
    each: Some([
        "Everyone around you gasp in pain from your insane flail!",
        "$n whirls around in a circle, hitting everyone with $s weapon!",
    ]),
    near: "Your a bit dizzy now.",
    can_save: false,
};

/// Somebody whirls around with what they wield: `do_flail`.
pub fn flail<S: Played>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let world = stage.world();
    let Some(held) = world.worn(me, Slot::Wielded) else {
        let text = "You swing around with your fingers extended...tickle, tickle\n\r";
        return stage.tell(me, text);
    };
    let weapon = world.item(held);
    let weapon = weapon.filter(|held| held.kind == ItemKind::Weapon.into());
    let Some(strike) = weapon.map(|weapon| Strike::of_weapon(weapon.values[3])) else {
        let text = "You must have a proper weapon equipped to flail.\n\r";
        return stage.tell(me, text);
    };
    let points = match able.draw(stage, &TRIAL) {
        Drawn::Badly => 0,
        Drawn::Well => {
            let world = stage.world();
            let power = Power::of(world, me, Some(held));
            let wisdom = world.contender(me).map(|me| Ability::Wisdom.of(&me));
            let drawn = power.zip(wisdom);
            drawn.map_or(0, |(power, wisdom)| power.flails(wisdom, stage.random()))
        }
    };
    FLAIL.begins(stage, me);
    stage.world_mut().pay_movement(me, 40);
    FLAIL.strikes(stage, me, points, Means::Strike(strike));
    stage.world_mut().holds_back(me, WAITS);
}

const BRAINSTORM: Burst = Burst {
    begins: [
        "You close your eyes and muster a blast of enormous psychic energy...",
        "$n closes $s eyes and musters a blast of enormous psychic energy...",
    ],
    each: None,
    near: "Your head throbs painfully for a moment.",
    can_save: true,
};

/// `do_brainstorm`
pub fn brainstorm<S: Played>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let all = Cost {
        mana: Mana::All,
        ..FREE
    };
    let trial = Trial {
        well: all,
        badly: all,
        ..TRIAL
    };
    let points = match able.draw(stage, &trial) {
        Drawn::Badly => 0,
        Drawn::Well => {
            let level = level_of(stage, me);
            stage.random().dice(level, 9)
        }
    };
    BRAINSTORM.begins(stage, me);
    BRAINSTORM.strikes(stage, me, points, Means::Skill(Skill::Brainstorm));
    stage.world_mut().holds_back(me, WAITS);
}

const EXPLODE: Burst = Burst {
    begins: [
        "You get an evil look in your eyes, as shards of your body fly around the room.",
        "$n sends pieces of $s body flying in every direction!",
    ],
    each: Some([
        "Shards of your flesh fly around the room!",
        "Pieces of $n's body fly around the room!",
    ]),
    near: "You hear the sound of exploding flesh nearby.",
    can_save: false,
};

/// Whoever explodes is hurt as well, the more the more they have hurt, and may die of it:
/// `do_explode`. It costs as much mana as [`brainstorm`], though the table of the skills asks for less.
pub fn explode<S: Played + fight::Scene>(stage: &mut S, call: Call<'_>) {
    let me = stage.player();
    let Some(able) = ask(stage, call) else { return };
    let level = level_of(stage, me);
    let points = match able.draw(stage, &TRIAL) {
        Drawn::Badly => 0,
        Drawn::Well => stage.random().dice(level, 3).max(1),
    };
    EXPLODE.begins(stage, me);
    let world = stage.world_mut();
    world.pay_mana(me, Skill::Brainstorm.terms().mana.into());
    world.pay_movement(me, if points == 0 { 10 } else { 20 });
    let with = Means::Skill(Skill::Explode);
    let levels = EXPLODE.strikes(stage, me, points, with);
    if stage.world().character(me).is_none() {
        return;
    }
    if levels > 0 {
        let own = levels.saturating_mul(50) / level_of(stage, me).max(1);
        let text = "\n\rYou are hurt from the effort of exploding yourself.\n\r";
        stage.tell(me, text);
        fight::hurts_oneself(stage, me, own, with);
    }
    stage.world_mut().holds_back(me, WAITS);
}

fn level_of(stage: &impl Magic, who: CharacterId) -> i32 {
    let is = stage.world().character(who);
    is.map_or(0, |is| is.life().level().into())
}
