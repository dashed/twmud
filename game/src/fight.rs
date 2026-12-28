//! A fight: who strikes whom, whether it hits, how much it hurts, and what everybody reads of it.
//! `fight.c`.
//!
//! Who fights whom is the [`World`]'s, and so is who dies: [`World::hurt`]. The numbers of a blow are
//! in [`rules::blows`]. Here is the order in which all of it happens, and in which random numbers are
//! drawn for it.
//!
//! Whatever one does to hurt another comes through [`damage`]: a blow, a spell, a skill or poison.
//! It tells everybody, lets them fight each other from then on, and sees to it if it was the end of
//! somebody. So whoever asks for it only needs to know the [`Fate`] of who was struck.
//! A trap has no attacker and shares only the protection against harm ([`crate::spells::traps`]).
//!
//! What a killing brings to the killer is in `killed`, and what becomes of the dead in `death`.

use crate::channels::log::{Entry, Gods, Subject, logs};
use crate::effects::cuts::Disguise;
use crate::find::unseen::real_names;
use crate::spells::{LetsOut, together};
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::code::Coded;
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, EndsWithThem, Gone, Here, ItemId, RoomId, Settled, World};
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::Blow as Text;
use rules::position::Position;

mod afar;
pub(crate) mod aims;
pub mod attacks;
mod behind;
mod blow;
mod consider;
mod damage;
mod death;
mod killed;
mod means;
mod pieces;
mod poison;
mod round;
mod shields;
mod whom;
mod words;

pub use crate::carrying::Loot;
pub use afar::{Mark, Marksman, Missile, finds};
pub use behind::{Stab, infuriates};
pub use blow::{Blow, Power, dodges, hits, sight_of, strike, sure};
pub(crate) use blow::{whirls, wields};
pub use consider::consider;
pub use damage::{Cursed, FeelsAura, damage, hurts_oneself, shot, shows, strikes_back};
pub(crate) use damage::{from_trap, name_of, runs_when_hurt};
pub use death::{Dying, cries, dies, dies_in_a_trap, is_slain};
pub(crate) use death::{HEAD, OF_A_PLAYER, extract_with_remains, is_open, leaves_in_their_body};
pub use killed::{Killing, Moment};
pub use means::{Breath, Means, Strike, backstabs, damage_of_strength};
pub use poison::poison;
pub use round::{Besides, round};
pub use whom::{attacker, hated};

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

/// Somebody runs away. TODO(#20): this becomes a function on the way that `game::movement` has.
pub trait Flees: Stage {
    /// `do_flee`. They may leave the game on the way, or whoever they fight.
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone>;
}

/// An ordinary death without a killing blow. After the last words
/// the world settles it just as it would any other death.
pub trait WithoutKiller: Stage {
    fn dies(&mut self, death: Settled);
}

impl<S: Dying> WithoutKiller for S {
    fn dies(&mut self, death: Settled) {
        dies(self, death);
    }
}

/// Whatever begins a fight without being in one asks for a blow here. The game has this from its
/// [`Scene`], and a test of who strikes whom needs no fight.
pub trait Strikes: Stage {
    /// `who` strikes `whom`, and they fight from then on: `hit`. Whether `who` is still there.
    fn strikes(&mut self, who: CharacterId, whom: CharacterId, blow: Blow) -> Result<Here, Gone>;
    /// What `who` has thrown or fired comes to the room where `whom` is, and hits or misses them:
    /// `range_hit`.
    fn reaches(&mut self, who: CharacterId, whom: CharacterId, missile: Missile);
}

impl<S: Scene> Strikes for S {
    fn strikes(&mut self, who: CharacterId, whom: CharacterId, blow: Blow) -> Result<Here, Gone> {
        strike(self, who, whom, blow);
        self.world().still_there(who)
    }

    fn reaches(&mut self, who: CharacterId, whom: CharacterId, missile: Missile) {
        afar::arrives(self, who, whom, missile);
    }
}

/// Where things break.
pub trait Breaks: Stage {
    /// Something breaks that somebody has on, and only scraps are left: `unequip_char` and
    /// `MakeScrap`.
    fn breaks(&mut self, who: CharacterId, item: ItemId);
}

/// What a fight asks of the rest of the game. Each belongs to the part that is named.
pub trait Scene: Breaks + Flees + Killing + LetsOut {
    /// What is read of spells and skills: [`Deeds`](crate::world::template::Deeds).
    fn texts(&self) -> &[Text];
    /// What somebody does in their turn besides blows, if they have anything of the kind.
    fn does(&mut self, who: CharacterId, besides: Besides, whom: CharacterId);

    // Going.

    /// They go this way to whom they charge, if it is clear: `clearpath` and `do_move`.
    fn rushes(&mut self, who: CharacterId, direction: Direction);
    /// They go their own way from now on: `stop_follower`.
    fn stops_following(&mut self, who: CharacterId);

    // Items and poison.

    /// What somebody has on may suffer as they do: `DamageStuff`.
    fn wears(&mut self, who: CharacterId, with: Means, damage: i32);
    /// `poison_effect`: poison as strong as this level makes it.
    fn poisons(&mut self, level: u8, by: CharacterId, who: CharacterId);
}

