//! Hit points, position, experience and level. Only here are they written, and only here does
//! anybody die.
//!
//! Hit points and position change together, by [`rules::life`]: whoever changes the one cannot
//! forget the other. Whatever kills, a blow, a trap, poison, the weather or a god, gets a [`Death`]
//! for it, once for each life. [`World::reward`] takes it and gives whoever killed their experience,
//! and a [`Settled`] back. A corpse, the way out of the game and another life cost that. So none of
//! all this comes twice, and none without somebody who died.
//!
//! ```
//! use game::random::Random;
//! use game::world::live::{CharacterId, Item, World};
//!
//! /// Whoever this kills lies there no more, all that they had is in the corpse, and the killer has
//! /// learned from it.
//! fn strike(
//!     world: &mut World,
//!     killer: CharacterId,
//!     who: CharacterId,
//!     corpse: Item,
//!     random: &mut impl Random,
//! ) {
//!     if let Some(death) = world.hurt(who, 10) {
//!         let (death, _rewards) = world.reward(death, killer);
//!         let buried = world.bury(death, corpse, random).expect("they were there just now");
//!         assert!(buried.corpse.is_none_or(|corpse| world.item(corpse).is_some()));
//!     }
//! }
//! ```
//!
//! From outside, nobody can write a life,
//!
//! ```compile_fail,E0616
//! fn heal(life: &mut game::world::live::Life) {
//!     life.experience = 1_000_000;
//! }
//! ```
//!
//! nor make a death of their own,
//!
//! ```compile_fail,E0451
//! fn kill(who: game::world::live::CharacterId) -> game::world::live::Death {
//!     game::world::live::Death { who }
//! }
//! ```
//!
//! nor get experience twice for one,
//!
//! ```compile_fail,E0382
//! use game::world::live::{CharacterId, Death, World};
//! fn both(world: &mut World, death: Death, one: CharacterId, other: CharacterId) {
//!     let _ = world.reward(death, one);
//!     let _ = world.reward(death, other);
//! }
//! ```
//!
//! nor two corpses, or a corpse and another life:
//!
//! ```compile_fail,E0382
//! use game::world::live::{Settled, World};
//! fn both(world: &mut World, death: Settled) {
//!     world.revive(death);
//!     world.revive(death);
//! }
//! ```

use rules::experience::{self, Learned, Learner};
use rules::life::{self, Body, Living, Outcome};
use rules::position::Position;

use super::super::super::code::Coded;
use super::super::super::flags::AffectFlags;
use super::super::super::number::RoomNumber;
use super::super::money::{Coins, Purse};
use super::super::{Back, Item, ItemId, Money, Place, RoomId, Things};
use super::{Character, CharacterId, World};
use crate::class::Levels;
use crate::random::Random;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    /// Hit points and position.
    now: life::Life,
    /// The position in which the file of a monster has it, if its hit points say otherwise: "An
    /// aunt" lies wounded with 4,300 of them, and three monsters are in position 10 of 0 to 9.
    /// Others see that until something happens to the monster that makes it another one.
    as_made: Option<Coded<Position>>,
    experience: i64,
    levels: Levels,
}

/// Up to this level, the gold that a player has in hand when they die goes to their bank.
const LAST_WITH_A_BANK: u8 = 125;

/// Up to this level, the corpse of a player is taken to the [`MORGUE`].
const LAST_FOR_THE_MORGUE: u8 = 90;

/// `RM_MORGUE_HOLDING`
pub(crate) const MORGUE: RoomNumber = RoomNumber(3032);

/// Where corpses are taken if there is no morgue: the first of these that there is.
const INSTEAD: [RoomNumber; 2] = [RoomNumber(3001), RoomNumber(0)];

/// Somebody has died, and nobody has seen to it yet. First whoever killed them gets what they are
/// worth, with [`World::reward`], or nobody does.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever died stays where they are until somebody sees to it"]
pub struct Death {
    who: CharacterId,
}

/// Nobody gets experience for this death any more. [`World::bury`] or [`World::revive`] is next.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever died stays where they are until somebody sees to it"]
pub struct Settled {
    who: CharacterId,
    for_the_morgue: bool,
}

