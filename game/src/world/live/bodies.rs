//! Who is in whose body: players who have taken the shape of a monster, and gods who act in a
//! monster that they have borrowed.
//!
//! The C++ server has it in two pointers of each body, `orig` to the one before and `curr` to the
//! next, moves the connection from body to body, and asks a flag, `ACT_POLYSELF`, whether a body is a
//! shape. Here it is written down once, as who is [`Within`] which body, and only this file writes it.
//! Everybody else asks one of three questions: [`World::who_is`], [`World::body_of`] and
//! [`World::player_in`].
//!
//! A player is in their own body or in one other, and goes from there to a third only through their
//! own: `do_switch` refuses whoever is in a monster already, and a shifter comes back before the next
//! shape. The body that they are in acts, and their own one waits meanwhile. What is theirs is with
//! the shape or with the own body, and never with a borrowed monster, which keeps what it has.
//!
//! Whoever leaves the game or dies comes back first. So no body waits for somebody who is gone, and
//! no shape is left with nobody in it.
//!
//! `spec/bodies.spock` says what must hold for any number of bodies, and conformance/ plays its steps
//! in this world and in the C++ server.
//!
//! ```
//! use game::calendar::UnixTime;
//! use game::world::live::{Character, CharacterId, Things, World};
//!
//! /// Whichever of their two bodies is named, it is their own one that comes out, with all that was
//! /// theirs, and no other is left.
//! fn leave(world: &mut World, body: CharacterId, now: UnixTime) -> Option<Character> {
//!     let saved = world.to_save(body, now)?;
//!     println!("{:?} would have {} hit points", saved.login.name(), saved.hit_points);
//!     let (own, _left) = world.extract_character(body, Things::Go).ok()?;
//!     Some(own)
//! }
//! ```
//!
//! From outside, nobody can say who is in which body,
//!
//! ```compile_fail,E0616
//! use game::world::live::{CharacterId, World};
//! fn into(world: &World, own: CharacterId, monster: CharacterId) {
//!     world.bodies.within.put(own, monster);
//! }
//! ```
//!
//! nor put a save together out of what one body has and another one is.
//!
//! ```compile_fail,E0639
//! use game::effects::Effects;
//! use game::world::live::ToSave;
//! fn with<'a>(save: ToSave<'a>, effects: &'a Effects) -> ToSave<'a> {
//!     ToSave { effects, ..save }
//! }
//! ```

use rules::life::Living;

use crate::calendar::{Span, UnixTime};
use crate::class::Levels;
use crate::effects::numbers::Numbers;
use crate::effects::{EffectId, Effects};
use crate::recovery::amounts;
use crate::world::flags::MonsterFlags;
use crate::world::number::{MonsterNumber, RoomNumber, ZoneNumber};

use super::places::Entered;
use super::within::Within;
use super::{
    About, Character, CharacterId, Conditions, Energy, Kind, Left, Login, Money, Place, Player,
    RoomId, Settled, World,
};

/// See the head of this module.
#[derive(Clone, Debug, Default)]
pub(super) struct Bodies {
    /// The own body of whoever is in another one, by that one.
    within: Within<CharacterId, CharacterId>,
    /// During an arrival reset the player hears through their own
    /// body, even though their things are still in the shape.
    returning: Option<CharacterId>,
    /// Shift alone frees the new monster's place before storage wakes.
    shifting: Option<CharacterId>,
}

#[must_use]
pub(crate) struct Shifting(Option<CharacterId>);

#[must_use]
pub(crate) struct Hearing(Option<CharacterId>);

/// Why somebody stays in the body that they are in. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotChange {
    /// One of the two is not there any more.
    Gone,
    /// One of the two is dead, and somebody has to see to that first.
    Dead,
    /// This is no player's own body. Whoever is in another one has to come back first.
    NotTheirOwn,
    /// It is theirs, and they are not in it.
    Away,
    /// Somebody is in the other body, or it is a player's.
    Taken,
    /// They follow somebody, or somebody follows them. All of that ends before they take a shape or
    /// give it up, and those who are left read it while everybody still is who they were:
    /// [`following::part`](crate::following::part).
    InCompany,
    /// Nobody is in this body who has another one to go back into.
    AtHome,
    /// Their own body cannot enter the store or return to the shape's room before this zone wakes. See
    /// [`World::sleeps_for`].
    Asleep(ZoneNumber),
}