/// Somebody begins to fight somebody: `set_fighting`. Neither of them hides any more, also when
/// nothing else comes of it because they fight already.
pub fn begin(scene: &mut impl Stage, who: CharacterId, whom: CharacterId) {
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
        text.extend(real_names(scene.world(), who));
        text.extend(b" set to fighting another.");
        return logs(scene, Entry::new(Subject::Programs, Gods::All, &text));
    }
    let world = scene.world_mut();
    if world.start_fight(who, whom).is_err() {
        return;
    }
    if world.too_many_attackers(whom) {
        let text = "more than 126 people attacking one target";
        logs(scene, Entry::new(Subject::Programs, Gods::All, text));
    }
    let world = scene.world_mut();
    if let Some(mut effects) = world.effects_mut(who) {
        effects.wake_up();
    }
    let is_player = |one| world.character(one).is_some_and(|is| is.is_player());
    if is_player(who) || world.leader(who).is_some_and(is_player) {
        world.accuse(who, whom);
    }
}

/// Somebody stops fighting: `stop_fighting`. Whoever is berserk comes to their senses, and whoever
/// sits or sleeps gets up, also when they fight nobody.
pub fn stop(scene: &mut impl Stage, who: CharacterId) {
    if comes_to_their_senses(scene, who) {
        // In the Void only the fighter hears it.
        let world = scene.world();
        let room = world.room_of(who).and_then(|id| world.room(id));
        if room.is_some_and(|room| room.number() > RoomNumber::VOID) {
            scene.act(&Act::new("$n comes to $s senses.\n\r", who), To::Room);
        }
    }
    match scene.world_mut().stop_with_notice(who) {
        None => scene.world_mut().get_up(who),
        Some((_, true)) => too_few(scene, 1),
        Some((_, false)) => {}
    }
}

/// Each stop at zero gets its own entry, including stops caused by a departure.
pub(crate) fn too_few(scene: &mut impl Stage, times: usize) {
    for _ in 0..times {
        let text = "too few people attacking";
        logs(scene, Entry::new(Subject::Programs, Gods::All, text));
    }
}

/// Somebody has left. It is over for all who fought them, and for what their magic did to rooms.
pub fn stop_all(scene: &mut impl Stage, ends: EndsWithThem) {
    too_few(scene, ends.too_few);
    let (attackers, rooms) = ends.into_parts();
    for room in rooms {
        together::is_itself_again(scene, room);
    }
    for one in attackers {
        stop(scene, one);
    }
}

/// Somebody fights nobody any more, and nobody in this room fights them: `stop_opponents` and
/// `stop_fighting`. They may have left it already.
pub fn leave(scene: &mut impl Stage, who: CharacterId, room: RoomId) {
    let world = scene.world();
    let others = world.people(room);
    let others: Vec<_> = others
        .filter(|one| world.opponent(*one) == Some(who))
        .collect();
    for other in others {
        stop(scene, other);
    }
    stop(scene, who);
}

/// Whoever was berserk is so no longer, and reads it unless they lie there. Whether they did.
pub(crate) fn comes_to_their_senses(scene: &mut impl Stage, who: CharacterId) -> bool {
    let world = scene.world_mut();
    let calms = world.effects_mut(who);
    let was_berserk = calms.is_some_and(|mut effects| effects.calm_down());
    let position = world.character(who).map(|is| is.life().position());
    let is_up = position.is_some_and(|now| now.is_above(Position::Incapacitated));
    let reads = was_berserk && is_up;
    if reads {
        scene.tell(who, "You come to your senses.\n\r");
    }
    reads
}

/// During a fight, and on the way to an opponent, a fighting stance already suffices.
pub(crate) fn gets_up(scene: &mut impl Stage, who: CharacterId) {
    get_up_below(scene, who, Position::Fighting);
}

/// StandUp in utility.c. At the start of a charge even somebody in a fighting
/// stance can get up, since they have no opponent yet.
fn get_up_below(scene: &mut impl Stage, who: CharacterId, below: Position) {
    let world = scene.world();
    let (Some(is), Some(numbers)) = (world.character(who), world.numbers_of(who)) else {
        return;
    };
    if !rises(is.life().position(), below) {
        return;
    }
    let (has, most) = (is.life().hit_points(), numbers.most_hit_points);
    let text = if has > most / 2 {
        "$n quickly stands up."
    } else if has > most / 6 {
        "$n slowly stands up."
    } else {
        "$n gets to $s feet very slowly."
    };
    scene.act(&Act::new(text, who).hidden(), To::Room);
    scene.world_mut().get_up(who);
}

fn rises(position: Coded<Position>, below: Position) -> bool {
    position.is_above(Position::Stunned) && position.is_below(below)
}

/// A text for whoever strikes, with the number behind it if they want to know: `show_dam_check`.
pub(crate) fn shown(world: &World, striker: CharacterId, text: Phrase, damage: i32) -> Phrase {
    if !world.has_chosen(striker, PlayerFlags::SHOW_DAM) {
        return text;
    }
    let number = damage.to_string();
    if !world.sees_colors(striker) {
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

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn getting_up_differs_only_in_a_fighting_stance() {
        let n: i8 = kani::any();
        let position = Coded::from_number(n);
        let ordinary = rises(position, Position::Fighting);
        let charging = rises(position, Position::Standing);
        assert_eq!(ordinary, (4..=6).contains(&n));
        assert_eq!(charging, (4..=7).contains(&n));
        kani::cover!(charging && !ordinary);
    }
}
