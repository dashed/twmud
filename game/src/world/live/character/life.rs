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
//! use game::world::live::{CharacterId, Item, World};
//!
//! /// Whoever this kills lies there no more, all that they had is in the corpse, and the killer has
//! /// learned from it.
//! fn strike(world: &mut World, killer: CharacterId, who: CharacterId, corpse: Item) {
//!     if let Some(death) = world.hurt(who, 10) {
//!         let (death, _rewards) = world.reward(death, killer, |_| false);
//!         let buried = world.bury(death, corpse).expect("they were there just now");
//!         assert!(world.item(buried.corpse).is_some());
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
//!     let _ = world.reward(death, one, |_| false);
//!     let _ = world.reward(death, other, |_| false);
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

use rules::experience::{self, Learned};
use rules::life::{self, Body, Outcome};
use rules::position::Position;

use super::super::super::code::Coded;
use super::super::super::flags::AffectFlags;
use super::super::{Counting, Item, ItemId, Left, Place, Slot};
use super::{Character, CharacterId, World};
use crate::class::Levels;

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
}

/// What somebody leaves who died.
#[must_use = "somebody has to see to each of these"]
#[derive(Clone, Debug)]
pub struct Buried {
    /// They have paid with experience. Their gold is still with them.
    pub character: Character,
    /// It is in the room in which they died, or nowhere if they were nowhere. What they carried is
    /// in it, and what they wore, the last slot and the last thing first.
    pub corpse: ItemId,
    /// As in [`Left`].
    pub followers: Vec<CharacterId>,
    pub rider: Option<CharacterId>,
}

impl Death {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// Nobody gets experience for it: in the arena, or when it was the weather.
    pub fn unrewarded(self) -> Settled {
        Settled { who: self.who }
    }
}

impl Settled {
    pub fn who(&self) -> CharacterId {
        self.who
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

    /// Hit points come back, up to `most`; what somebody had above it is gone.
    pub fn heal(&mut self, who: CharacterId, by: i32, most: i32) {
        let death = self.live(who, |life, body| life.healed(by, most, body));
        debug_assert!(death.is_none(), "healing kills nobody: rules::life");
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

    /// Somebody gains experience. None for monsters and gods, and for whoever is gone.
    ///
    /// Who is a god is for the caller to say, until a [`Character`] has the record of its player
    /// (#14).
    pub fn learn(
        &mut self,
        who: CharacterId,
        by: i32,
        is_god: impl Fn(CharacterId) -> bool,
    ) -> Option<Learned> {
        let life = self.learner(who, is_god)?;
        let learned = experience::learned(life.experience, life.levels.learner(), by);
        life.experience = learned.experience;
        Some(learned)
    }

    /// Somebody loses experience, as for running away. Monsters and gods keep theirs.
    pub fn forget(&mut self, who: CharacterId, by: i32, is_god: impl Fn(CharacterId) -> bool) {
        if let Some(life) = self.learner(who, is_god) {
            life.experience = experience::lost(life.experience, by);
        }
    }

    /// The life of somebody who learns and forgets.
    fn learner(
        &mut self,
        id: CharacterId,
        is_god: impl Fn(CharacterId) -> bool,
    ) -> Option<&mut Life> {
        let who = self.characters.get_mut(id)?;
        (who.is_player() && !is_god(id)).then_some(&mut who.life)
    }

    /// The dead live on, with one hit point: in the arena.
    pub fn revive(&mut self, death: Settled) {
        let Settled { who } = death;
        let body = self.body(who);
        if let Some(who) = self.characters.get_mut(who) {
            who.life.settle(who.life.now.risen(body));
        }
    }

    /// The dead leave the game, with one hit point for the next time, and all that they had is in
    /// their corpse, which lies where they died. None if they died in another world than this.
    pub fn bury(&mut self, death: Settled, corpse: Item) -> Option<Buried> {
        let who = death.who;
        let place = self.room_of(who).map(Place::Room);
        self.character(who)?;
        let corpse = self.enter_item(corpse, Counting::Changes);
        let worn = Slot::ALL.map(|slot| self.worn(who, slot));
        let carried: Vec<ItemId> = self.items_in(Place::Carried(who)).collect();
        for item in worn.into_iter().flatten().chain(carried) {
            let put = self.put(item, Place::Inside(corpse));
            debug_assert!(put.is_ok(), "a new corpse is in nothing, and holds all");
        }
        if let Some(room) = place {
            let put = self.put(corpse, room);
            debug_assert!(put.is_ok(), "somebody was in that room");
        }
        if let Some(who) = self.characters.get_mut(who)
            && who.is_player()
        {
            let levels = who.life.levels.learner();
            who.life.experience = experience::after_death(who.life.experience, levels);
        }
        self.revive(death);
        let (character, left) = self.remove_character(who)?;
        let Left {
            items,
            followers,
            rider,
        } = left;
        debug_assert!(items.is_empty(), "all of it is in the corpse");
        Some(Buried {
            character,
            corpse,
            followers,
            rider,
        })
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
            Outcome::Died => Some(Death { who }),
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