/// Where somebody's own body waits. If the zone was swept, the store
/// comes with the number of the zone to wake as that body enters it.
#[derive(Debug)]
pub(crate) struct Store(Option<RoomId>);

/// All that is somebody's is with the monster whose shape they take. But they still stand there in
/// their own body, so that others can see how one turns into the other. [`World::shape_begins`] has to
/// come next.
#[must_use = "they have no shape yet"]
#[derive(Debug)]
pub(crate) struct Taking {
    own: CharacterId,
    monster: CharacterId,
    store: Store,
    state: Option<i32>,
}

impl Taking {
    /// Meld and cocoon do not copy the player's program state. Polymorph and shift do.
    pub(crate) fn without_state(self) -> Self {
        Self {
            state: None,
            ..self
        }
    }
}

/// What a new shape has that is neither what its kind has nor what everybody takes along.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Built {
    /// Of its own: whatever is upon it comes on top, and goes again when it ends.
    pub numbers: Numbers,
    /// When play began and how long they played before that. Independent of their age.
    pub plays: super::PlayTime,
    pub race: i16,
    pub flags: MonsterFlags,
    pub attacks: i16,
    pub hit_points: i32,
    pub energy: Energy,
}

/// Somebody has taken a shape.
#[must_use = "somebody has to see to each of these"]
#[derive(Debug)]
pub struct Shaped {
    /// The own body has come into the store or, if that room is gone, the Void.
    /// Only a world without both can leave it in no room.
    pub entered: Option<Entered>,
}

/// Somebody is back in the body in which they were before.
#[must_use = "somebody has to see to each of these"]
#[derive(Debug)]
pub struct Back {
    /// The one that they act in now.
    pub body: CharacterId,
    /// None if they were in a borrowed monster, which goes on by itself.
    pub from: Option<Reformed>,
}

/// Somebody is back in the body in which they were before, and has all that is theirs. But the shape
/// that they had still stands there, so that others can see how one turns into the other.
/// [`World::shape_ends`] has to come next.
#[must_use = "the shape is still there"]
#[derive(Debug)]
pub(crate) struct Returned {
    /// The one that they act in now.
    pub body: CharacterId,
    /// They are where the shape is.
    pub entered: Option<Entered>,
    shape: Option<CharacterId>,
}

impl Returned {
    /// None if they were in a borrowed monster.
    pub fn shape(&self) -> Option<CharacterId> {
        self.shape
    }
}

/// The shape that somebody had is gone, and all that it had is theirs.
#[must_use = "somebody has to see to each of these"]
#[derive(Debug)]
pub struct Reformed {
    pub shape: Character,
    /// Who followed the shape, rode it or fought it.
    pub left: Left,
    /// They are where the shape was.
    pub entered: Option<Entered>,
}

/// These effects are on another body now, where each has another name. Their timers go on.
#[derive(Debug)]
pub(super) struct Moved {
    from: CharacterId,
    to: CharacterId,
    names: Vec<(EffectId, EffectId)>,
}

impl Moved {
    /// What an effect is called now that was called this. All others keep their name.
    pub(super) fn now(&self, (who, effect): (CharacterId, EffectId)) -> (CharacterId, EffectId) {
        let mut names = self.names.iter();
        match names.find(|(before, _)| who == self.from && effect == *before) {
            Some((_, now)) => (self.to, *now),
            None => (who, effect),
        }
    }
}

