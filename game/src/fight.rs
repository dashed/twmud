//! A fight: who strikes whom, whether it hits, how much it hurts, and what everybody reads of it.
//! `fight.c`.
//!
//! Who fights whom is the [`World`]'s, and so is who dies: [`World::hurt`]. The numbers of a blow are
//! in [`rules::blows`]. Here is the order in which all of it happens, and in which random numbers are
//! drawn for it.
//!
//! Whatever hurts somebody comes through [`damage`]: a blow, a spell, a skill, poison or a trap. It
//! tells everybody, lets them fight each other from then on, and sees to it if it was the end of
//! somebody. So whoever asks for it only needs to know the [`Fate`] of who was struck.
//!
//! TODO(#20): who holds whom (`bind`) is not here yet, and [`Scene`] sees to the dead.

use crate::effects::cuts::Disguise;
use crate::random::Random;
use crate::skills::Skill;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::live::{CharacterId, Death, ItemId};
use crate::world::template::Blow as Text;
use rules::position::Position;

mod blow;
mod damage;
mod means;
mod shields;
mod words;

pub use blow::{Blow, dodges, strike};
pub use damage::{damage, shot};
pub use means::{Breath, Means, Strike, backstabs, damage_of_strength};

/// What has become of somebody who was struck.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "nothing more can be done to somebody who has died"]
pub enum Fate {
    Lives,
    /// They have died, or have left the game in another way. Whoever died in the arena is still in the
    /// world, and this blow is over for them, too.
    Died,
}

/// The most that somebody can have of each: `hit_limit`, `mana_limit` and `move_limit` in limits.c.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Most {
    pub hit_points: i32,
    pub mana: i16,
    pub movement: i16,
}

/// What somebody has chosen, or whoever is in the shape of this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Choices {
    /// They read how much each blow does: `PLR_SHOW_DAM`.
    pub reads_numbers: bool,
    /// They flee when they are weak: `PLR_WIMPY`.
    pub is_wimpy: bool,
    /// At so many hit points they are weak: `GET_WIMPY`. 0 leaves it to the game.
    pub weak_at: i32,
}

/// What a fight asks of the rest of the game. Each belongs to the part that is named.
pub trait Scene: Stage {
    fn random(&mut self) -> &mut impl Random;
    /// What is read of spells and skills: [`Deeds`](crate::world::template::Deeds).
    fn texts(&self) -> &[Text];
    fn most(&self, who: CharacterId) -> Most;
    fn choices(&self, who: CharacterId) -> Choices;
    /// How somebody strikes who holds no weapon, if a skill has changed that: `attack_type`.
    fn bare_hands(&self, who: CharacterId) -> Option<Strike>;
    /// Two who are in the same team in a game do not hurt each other: `ctf_team`.
    fn are_in_one_team(&self, one: CharacterId, other: CharacterId) -> bool;

    // Going and riding.

    /// Whether a rider stays up, who is that much better or worse at it now: `RideCheck`.
    fn stays_mounted(&mut self, rider: CharacterId, by: i32) -> bool;
    /// They get no other command for so many pulses: `WAIT_STATE`.
    fn waits(&mut self, who: CharacterId, pulses: i32);
    /// `do_flee`. They may leave the game on the way, or whoever they fight.
    fn flees(&mut self, who: CharacterId);
    /// Somebody has come somewhere, and sees what is there: `do_look`.
    fn looks(&mut self, who: CharacterId);
    /// They go their own way from now on: `stop_follower`.
    fn stops_following(&mut self, who: CharacterId);

    // Items and spells.

    /// What somebody has on may suffer as they do: `DamageStuff`.
    fn wears(&mut self, who: CharacterId, with: Means, damage: i32);
    /// Something breaks that somebody has on, and only scraps are left: `unequip_char` and
    /// `MakeScrap`.
    fn breaks(&mut self, who: CharacterId, item: ItemId);
    /// `poison_effect`: poison as strong as this level makes it.
    fn poisons(&mut self, level: u8, by: CharacterId, who: CharacterId);
    /// A spell goes off that is in a weapon. It may be the end of either.
    fn lets_out(&mut self, spell: Skill, by: CharacterId, on: CharacterId);