/// What somebody leaves who died.
#[must_use = "somebody has to see to each of these"]
#[derive(Debug)]
pub struct Buried {
    /// They have paid with experience. Whoever dies in a shape does it in their own body.
    pub character: Character,
    /// What they came back from, before they died: a shape, or if this is a monster, the god who had
    /// borrowed it.
    pub back: Option<Back>,
    /// What they had in the bank, and nothing in hand if there is a corpse.
    pub money: Money,
    /// What they carried is in it, and what they wore, the last slot and the last thing first. Their
    /// gold comes last. None if there is no room for it, as when they died in none.
    pub corpse: Option<ItemId>,
    /// A demon has taken the corpse to this room, and everybody there reads so.
    pub taken_to: Option<RoomId>,
    /// As in [`Left`](super::super::Left).
    pub followers: Vec<CharacterId>,
    pub rider: Option<CharacterId>,
    pub attackers: Vec<CharacterId>,
}

impl Death {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// Nobody gets experience for it: in the arena, or when it was the weather.
    pub fn unrewarded(self) -> Settled {
        Settled {
            who: self.who,
            for_the_morgue: false,
        }
    }
}

impl Settled {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// Another player has killed them, or lightning. If this was a player, their corpse is taken to
    /// the [`MORGUE`], whatever their level: `pkillinfo.status`.
    pub fn for_the_morgue(self) -> Settled {
        Settled {
            for_the_morgue: true,
            ..self
        }
    }
}

impl Life {
    /// Of somebody who comes into the game. Nobody comes dead.
    pub fn new(
        hit_points: i32,
        position: Coded<Position>,
        experience: i64,
        levels: Levels,
    ) -> Life {
        let free = Body {
            paralysed: false,
            mounted: false,
        };
        let new = life::Life::new(hit_points, free);
        let chosen = position.known().and_then(|known| new.in_position(known));
        let now = chosen.unwrap_or(new);
        Life {
            now,
            as_made: (position != now.position().into()).then_some(position),
            experience,
            levels,
        }
    }

    /// What is left of them.
    pub fn hit_points(&self) -> i32 {
        self.now.hit_points()
    }

    pub fn position(&self) -> Coded<Position> {
        self.as_made.unwrap_or(self.now.position().into())
    }

    /// Whether somebody has their [`Death`], and has not seen to it yet.
    pub fn is_dead(&self) -> bool {
        self.now.is_dead()
    }

    pub fn experience(&self) -> i64 {
        self.experience
    }

    pub fn levels(&self) -> Levels {
        self.levels
    }

    /// The highest that they have in a class.
    pub fn level(&self) -> u8 {
        self.levels.learner().highest()
    }

    /// Whether it is the position of who is down.
    fn is_down(position: Coded<Position>) -> bool {
        position.number() <= Coded::from(Position::Stunned).number()
    }

    /// What a change begins with. Whoever lies there only as the file of the monster has it is up
    /// with the first one, unless something else keeps them down.
    fn before(&self, body: Body) -> life::Life {
        match self.as_made {
            Some(made) if Life::is_down(made) => life::Life::new(self.now.hit_points(), body),
            _ => self.now,
        }
    }

    /// The server works the position out whenever hit points change (`update_pos`), and leaves it
    /// alone if they are above 0 and it is better than stunned.
    fn settle(&mut self, now: life::Life) {
        self.now = now;
        if now.hit_points() < 1 || Life::is_down(self.position()) {
            self.as_made = None;
        }
    }
}

/// Whoever is gone is not hurt and does not die, and whoever is dead does not die again.
impl World {
    /// Hit points are lost: the death that comes of it, if it does.
    pub fn hurt(&mut self, who: CharacterId, by: i32) -> Option<Death> {
        self.live(who, |life, body| life.wounded(by, body))
    }

    /// Hit points come back, up to `most`, and nobody loses any by it. Says how many they got.
    pub fn heal(&mut self, who: CharacterId, by: i32, most: i32) -> i32 {
        let has = |world: &World| world.characters.get(who).map(|who| who.life.hit_points());
        let before = has(self);
        let death = self.live(who, |life, body| life.healed(by, most, body));
        debug_assert!(death.is_none(), "healing kills nobody: rules::life");
        let got = has(self).zip(before);
        got.map_or(0, |(now, before)| now - before)
    }

    /// A program says how many hit points somebody has. False if they are gone or dead.
    pub fn give_hit_points(&mut self, who: CharacterId, points: Living) -> bool {
        let lives = self
            .characters
            .get(who)
            .is_some_and(|who| !who.life.is_dead());
        let death = self.live(who, |life, body| {
            (life.given(points, body), Outcome::Nothing)
        });
        debug_assert!(death.is_none(), "a program kills nobody");
        lives
    }