/// What a save is made of. Nobody puts this together but [`World::to_save`], which alone knows what
/// is asked of which body: whoever writes a save has the parts, and no body.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ToSave<'a> {
    pub login: &'a Login,
    pub player: &'a Player,

    // Of the own body, for no shape changes it.
    pub about: &'a About,
    pub own: &'a Numbers,
    pub race: i16,
    pub levels: Levels,

    // Of the body that has what is theirs. It is the own one, or the shape.
    /// Whoever wears and carries the things.
    pub has: CharacterId,
    pub effects: &'a Effects,
    pub energy: Energy,
    pub conditions: Conditions,
    pub alignment: i32,
    pub experience: i64,
    pub home: Option<RoomNumber>,

    /// What they would have in their own body.
    pub hit_points: i32,
    /// What the body in [`has`](ToSave::has) has in hand, and the own one in the bank.
    pub money: Money,
}

/// What becomes of somebody who goes from one body into another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coming {
    /// They live on in it.
    Alive(UnixTime),
    /// The shape has died, and they die where it did.
    Dying(Option<(Living, UnixTime)>),
    /// They leave the game where the shape was, as they are.
    Going(UnixTime),
    /// They leave the game, and their own body goes from where it waits.
    Leaving,
}

// ---- Who is where ----

impl World {
    /// Whose body this is: the own body of the player who has taken this shape, or of the god who has
    /// borrowed this monster, and everybody else themselves. `real_character`, whose name is
    /// `GET_REAL_NAME`.
    pub fn who_is(&self, body: CharacterId) -> CharacterId {
        self.bodies.within.first(body).unwrap_or(body)
    }

    /// The body in which they act now: `curr_character`. For whoever is in no other body it is the one
    /// that was asked for.
    ///
    /// Both bodies of a player have the same answer here, as they have with [`World::who_is`]:
    /// `body_of(who_is(b)) == body_of(b)` for any body.
    pub fn body_of(&self, who: CharacterId) -> CharacterId {
        self.bodies.within.holder(who).unwrap_or(who)
    }

    /// The player who types and reads in this body now, by their own body, whether their connection
    /// is there or not.
    ///
    /// This is so for exactly one body of each player, the one that acts. None for an own body that
    /// waits, and for a monster with nobody in it.
    pub fn player_in(&self, body: CharacterId) -> Option<CharacterId> {
        let who = self.who_is(body);
        let plays = self
            .character(who)
            .is_some_and(|who| who.player().is_some());
        let acting = if self.bodies.returning == Some(who) {
            who
        } else {
            self.body_of(who)
        };
        (plays && acting == body).then_some(who)
    }

    /// Whether a save of this body is one of a player: `has_a_save` in act.other.c. It is for the body in
    /// which they act, and also for their own one while they have borrowed a monster. Whoever is in a shape
    /// has all things there, and a save by the own body that waits would lose them. Nobody in the
    /// [store](RoomNumber::STORAGE) is saved, not even a god who only stands there.
    pub fn has_a_save(&self, body: CharacterId) -> bool {
        let acts = self.body_of(body);
        let owns = acts == body || !self.is_shape(acts);
        let room = self.room_of(body).and_then(|room| self.room(room));
        let is_stored = room.is_some_and(|room| room.number() == RoomNumber::STORAGE);
        self.player_in(acts).is_some() && owns && !is_stored
    }

    /// Whether a god has borrowed this monster.
    pub fn is_borrowed(&self, body: CharacterId) -> bool {
        self.bodies.within.first(body).is_some() && !self.is_shape(body)
    }

    /// What only a player has, also while they have another shape. None for a monster, whoever is in
    /// it.
    pub fn player_of(&self, body: CharacterId) -> Option<&Player> {
        self.character(self.whose(body))?.player()
    }

    fn is_shape(&self, body: CharacterId) -> bool {
        self.character(body).is_some_and(Character::is_shape)
    }

    /// The own body of whoever has this shape, and otherwise the body itself. Unlike
    /// [`World::who_is`], a borrowed monster is nobody but itself.
    pub(super) fn whose(&self, body: CharacterId) -> CharacterId {
        match self.bodies.within.first(body) {
            Some(own) if self.is_shape(body) => own,
            _ => body,
        }
    }

    /// The body that has what is theirs: the shape that they have taken, or their own.
    pub(crate) fn has_theirs(&self, own: CharacterId) -> CharacterId {
        match self.bodies.within.holder(own) {
            Some(shape) if self.is_shape(shape) => shape,
            _ => own,
        }
    }