    // The dead.

    /// Somebody has died of it. TODO(#20): this becomes a part of the fight.
    fn dies(&mut self, death: Death, by: CharacterId, with: Means);
}

/// Somebody begins to fight somebody: `set_fighting`. Neither of them hides any more, also when
/// nothing else comes of it because they fight already.
pub fn begin(scene: &mut impl Scene, who: CharacterId, whom: CharacterId) {
    let world = scene.world();
    if world.character(who).is_none() || world.character(whom).is_none() {
        return;
    }
    for disguise in Disguise::ALL {
        for one in [who, whom] {
            let effects = scene.world_mut().effects_mut(one);
            if effects.is_some_and(|mut effects| effects.throw_off(disguise)) {
                let (mine, theirs) = disguise.texts();
                scene.tell(one, mine);
                scene.act(&Act::new(theirs, one).hidden(), To::Room);
            }
        }
    }
    if scene.world().opponent(who).is_some() {
        let mut text = b"Fighting ".to_vec();
        text.extend(scene.world().name_of(who).unwrap_or_default());
        text.extend(b" set to fighting another.");
        return scene.log(&text);
    }
    let world = scene.world_mut();
    if world.start_fight(who, whom).is_err() {
        return;
    }
    if let Some(mut effects) = world.effects_mut(who) {
        effects.wake_up();
    }
    let is_player = |one| world.character(one).is_some_and(|is| is.is_player());
    if is_player(who) || world.leader(who).is_some_and(is_player) {
        world.accuse(who, whom);
    }
}

/// Somebody stops fighting: `stop_fighting`. Whoever is berserk comes to their senses, and whoever
/// sits or sleeps gets up, also when they fight nobody. When somebody leaves the game, this is for
/// each of their [`attackers`](crate::world::live::Left::attackers).
pub fn stop(scene: &mut impl Scene, who: CharacterId) {
    let world = scene.world_mut();
    let calms = world.effects_mut(who);
    let was_berserk = calms.is_some_and(|mut effects| effects.calm_down());
    let position = world.character(who).map(|is| is.life().position());
    let is_up = position.is_some_and(|now| now.number() > Position::Incapacitated as i8);
    if was_berserk && is_up {
        scene.tell(who, "You come to your senses.\n\r");
        scene.act(&Act::new("$n comes to $s senses.\n\r", who), To::Room);
    }
    let world = scene.world_mut();
    if world.stop_fight(who).is_none() {
        world.get_up(who);
    }
}

/// A rider falls off: `FallOffMount`, and `Dismount` in act.other.c.
fn falls(scene: &mut impl Scene, rider: CharacterId) {
    let Some(mount) = scene.world().mount(rider) else {
        return;
    };
    let act = |text| Act::new(text, rider).towards(mount);
    scene.act(&act("$n loses control and falls off of $N"), To::Room);
    scene.act(&act("$n loses control and falls off of you"), To::Other);
    scene.act(&act("You lose control and fall off of $N"), To::Actor);
    let world = scene.world_mut();
    world.dismount(rider, Position::Sitting);
}

/// A text for whoever strikes, with the number behind it if they want to know: `show_dam_check`.
fn shown(scene: &impl Scene, striker: CharacterId, text: Phrase, damage: i32) -> Phrase {
    if !scene.choices(striker).reads_numbers {
        return text;
    }
    let number = damage.to_string();
    if !scene.sees_colors(striker) {
        return text.then(" -=").words(number.as_bytes()).then("=-");
    }
    let color = match damage {
        1001.. => " \x1b[36m-=\x1b[0m\x1b[31m",
        400.. => " \x1b[36m-=\x1b[0m\x1b[35m",
        _ => " \x1b[36m-=\x1b[0m\x1b[37m",
    };
    let text = text.then(color).words(number.as_bytes());
    text.then("\x1b[0m\x1b[36m=-\x1b[0m")
}