    /// An hour passes, which adds `gain`: `give_regens`. Afterwards nobody has more than `most`.
    /// Unlike [`World::heal`], it leaves nobody whom it helps without a hit point, and does not help
    /// everybody: false, and nothing changes, for who is gone or dead, and for who lies
    /// incapacitated or mortally wounded.
    pub fn recover(&mut self, who: CharacterId, gain: i32, most: i32) -> bool {
        let body = self.body(who);
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        let stunned = Coded::from(Position::Stunned).number();
        if who.life.position().number() < stunned {
            return false;
        }
        let after = who.life.before(body).recovered(gain, most, body);
        after.map(|now| who.life.settle(now)).is_some()
    }

    /// An end that does not ask for hit points.
    pub fn kill(&mut self, who: CharacterId) -> Option<Death> {
        self.live(who, |life, _| life.ended())
    }

    /// They lie stunned by a spell or a blow, and get up with the next change of their hit points
    /// if they are not paralysed. False if they are gone, or down for their wounds.
    pub fn stun(&mut self, who: CharacterId) -> bool {
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        let Some(now) = who.life.now.stunned() else {
            return false;
        };
        who.life.now = now;
        who.life.as_made = None;
        true
    }

    /// They sit, sleep, fight or stand. False if they cannot, for their wounds or because they are
    /// gone.
    pub fn take_position(&mut self, who: CharacterId, position: Position) -> bool {
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        let Some(now) = who.life.now.in_position(position) else {
            return false;
        };
        who.life.now = now;
        who.life.as_made = None;
        true
    }

    /// Somebody gains experience. None for monsters and gods, and for whoever is gone. What they read,
    /// and that their file is written, comes with [`crate::learning`].
    #[must_use = "they read it, and their file has to be written"]
    pub fn learn(&mut self, who: CharacterId, by: i32) -> Option<Learned> {
        self.gains(who, |before, learner| {
            experience::learned(before, learner, by)
        })
    }

    /// The same for healing somebody by so much. The server would give it to a monster, too, but asks
    /// for a cleric before, and no monster is one: see [`World::classes_of`].
    #[must_use = "they read it, and their file has to be written"]
    pub(crate) fn learn_by_healing(&mut self, who: CharacterId, by: i32) -> Option<Learned> {
        self.gains(who, |before, learner| {
            experience::learned_by_healing(before, learner, by)
        })
    }

    fn gains(
        &mut self,
        who: CharacterId,
        gain: impl FnOnce(i64, Learner) -> Learned,
    ) -> Option<Learned> {
        let life = self.learner(who)?;
        let learned = gain(life.experience, life.levels.learner());
        life.experience = learned.experience;
        Some(learned)
    }

    /// Somebody loses experience, as for running away. False for monsters and gods, who keep theirs,
    /// and for whoever is gone.
    #[must_use = "their file has to be written"]
    pub(crate) fn forget(&mut self, who: CharacterId, by: i32) -> bool {
        let Some(life) = self.learner(who) else {
            return false;
        };
        life.experience = experience::lost(life.experience, by);
        true
    }

    /// The life of somebody who learns and forgets, which goes along with them from body to body.
    fn learner(&mut self, id: CharacterId) -> Option<&mut Life> {
        if self.player_of(id)?.is_god() {
            return None;
        }
        Some(&mut self.characters.get_mut(id)?.life)
    }

    /// The dead live on, with one hit point: in the arena.
    pub fn revive(&mut self, death: Settled) {
        let Settled { who, .. } = death;
        let body = self.body(who);
        if let Some(who) = self.characters.get_mut(who) {
            who.life.settle(who.life.now.risen(body));
        }
    }