    /// Every shape, with the own body of whoever has it.
    pub(super) fn shapes(&self) -> Vec<(CharacterId, CharacterId)> {
        let bodies = self.bodies.within.all().map(|(own, body)| (body, own));
        bodies.filter(|(body, _)| self.is_shape(*body)).collect()
    }

    /// What a save has of whoever is in this body, or waits in it for the way back. None for a monster
    /// with nobody in it. A god is saved as they are in their own body: what a monster has that they
    /// have borrowed is not theirs.
    pub fn to_save(&self, who: CharacterId, now: UnixTime) -> Option<ToSave<'_>> {
        let id = self.who_is(who);
        let own = self.character(id)?;
        let (login, player) = own.login().zip(own.player())?;
        let has = self.has_theirs(id);
        let acting = self.character(has)?;
        let hit_points = match has == id {
            true => own.life().hit_points(),
            false => self.hit_points_in(has, id, now),
        };
        Some(ToSave {
            login,
            player,
            about: own.about(),
            own: own.causes().own(),
            race: own.traits().race,
            // What a shape has is a copy.
            levels: own.life().levels(),
            has,
            effects: acting.causes().effects(),
            energy: *acting.energy(),
            conditions: *acting.conditions(),
            alignment: acting.traits().alignment,
            experience: acting.life().experience(),
            home: self.home_of(has),
            hit_points,
            money: self.money_of_both(has, id)?,
        })
    }

    /// The most hit points that somebody can have: `hit_limit` in limits.c.
    pub fn most_hit_points(&self, who: CharacterId, now: UnixTime) -> i32 {
        self.hit_limit(who, now, self.numbers_of(who))
    }

    fn hit_limit(&self, who: CharacterId, now: UnixTime, numbers: Option<Numbers>) -> i32 {
        let (Some(is), Some(numbers)) = (self.character(who), numbers) else {
            return 1;
        };
        let age = Span::between(UnixTime(numbers.born), now).years;
        let ages = amounts::has_an_age(is.kind() == Kind::Player, is.traits().flags);
        amounts::most_hit_points(numbers.most_hit_points, ages.then_some(age))
    }

    /// The hit points that somebody will have in another body: the same part of the most that they can
    /// have there, and at least one.
    pub(super) fn hit_points_in(&self, from: CharacterId, to: CharacterId, now: UnixTime) -> i32 {
        let left = self.character(from).map_or(0, |is| is.life().hit_points());
        self.share_of_health(from, to, now, left)
    }

    fn share_of_health(&self, from: CharacterId, to: CharacterId, now: UnixTime, left: i32) -> i32 {
        // SwitchStuff takes the giver's equipment off first. A save
        // reads that same limit without disturbing what the shape wears.
        let most = f64::from(self.hit_limit(from, now, self.with_nothing_on(from)));
        let most_there = f64::from(self.most_hit_points(to, now));
        let part = (f64::from(left) / most).min(1.0);
        ((part * most_there) as i32).max(1)
    }
}

// ---- Going from body to body ----

impl World {
    /// A god goes on into a monster, and acts in it from now on. Both stay where they are, with what
    /// they have. `do_switch` in act.wizard.c, once it has asked who may.
    pub fn borrow(&mut self, own: CharacterId, monster: CharacterId) -> Result<(), CannotChange> {
        self.goes_into(own, monster)
    }

    /// The god who is in this monster is in their own body again, whether the monster lives or not. None if
    /// nobody is in it. A shape is not borrowed: its player is in it until it [ends](World::come_back).
    pub(crate) fn give_back(&mut self, monster: CharacterId) -> Option<CharacterId> {
        if self.is_shape(monster) {
            return None;
        }
        let returned = self.step_back(monster, Coming::Leaving)?;
        Some(returned.body)
    }

    /// A player takes the shape of a monster, which stands with them and has nobody in it. All that is
    /// theirs is with the shape from now on: `SwitchStuff` in magicutils.c. Their own body waits in the
    /// [store](RoomNumber::STORAGE) or the Void until they [come back](World::come_back).
    ///
    /// Nobody follows them by then, and they nobody: [`CannotChange::InCompany`]. Who rode or was
    /// ridden no longer is, once the own body has moved away. Who sees it has to be told now.
    pub fn take_shape(
        &mut self,
        own: CharacterId,
        monster: CharacterId,
        now: UnixTime,
    ) -> Result<Shaped, CannotChange> {
        let store = self
            .store_for(own)
            .map_err(|(zone, _)| CannotChange::Asleep(zone))?;
        let taking = self.steps_in(own, monster, store, now)?;
        Ok(self.shape_begins(taking, None))
    }

    /// The new body still belongs to the world until the change
    /// succeeds or is cancelled. Only a reset sees the earlier count.
    pub(crate) fn begins_shift(&mut self, shape: CharacterId) -> Shifting {
        Shifting(self.bodies.shifting.replace(shape))
    }

    pub(crate) fn ends_shift(&mut self, was: Shifting) {
        self.bodies.shifting = was.0;
    }

    pub(crate) fn number_for_reset(&self, number: MonsterNumber) -> Option<i32> {
        let count = self.monster_count(number)?;
        let shifting = self.bodies.shifting.and_then(|who| {
            let kind = self.numbered_monster(who)?;
            Some((kind, self.is_shape(who)))
        });
        Some(count.at_monster_reset(number, shifting))
    }

    /// Room 3 or the Void. Only the game can arrange a reset when
    /// the body leaves. Without that arrangement the change is refused.
    pub(crate) fn store_for(&self, own: CharacterId) -> Result<Store, (ZoneNumber, Store)> {
        let room = self.find_room_or_void(RoomNumber::STORAGE);
        match room.and_then(|room| self.sleeps_for(own, room)) {
            Some(zone) => Err((zone, Store(room))),
            None => Ok(Store(room)),
        }
    }

    /// The first half of [`World::take_shape`]: what others see comes between the two.
    pub(crate) fn steps_in(
        &mut self,
        own: CharacterId,
        monster: CharacterId,
        store: Store,
        now: UnixTime,
    ) -> Result<Taking, CannotChange> {
        self.can_go_into(own, monster)?;
        if self.is_in_company(own) {
            return Err(CannotChange::InCompany);
        }
        self.hand_on(own, monster, Coming::Alive(now));
        Ok(Taking {
            own,
            monster,
            store,
            state: self.character(own).map(Character::program_state),
        })
    }

    /// The second half. Without anything built, the shape has the numbers of its kind.
    pub(crate) fn shape_begins(&mut self, taking: Taking, built: Option<Built>) -> Shaped {
        let Taking {
            own,
            monster,
            store: Store(store),
            state,
        } = taking;
        let name = self.name_of(own).unwrap_or_default().to_vec();
        let classes = self.classes_of(own).unwrap_or_default().set;
        // A reset can have brought other monsters to this room in the meantime.
        let is_in = self.bodies.within.put(own, monster).is_ok();
        if let Some(shape) = self.characters.get_mut(monster).filter(|_| is_in) {
            self.monsters.loses(shape);
            shape.becomes_a_shape_of(&name, classes, state);
            self.records_coins(monster);
        }
        if let Some(built) = built {
            self.is_built(monster, &built);
            self.has_energy(monster, built.energy);
            self.life_goes_along(own, monster, Some(built.hit_points));
        }
        let entered = match store {
            Some(store) => {
                let entered = self.enter(own, store);
                debug_assert!(entered.is_ok(), "its zone is awake");
                entered.ok()
            }
            None => {
                self.leave(own);
                None
            }
        };
        Shaped { entered }
    }

    /// Whoever acts in this body, which is not their own, goes back into that. `do_return` in
    /// act.wizard.c, where people read it: [`shapes::come_back`](crate::shapes::come_back).
    ///
    /// A borrowed monster stays as it is. A shape is gone: the own body comes to where it was, and has
    /// all that it had. Nobody follows the shape by then, and it nobody. That its fights go on is up to
    /// whoever asks: the two halves of this have the time for that between them.
    pub fn come_back(&mut self, body: CharacterId, now: UnixTime) -> Result<Back, CannotChange> {
        let returned = self.steps_out(body, now)?;
        Ok(self.shape_ends(returned))
    }