    /// The dead leave the game, with one hit point for the next time, and all that they had is in
    /// their corpse. That of a player up to [`LAST_FOR_THE_MORGUE`] is taken away, as after
    /// [`Settled::for_the_morgue`], and all others lie where they died. The gold of a player up to
    /// [`LAST_WITH_A_BANK`] goes to their bank, and only what that has no room for is in the corpse.
    ///
    /// Whoever died in no room and is not taken away leaves no corpse, and what they had goes with
    /// them. None if they died in another world than this.
    pub fn bury(
        &mut self,
        death: Settled,
        corpse: Item,
        random: &mut impl Random,
    ) -> Option<Buried> {
        let (died, for_the_morgue) = (death.who, death.for_the_morgue);
        self.character(died)?;
        // Whoever comes back out of a shape is not dead in their own body.
        self.revive(death);
        let (who, back) = self.come_back_to_go(died, true);
        let taken_to = self.is_taken_to(who, for_the_morgue);
        let lies = taken_to.or(self.room_of(who)).map(Place::Room);
        let corpse = lies.map(|floor| self.add_item(corpse, floor));
        let corpse = corpse.map(|corpse| corpse.expect("the room is there"));
        let things = match corpse {
            Some(corpse) => Things::To(Place::Inside(corpse)),
            None => Things::Go,
        };
        let of_the_dead = self.character(who)?;
        if of_the_dead.is_player()
            && of_the_dead.life.levels.learner().highest() <= LAST_WITH_A_BANK
        {
            self.bring_to_the_bank(who);
        }
        let in_hand = Purse::Hand(who);
        let coins = self.gold_in(in_hand).unwrap_or_default() as u32;
        if let (Things::To(corpse), Some(coins)) = (things, Coins::new(coins)) {
            let pile = self.new_pile(in_hand, coins, corpse, random);
            debug_assert!(pile.is_ok(), "it is all that they had");
        }
        if let Some(who) = self.characters.get_mut(who)
            && who.is_player()
        {
            let levels = who.life.levels.learner();
            who.life.experience = experience::after_death(who.life.experience, levels);
        }
        let gone = self.extract_character(who, things);
        let (character, left) = gone.expect("they are there, and a new corpse is in nothing");
        Some(Buried {
            character,
            back,
            money: left.money,
            corpse,
            taken_to,
            followers: left.followers,
            rider: left.rider,
            attackers: left.attackers,
        })
    }

    /// The room to which a demon takes the corpse of somebody. None if it lies where they died.
    fn is_taken_to(&self, who: CharacterId, for_the_morgue: bool) -> Option<RoomId> {
        let is = self.character(who)?;
        let is_low = is.life.levels.learner().highest() <= LAST_FOR_THE_MORGUE;
        if !is.is_player() || !(is_low || for_the_morgue) {
            return None;
        }
        let mut rooms = [MORGUE].into_iter().chain(INSTEAD);
        rooms.find_map(|room| self.find_room(room))
    }

    /// Whether somebody notices what happens around them: `AWAKE`. A number above all positions
    /// that have a name counts as one of somebody awake. Nobody does who is gone.
    pub fn is_awake(&self, who: CharacterId) -> bool {
        let (Some(is), Some(flags)) = (self.character(who), self.flags_of(who)) else {
            return false;
        };
        is.life.position().number() > Coded::from(Position::Sleeping).number()
            && !flags.affected.has(AffectFlags::PARALYSIS)
    }

    /// Their experience goes along into another body, and their levels into a shape, which has none of
    /// its own that count. So many hit points they have there, and none is less than one. Nobody dies of
    /// it, and nobody gets up or lies down.
    pub(in super::super) fn life_goes_along(
        &mut self,
        from: CharacterId,
        to: CharacterId,
        hit_points: Option<i32>,
    ) {
        let body = self.body(to);
        let Some(life) = self.characters.get(from).map(|from| from.life) else {
            return;
        };
        let Some(to) = self.characters.get_mut(to) else {
            return;
        };
        to.life.experience = life.experience;
        if to.player().is_none() {
            to.life.levels = life.levels;
        }
        if let Some(hit_points) = hit_points {
            (to.life.now, _) = to.life.now.with(hit_points.max(1), body);
        }
    }

    fn live(
        &mut self,
        who: CharacterId,
        change: impl FnOnce(life::Life, Body) -> (life::Life, Outcome),
    ) -> Option<Death> {
        let body = self.body(who);
        let life = &mut self.characters.get_mut(who)?.life;
        let (now, outcome) = change(life.before(body), body);
        life.settle(now);
        match outcome {
            Outcome::Died => {
                self.disarm(who);
                Some(Death { who })
            }
            Outcome::Nothing => None,
        }
    }

    /// What decides a position besides hit points.
    fn body(&self, who: CharacterId) -> Body {
        let flags = self.flags_of(who);
        Body {
            paralysed: flags.is_some_and(|flags| flags.affected.has(AffectFlags::PARALYSIS)),
            mounted: self.mount(who).is_some(),
        }
    }

    /// Who is dead, and nobody has seen to it: for [`World::check`]. There may be some only while
    /// something kills, and never when it is done.
    pub(in super::super) fn check_lives(&self) -> Vec<String> {
        let dead = self.characters.iter().filter(|(_, one)| one.life.is_dead());
        dead.map(|(id, _)| format!("nobody saw to the death of {id:?}"))
            .collect()
    }
}