    /// The first half of [`World::come_back`]: what others see comes between the two.
    pub(crate) fn steps_out(
        &mut self,
        body: CharacterId,
        now: UnixTime,
    ) -> Result<Returned, CannotChange> {
        let is = self.character(body).ok_or(CannotChange::Gone)?;
        if is.life().is_dead() {
            return Err(CannotChange::Dead);
        }
        if is.is_shape() && self.is_in_company(body) {
            return Err(CannotChange::InCompany);
        }
        if let Some(zone) = self.wakes_on_return(body) {
            return Err(CannotChange::Asleep(zone));
        }
        let returned = self.step_back(body, Coming::Alive(now));
        returned.ok_or(CannotChange::AtHome)
    }

    /// The original body enters on return from a shape. A borrowed
    /// monster stays where it stood, and the player does not move.
    pub(crate) fn wakes_on_return(&self, body: CharacterId) -> Option<ZoneNumber> {
        if !self.is_shape(body) {
            return None;
        }
        let own = self.bodies.within.first(body)?;
        self.sleeps_for(own, self.room_of(body)?)
    }

    /// The player has left the shape and the waiting room. The
    /// ordinary handover follows when the reset has run.
    pub(crate) fn leaves_storage(&mut self, body: CharacterId) -> (CharacterId, Hearing) {
        let own = self.who_is(body);
        self.leave(own);
        (own, Hearing(self.bodies.returning.replace(own)))
    }

    pub(crate) fn store_visit_ends(&mut self, was: Hearing) {
        self.bodies.returning = was.0;
    }

    /// The second half.
    pub(crate) fn shape_ends(&mut self, returned: Returned) -> Back {
        let Returned {
            body,
            entered,
            shape,
        } = returned;
        let from = shape.and_then(|shape| {
            let (shape, left) = self.end_character(shape)?;
            Some(Reformed {
                shape,
                left,
                entered,
            })
        });
        Back { body, from }
    }

    fn is_in_company(&self, who: CharacterId) -> bool {
        self.leader(who).is_some() || self.followers(who).next().is_some()
    }

    /// Whoever is about to leave the game without dying does it in their own body, where the shape
    /// was. Nobody fights them there: whoever fought the shape is in [`Back`]. A borrowed monster goes
    /// itself, and the god is back before. Who goes, and what they came back from. `back_to_go`.
    pub fn come_back_to_leave(
        &mut self,
        body: CharacterId,
        now: UnixTime,
    ) -> (CharacterId, Option<Back>) {
        self.come_back_as(body, Coming::Going(now))
    }

    fn goes_into(&mut self, own: CharacterId, monster: CharacterId) -> Result<(), CannotChange> {
        self.can_go_into(own, monster)?;
        let put = self.bodies.within.put(own, monster);
        put.map(|_| ()).map_err(|_| CannotChange::Taken)
    }

    /// Whether somebody who is in their own body can be in this one, where nobody is.
    pub fn can_go_into(&self, own: CharacterId, monster: CharacterId) -> Result<(), CannotChange> {
        let (Some(is), Some(other)) = (self.character(own), self.character(monster)) else {
            return Err(CannotChange::Gone);
        };
        if is.life().is_dead() || other.life().is_dead() {
            return Err(CannotChange::Dead);
        }
        if is.player().is_none() {
            return Err(CannotChange::NotTheirOwn);
        }
        if self.body_of(own) != own {
            return Err(CannotChange::Away);
        }
        if other.is_player() || self.who_is(monster) != monster {
            return Err(CannotChange::Taken);
        }
        Ok(())
    }

    fn step_back(&mut self, body: CharacterId, coming: Coming) -> Option<Returned> {
        let own = self.bodies.within.first(body)?;
        let shape = self.is_shape(body).then_some(body);
        let entered = shape.and_then(|shape| self.reform(shape, own, coming));
        self.bodies.within.take(own);
        Some(Returned {
            body: own,
            entered,
            shape,
        })
    }

    /// The own body comes to where the shape is, with all that is theirs. They follow nobody any more,
    /// so what had charmed them has ended: it does not come along.
    fn reform(&mut self, shape: CharacterId, own: CharacterId, coming: Coming) -> Option<Entered> {
        let entered = match (coming, self.room_of(shape)) {
            (Coming::Leaving, _) => None,
            (_, Some(room)) => self.enter(own, room).ok(),
            (_, None) => {
                self.leave(own);
                None
            }
        };
        self.stop_following(shape);
        self.hand_on(shape, own, coming);
        // SwitchStuff gives a player a fresh timer with their things.
        self.clear_idle(own);
        entered
    }

    /// All that is theirs goes from one body to another: `SwitchStuff` in magicutils.c. What they wear
    /// is carried then.
    fn hand_on(&mut self, from: CharacterId, to: CharacterId, coming: Coming) {
        let handed = self.hand_over(&[from], Place::Carried(to));
        handed.expect("the other body is there, and nobody carries somebody");
        // By now it has nothing on, but all effects.
        let hit_points = match coming {
            Coming::Alive(now) | Coming::Going(now) => Some(self.hit_points_in(from, to, now)),
            Coming::Dying(Some((shown, now))) => {
                Some(self.share_of_health(from, to, now, shown.points()))
            }
            Coming::Dying(None) => Some(1),
            // Nobody asks any more.
            Coming::Leaving => None,
        };
        self.life_goes_along(from, to, hit_points);
        self.home_goes_along(from, to);
        self.traits_go_along(from, to);
        self.gold_goes_along(from, to);
        let names = self.effects_go_along(from, to);
        self.begun.moved(Moved { from, to, names });
    }
}

/// For the owner of the characters alone.
impl World {
    /// Whoever dies or leaves does it in their own body, with all that is theirs, whichever of their
    /// bodies was named. A borrowed monster goes itself, and the god is back before. Who goes, and what
    /// they came back from.
    pub(super) fn come_back_to_die(
        &mut self,
        death: &Settled,
        shown: Option<(Living, UnixTime)>,
    ) -> (CharacterId, Option<Back>) {
        self.come_back_as(death.who(), Coming::Dying(shown))
    }

    pub(super) fn come_back_to_go(&mut self, body: CharacterId) -> (CharacterId, Option<Back>) {
        self.come_back_as(body, Coming::Leaving)
    }

    /// If it was the shape that was named. A body that waits has not died where the shape is.
    fn come_back_as(&mut self, body: CharacterId, coming: Coming) -> (CharacterId, Option<Back>) {
        let goes = self.whose(body);
        let coming = if goes == body {
            Coming::Leaving
        } else {
            coming
        };
        let returned = self.step_back(self.body_of(goes), coming);
        (goes, returned.map(|returned| self.shape_ends(returned)))
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_bodies(&self) -> Vec<String> {
        let is_there = |id| self.character(id).is_some();
        let mut wrong = Vec::new();
        if let Some(own) = self.bodies.returning
            && (self.room_of(own).is_some() || !self.is_shape(self.body_of(own)))
        {
            wrong.push("a player is still returning from a shape".to_owned());
        }
        if !self.bodies.within.check(is_there, is_there) {
            wrong.push("somebody is in a body that is gone, or the other way round".to_owned());
        }
        for (id, is) in self.characters() {
            let before = self.bodies.within.first(id);
            let is_a_players = is.player().is_some();
            let own = before.and_then(|before| self.character(before));
            let plays = own.is_some_and(|own| own.player().is_some());
            if is.is_shape() && !plays {
                wrong.push(format!("{id:?} is a shape with nobody in it"));
            }
            if is_a_players && before.is_some() {
                wrong.push(format!("somebody is in {id:?}, who is a player"));
            }
            if self.bodies.within.members(id).nth(1).is_some() {
                wrong.push(format!("two are in {id:?}"));
            }
            if is.traits().flags.has(MonsterFlags::POLYSELF) != is.is_shape() {
                wrong.push(format!("{id:?} has the flag of a shape, or lacks it"));
            }
        }
        wrong
    }
}
