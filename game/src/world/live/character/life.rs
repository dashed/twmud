//! Hit points, position, experience and level. Only here are they written, and only here does
//! anybody die.
//!
//! Hit points and position change together, by [`rules::life`]: whoever changes the one cannot
//! forget the other. Whatever kills, a blow, a trap, poison, the weather or a god, gets a [`Death`]
//! for it, once for each life. [`World::reward`] takes it and gives whoever killed their experience,
//! and a [`Settled`] back. Bringing them back to life costs that. By the time somebody is
//! [`LaidOut`] they are alive, even if a trap laid them out without a wound.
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
//! fn teach(life: &mut game::world::live::Life) {
//!     life.progress.learns(1_000_000);
//! }
//! ```
//!
//! nor make a death of their own,
//!
//! ```compile_fail,E0451
//! fn kill(who: game::world::live::CharacterId) -> game::world::live::Death {
//!     game::world::live::Death { who, attacked_first: false, too_few: false }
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
//! nor leave a corpse without what a death costs,
//!
//! ```compile_fail,E0308
//! use game::random::Random;
//! use game::world::live::life::AtHome;
//! use game::world::live::{Item, World};
//! fn for_nothing(world: &mut World, dead: AtHome, corpse: Item, random: &mut impl Random) {
//!     let _ = world.lay_out(dead, corpse, 144, random);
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

use rules::experience::Learned;
use rules::life::{self, Body, Living, Outcome};
use rules::position::Position;
use rules::progress::{Before, CannotRise, Given, Progress, TooEarly};

use super::super::super::code::Coded;
use super::super::super::flags::AffectFlags;
use super::super::super::number::RoomNumber;
use super::super::money::{Coins, Purse};
use super::super::{
    Back, CannotLeave, EndsWithThem, Item, ItemId, Left, Money, Place, RoomId, Things,
};
use super::{Character, CharacterId, Energy, Who, World};
use crate::calendar::UnixTime;
use crate::class::{Class, Levels};
use crate::effects::race;
use crate::moment::{LastWords, Speech};
use crate::random::Random;
use crate::save::{Installed, LongText, record};

mod practice;
pub(crate) use practice::Practice;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    /// Hit points and position.
    now: life::Life,
    /// The position in which the file of a monster has it, if its hit points say otherwise: "An
    /// aunt" lies wounded with 4,300 of them, and three monsters are in position 10 of 0 to 9.
    /// A player brought by a god is standing even when the save has no hit points left.
    /// Others see the initial position until the next change.
    as_made: Option<Coded<Position>>,
    progress: Progress,
}

/// Up to this level, the gold that a player has in hand when they die goes to their bank.
const LAST_WITH_A_BANK: u8 = 125;

/// Up to this level, the corpse of a player is taken to the [`MORGUE`].
const LAST_FOR_THE_MORGUE: u8 = 90;

/// `RM_MORGUE_HOLDING`
pub(crate) const MORGUE: RoomNumber = RoomNumber(3032);

/// Where corpses are taken if there is no morgue: the first of these that there is.
const INSTEAD: [RoomNumber; 2] = [RoomNumber::PORTAL, RoomNumber::VOID];

/// Somebody has died, and nobody has seen to it yet. First whoever killed them gets what they are
/// worth, with [`World::reward`], or nobody does.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever died stays where they are until somebody sees to it"]
pub struct Death {
    who: CharacterId,
    attacked_first: bool,
    too_few: bool,
}

/// Nobody gets experience for this death any more. [`World::bury`] or [`World::revive`] is next.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever died stays where they are until somebody sees to it"]
pub struct Settled {
    who: CharacterId,
    attacked_first: bool,
    too_few: bool,
    for_the_morgue: bool,
    last_words: Option<(Speech, UnixTime)>,
}

/// Whoever died is in their own body, where they died: [`World::comes_home`]. They lose something for it
/// next ([`World::loses_by_dying`]), or live on, as in an arena.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "somebody has died, and nobody has seen to it yet"]
pub struct AtHome(Settled);

/// Whoever died has lost what a death costs: [`World::lay_out`] is next.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever has died leaves a corpse"]
pub struct Lost(Settled);

/// All that they had is in their corpse or lies on the floor. They live again or survived a trap.
/// This lets them leave the game, but cannot settle another death.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "whoever died leaves the game"]
pub struct LaidOut {
    who: CharacterId,
    corpse: Option<ItemId>,
    taken_to: Option<RoomId>,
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
    pub ends: EndsWithThem,
}

impl Death {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// A killing blow reports this before the last words. A death without a killer
    /// leaves it for the one who sees to the death.
    pub(crate) fn take_short_stop(&mut self) -> bool {
        std::mem::take(&mut self.too_few)
    }

    /// Nobody gets experience for it: in the arena, or when it was the weather.
    pub fn unrewarded(self) -> Settled {
        Settled {
            who: self.who,
            attacked_first: self.attacked_first,
            too_few: self.too_few,
            for_the_morgue: false,
            last_words: None,
        }
    }
}

impl Settled {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    pub(crate) fn stopped_at_zero(&self) -> bool {
        self.too_few
    }

    pub(crate) fn after_words(mut self, shown: Option<Speech>, now: UnixTime) -> Self {
        self.last_words = shown.map(|speaker| (speaker, now));
        self
    }

    pub(crate) fn speaker(&self) -> Option<Speech> {
        self.last_words.map(|(speaker, _)| speaker)
    }

    fn points_for_return(&mut self) -> Option<(Living, UnixTime)> {
        let (speaker, now) = self.last_words.take()?;
        Some((speaker.points()?, now))
    }

    /// Whether they had begun the fight in which they died: [`World::is_aggressor`].
    pub fn attacked_first(&self) -> bool {
        self.attacked_first
    }

    /// Another player has killed them, or lightning. If this was a player, their corpse is taken to
    /// the [`MORGUE`], whatever their level: `pkillinfo.status`.
    pub fn for_the_morgue(self) -> Settled {
        Settled {
            for_the_morgue: true,
            ..self
        }
    }

    pub fn is_for_the_morgue(&self) -> bool {
        self.for_the_morgue
    }
}

impl AtHome {
    pub fn who(&self) -> CharacterId {
        self.0.who
    }

    /// They get another life, and nothing is lost.
    pub fn spared(self) -> Settled {
        self.0
    }
}

impl Lost {
    pub fn who(&self) -> CharacterId {
        self.0.who
    }
}

impl LaidOut {
    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// Ask before telling others that they are leaving. A new death in either
    /// body belongs to whoever holds it. Check again when the world changes.
    pub(crate) fn ready(&self, world: &World) -> Result<CharacterId, CannotLeave> {
        world.living_bodies(self.who)?;
        Ok(self.who)
    }

    /// What they carried is in it, and what they wore, the last slot and the last thing first. Their
    /// gold comes last. None if there is no room for it, as when they died in none.
    pub fn corpse(&self) -> Option<ItemId> {
        self.corpse
    }

    /// A demon has taken the corpse to this room, and everybody there reads so.
    pub fn taken_to(&self) -> Option<RoomId> {
        self.taken_to
    }
}

impl Life {
    const FREE: Body = Body {
        paralysed: false,
        mounted: false,
    };

    /// Of somebody who comes into the game. Nobody comes dead.
    pub fn new(
        hit_points: i32,
        position: Coded<Position>,
        experience: i64,
        levels: Levels,
    ) -> Life {
        let new = life::Life::new(hit_points, Self::FREE);
        let chosen = position.known().and_then(|known| new.in_position(known));
        let now = chosen.unwrap_or(new);
        Life {
            now,
            as_made: (position != now.position().into()).then_some(position),
            progress: Progress::new(experience, levels.0),
        }
    }

    /// A player comes in standing. A single read can leave even a negative value.
    /// The position of that wound is not itself a death.
    pub(crate) fn from_save(hit_points: i32, experience: i64, levels: Levels) -> Life {
        let mut saved = Life::new(hit_points, Position::Standing.into(), experience, levels);
        if hit_points < 0 {
            saved.now = saved.now.adjusted(hit_points, Self::FREE);
        }
        saved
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

    /// Neither somebody whose death is being told nor somebody who only lies there dead can be
    /// struck. `HitCheckDeny` and `DamCheckDeny` test both.
    pub(crate) fn lies_dead(&self) -> bool {
        self.is_dead() || self.position() == Position::Dead.into()
    }

    pub fn experience(&self) -> i64 {
        self.progress.experience()
    }

    pub fn levels(&self) -> Levels {
        Levels(self.progress.levels())
    }

    /// The highest that they have in a class.
    pub fn level(&self) -> u8 {
        self.progress.learner().highest()
    }

    /// See [`Progress::is_granted`].
    pub(super) fn is_granted(&mut self, by: i64) -> bool {
        self.progress.is_granted(by)
    }

    /// See [`Progress::has_experience`].
    pub(super) fn has_experience(&mut self, points: i32) {
        self.progress.has_experience(points);
    }

    /// See [`Progress::has_level`].
    pub(super) fn has_level(&mut self, class: Option<Class>, level: u8) {
        self.progress
            .has_level(class.map(|class| class as usize), level);
    }

    /// See [`Progress::begins_again`].
    pub(super) fn begins_again(&mut self, new: Class) -> Result<(), TooEarly> {
        self.progress.begins_again(new as usize)
    }

    /// One level more in this class for nothing, and which level it is now.
    pub(super) fn rises(&mut self, class: Class) -> u8 {
        self.progress.rises(class as usize)
    }

    /// The same for the experience that it takes.
    pub(super) fn earns_a_level(&mut self, class: Class) -> Result<u8, CannotRise> {
        self.progress.earns_a_level(class as usize)
    }

    /// A monster has other levels from now on, and is worth so much to whoever kills it.
    pub(super) fn is_another(&mut self, levels: Levels, experience: i64) {
        self.progress = Progress::new(experience, levels.0);
    }

    pub(super) fn has_learned_nothing(&mut self) {
        self.progress.loses_all();
    }

    /// A monster has the level of its file in this class as well: see [`World::takes_up`].
    pub(super) fn takes_up(&mut self, class: Class) {
        self.progress.takes_up(class as usize);
    }

    /// Whether it is the position of who is down.
    fn is_down(position: Coded<Position>) -> bool {
        position.number() <= Coded::from(Position::Stunned).number()
    }

    fn after_door(&self, by: i32) -> i32 {
        self.hit_points().saturating_sub(by.max(0)).max(0)
    }

    /// What a change begins with. Whoever lies there only as the file of the monster has it is up
    /// with the first one, unless something else keeps them down.
    fn before(&self, body: Body) -> life::Life {
        match self.as_made {
            Some(made) if Life::is_down(made) => life::Life::new(self.now.hit_points(), body),
            _ => self.now,
        }
    }

    /// Sit, rest, sleep, wake and mount set the visible position directly.
    /// They leave a saved wound for the next update.
    fn rests(&mut self, to: Seat) -> bool {
        if self.hit_points() < 1
            && !self.is_dead()
            && self.as_made.is_some_and(|shown| !Life::is_down(shown))
        {
            self.as_made = Some(to.position().into());
            true
        } else {
            self.takes(to.position())
        }
    }

    /// bring_to, including gets_up, lets the wound decide. A failed
    /// attempt to begin fighting leaves the position alone.
    fn takes(&mut self, position: Position) -> bool {
        let Some(now) = self.now.in_position(position) else {
            if self.hit_points() < 1 && position != Position::Fighting {
                self.as_made = None;
            }
            return false;
        };
        self.now = now;
        self.as_made = None;
        true
    }

    /// give_regens uses the position everybody sees. For somebody brought in
    /// standing with fewer than zero hit points, pay the difference out of the
    /// first gain before recovering from zero, with the same minimum of one.
    fn recover(&mut self, body: Body, mut gain: u64, most: i32) -> bool {
        if self.position().number() < Coded::from(Position::Stunned).number() {
            return false;
        }
        let mut before = self.before(body);
        if self.as_made.is_some() && before.hit_points() < 0 {
            gain = gain.saturating_sub(u64::from(before.hit_points().unsigned_abs()));
            before = before.adjusted(0, body);
        }
        before
            .recovered(gain, most, body)
            .map(|now| self.settle(now))
            .is_some()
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

/// What the last death took. A saved player has sixteen places for levels, including five
/// for classes that there are not. Outside these the server disregards the death.
pub(crate) fn before_death(death: &record::Death) -> Option<Before> {
    let class = usize::try_from(death.class).ok()?;
    (class < 16).then_some(Before {
        class,
        level: death.level,
        experience: death.experience.into(),
    })
}

/// The last death gives back its experience and one level, once.
fn gives_back(
    death: &mut Option<record::Death>,
    progress: &mut Progress,
    of_no_class: &mut [u8],
) -> bool {
    let Some(before) = death.as_ref().and_then(before_death) else {
        return false;
    };
    if let Some(spare) = before.class.checked_sub(Class::ALL.len()) {
        let Some(level) = of_no_class.get_mut(spare) else {
            return false;
        };
        *level = before.level;
    }
    progress.is_brought_back(before);
    *death = None;
    true
}

/// The same for somebody who is away. Only these three parts of their save can change.
pub(crate) fn undo_in_save(
    death: &mut Option<record::Death>,
    experience: &mut u32,
    levels: &mut [u8; 16],
) -> bool {
    let Some((of_classes, of_no_class)) = levels.split_first_chunk_mut() else {
        return false;
    };
    let mut progress = Progress::new((*experience).into(), *of_classes);
    if !gives_back(death, &mut progress, of_no_class) {
        return false;
    }
    *experience = progress.experience() as u32;
    *of_classes = progress.levels();
    true
}

/// Where somebody is who is not on their feet, and whom no wound holds down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Down {
    Sitting,
    Resting,
    Sleeping,
}

/// Only these positions can be taken directly. Starting a fight
/// requires hit points. Standing asks about wounds.
enum Seat {
    Ground(Down),
    Saddle,
}

impl Seat {
    fn position(self) -> Position {
        match self {
            Seat::Ground(down) => down.position(),
            Seat::Saddle => Position::Mounted,
        }
    }
}

pub(crate) fn upright(mounted: bool) -> Position {
    if mounted {
        Position::Mounted
    } else {
        Position::Standing
    }
}

impl Down {
    pub(crate) fn position(self) -> Position {
        match self {
            Down::Sitting => Position::Sitting,
            Down::Resting => Position::Resting,
            Down::Sleeping => Position::Sleeping,
        }
    }
}

/// Whoever is gone is not hurt and does not die, and whoever is dead does not die again.
impl World {
    /// They have less experience from now on, and somebody else has it. None, and nothing changes, if
    /// they do not have so much. No level goes with it.
    pub(in crate::world::live) fn gives_away(
        &mut self,
        who: CharacterId,
        experience: u32,
    ) -> Option<Given> {
        self.characters
            .get_mut(who)?
            .life
            .progress
            .gives(experience)
    }

    /// What they gave away is theirs again.
    pub(in crate::world::live) fn has_back(&mut self, who: CharacterId, given: Given) {
        if let Some(is) = self.characters.get_mut(who) {
            is.life.progress.has_back(given);
        }
    }

    /// Nothing is left of their experience. No level goes with it.
    pub(crate) fn has_no_experience(&mut self, who: CharacterId) {
        if let Some(is) = self.characters.get_mut(who) {
            is.life.progress.loses_all();
        }
    }

    /// Hit points are lost: the death that comes of it, if it does.
    pub fn hurt(&mut self, who: CharacterId, by: i32) -> Option<Death> {
        self.live(who, |life, body| life.wounded(by, body))
    }

    /// Both kinds of door in `hurt_by_door` leave at least zero. A player
    /// loaded standing can already have fewer. A wound of zero would
    /// preserve that old injury and might even issue a death.
    pub(crate) fn hurt_at_door(&mut self, who: CharacterId, by: i32) {
        if let Some(is) = self.character(who) {
            self.sets_hit_points(who, is.life().after_door(by));
        }
    }

    /// The same change of position without a wound, as after a dark cloud or a tornado.
    pub(crate) fn update_position(&mut self, who: CharacterId) {
        if let Some(is) = self.character(who) {
            self.sets_hit_points(who, is.life().hit_points());
        }
    }

    /// Poison takes hit points. Nobody dies of it, and nobody gets up or falls: see
    /// [`life::Life::drained`].
    pub fn drain_life(&mut self, who: CharacterId, by: i32) {
        if let Some(who) = self.characters.get_mut(who) {
            who.life.now = who.life.now.drained(by);
        }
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

    /// Set the exact number and the position that goes with it. Nobody dies by that.
    pub(crate) fn sets_hit_points(&mut self, who: CharacterId, points: i32) {
        let death = self.live(who, |life, body| {
            (life.adjusted(points, body), Outcome::Nothing)
        });
        debug_assert!(death.is_none(), "setting hit points ends no life");
    }

    /// A program says how many hit points somebody has. They get so many, or what is nearest to that
    /// of what they can have: how many it is now. None if they are gone or dead.
    pub fn give_hit_points(
        &mut self,
        who: CharacterId,
        asked: i64,
        now: UnixTime,
    ) -> Option<Living> {
        let points = Living::nearest(asked, self.most_hit_points(who, now));
        self.has_hit_points(who, points).then_some(points)
    }

    /// False if they are gone or dead.
    pub(crate) fn has_hit_points(&mut self, who: CharacterId, points: Living) -> bool {
        let lives = self
            .characters
            .get(who)
            .is_some_and(|who| !who.life.is_dead());
        let death = self.live(who, |life, body| {
            (life.given(points, body), Outcome::Nothing)
        });
        debug_assert!(death.is_none(), "nobody dies who gets hit points");
        lives
    }

    /// Time passes, which gives so much back. Afterwards nobody has more than `most`.
    /// Unlike [`World::heal`], it leaves nobody whom it helps without a hit point, and does not help
    /// everybody: false, and nothing changes, for who is gone or dead, and for who lies
    /// incapacitated or mortally wounded.
    pub fn recover(&mut self, who: CharacterId, given: u64, most: i32) -> bool {
        let body = self.body(who);
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        who.life.recover(body, given, most)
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
            if who.life.hit_points() < 1 {
                who.life.as_made = None;
            }
            return false;
        };
        who.life.now = now;
        who.life.as_made = None;
        true
    }

    /// Somebody is not on their feet any more, or was not. False if they cannot, for their wounds or
    /// because they are gone.
    pub fn goes_down(&mut self, who: CharacterId, to: Down) -> bool {
        self.take_position(who, to.position())
    }

    /// The posture commands in act.move.c set this position without asking
    /// about wounds, unlike a blow, spell or fall.
    pub(crate) fn settles_down(&mut self, who: CharacterId, to: Down) -> bool {
        self.characters
            .get_mut(who)
            .is_some_and(|who| who.life.rests(Seat::Ground(to)))
    }

    /// do_mount puts the rider in the saddle directly. Dismount asks
    /// about wounds, and still goes through [`World::take_position`].
    pub(in super::super) fn sits_on_mount(&mut self, rider: CharacterId) {
        if let Some(who) = self.characters.get_mut(rider) {
            who.life.rests(Seat::Saddle);
        }
    }

    /// The same for any position, for whoever sets up a scene for a test. In the game a fight, a mount and
    /// [`World::get_up`] say when somebody fights, rides or stands, and nothing else can: whoever is said to
    /// stand and has a mount cannot get off it. A rule of semguard keeps everybody else from this.
    pub fn take_position(&mut self, who: CharacterId, position: Position) -> bool {
        self.characters
            .get_mut(who)
            .is_some_and(|who| who.life.takes(position))
    }

    /// Somebody gains experience. None for monsters and gods, and for whoever is gone. A god has none of
    /// their trust in another shape, and learns there like everybody else. What they read, and that
    /// their file is written, comes with [`crate::learning`].
    #[must_use = "they read it, and their file has to be written"]
    pub fn learn(&mut self, who: CharacterId, by: i32) -> Option<Learned> {
        Some(self.learner(who)?.learns(by))
    }

    /// The same for healing somebody by so much. A monster gets it as well, without any limit but the one
    /// for a single time, and is worth more from then on to whoever kills it. None for it, as nobody reads
    /// that, and it has no file.
    #[must_use = "they read it, and their file has to be written"]
    pub(crate) fn learn_by_healing(&mut self, who: CharacterId, by: i32) -> Option<Learned> {
        if let Some(one) = self.characters.get_mut(who)
            && matches!(one.who, Who::Monster(_))
        {
            if !one.is_immortal() {
                one.life.progress.is_worth_more(by);
            }
            return None;
        }
        Some(self.learner(who)?.learns_by_healing(by))
    }

    /// Whoever has learned nothing yet, in any class, has this experience from now on. False for everybody
    /// else, who keeps theirs.
    #[must_use = "whoever has learned something gets nothing"]
    pub(crate) fn begins_with(&mut self, who: CharacterId, experience: i64) -> bool {
        let who = self.characters.get_mut(who);
        who.is_some_and(|who| who.life.progress.begins_with(experience))
    }

    /// Somebody loses experience, as for running away. False for monsters and gods, who keep theirs,
    /// and for whoever is gone.
    #[must_use = "their file has to be written"]
    pub(crate) fn forget(&mut self, who: CharacterId, by: i32) -> bool {
        let progress = self.learner(who);
        progress.map(|progress| progress.forgets(by)).is_some()
    }

    /// A program or the ring of the hero leaves so much experience to anybody, also to a monster and a god.
    /// Nobody gets any by it.
    pub fn is_robbed_of_experience(&mut self, who: CharacterId, to: i64) {
        if let Some(who) = self.characters.get_mut(who) {
            who.life.progress.is_robbed(to);
        }
    }

    /// Whoever is away for long learns a little each hour, until they have what the highest level needs.
    pub(crate) fn learns_by_waiting(&mut self, who: CharacterId) {
        if let Some(progress) = self.learner(who) {
            progress.waits();
        }
    }

    /// Of somebody who learns and forgets. It goes along with them from body to body.
    fn learner(&mut self, id: CharacterId) -> Option<&mut Progress> {
        self.player_of(id)?;
        let own = self.character(id)?.player();
        if own.is_some_and(|own| own.is_god()) {
            return None;
        }
        Some(&mut self.characters.get_mut(id)?.life.progress)
    }

    /// Both arena_die and raw_kill give one hit point, even when the
    /// zone has just seen another number on a player back from a shape.
    pub fn revive(&mut self, death: Settled) {
        let body = self.body(death.who);
        if let Some(who) = self.characters.get_mut(death.who) {
            who.life.settle(who.life.now.after_death(body));
        }
    }

    fn rises(&mut self, death: &Settled) {
        let body = self.body(death.who);
        if let Some(who) = self.characters.get_mut(death.who) {
            who.life.settle(who.life.now.risen(body));
        }
    }

    /// Whoever died is in their own body again, where they died. The shape is gone, and what has become
    /// of it is in [`Back`]. A monster that a god had borrowed has died itself, and the god is back in
    /// their own body. Nothing changes for anybody else.
    pub fn comes_home(&mut self, mut death: Settled) -> (AtHome, Option<Back>) {
        let died = death.who;
        let shown = death.points_for_return();
        let is_alone = self.who_is(died) == died && self.body_of(died) == died;
        if self.character(died).is_none() || is_alone {
            return (AtHome(death), None);
        }
        if self.whose(died) != died {
            // Whoever comes back out of a shape is not dead in their own body.
            self.rises(&death);
        }
        let (who, back) = self.come_back_to_die(&death, shown);
        (AtHome(Settled { who, ..death }), back)
    }

    /// The dead leave the game, with one hit point for the next time, and all that they had is in
    /// their corpse: [`World::comes_home`], [`World::loses_by_dying`], [`World::lay_out`] and
    /// [`World::let_go`], if nobody reads anything of it in between. No save is asked for, so in the
    /// game this is for nobody. None if they died in another world than this.
    pub fn bury(
        &mut self,
        death: Settled,
        corpse: Item,
        random: &mut impl Random,
    ) -> Option<Buried> {
        let (death, back) = self.comes_home(death);
        let lost = self.loses_by_dying(death);
        let hours = corpse.hours();
        let laid = self.lay_out(lost, corpse, hours, random)?;
        let (corpse, taken_to) = (laid.corpse, laid.taken_to);
        let (character, left) = self.extract_unsaved(laid.who, Things::Go).ok()?;
        Some(Buried {
            character,
            back,
            money: left.money,
            corpse,
            taken_to,
            followers: left.followers,
            rider: left.rider,
            ends: left.ends,
        })
    }

    /// A player has less experience after a death, and a resurrection can give back what they had
    /// before. They are called what they are again, whatever title they had taken. For monsters, gods
    /// and beginners nothing changes. Nobody holds anything against the dead.
    pub fn loses_by_dying(&mut self, AtHome(death): AtHome) -> Lost {
        self.is_forgiven(death.who);
        if let Some(who) = self.characters.get_mut(death.who)
            && let Who::Player(_, player) = &mut who.who
            && let Some(before) = who.life.progress.dies()
        {
            player.learned.death = Some(record::Death {
                class: before.class as i8,
                level: before.level,
                experience: before.experience as u32,
            });
            self.takes_title(death.who);
        }
        Lost(death)
    }

    /// What their last death took from a player is theirs again: the experience, and the level of one
    /// class. That is so once for each death. False if nothing is left of one, as for whoever is no
    /// player.
    pub(crate) fn undo_the_last_death(&mut self, who: CharacterId) -> bool {
        let Some(who) = self.characters.get_mut(who) else {
            return false;
        };
        let Who::Player(_, player) = &mut who.who else {
            return false;
        };
        gives_back(
            &mut player.learned.death,
            &mut who.life.progress,
            &mut player.learned.of_no_class,
        )
    }

    /// Whoever has brought somebody back from the dead lies there stunned, with one hit point, and one
    /// of mana and of movement.
    pub(crate) fn gives_all_strength(&mut self, who: CharacterId) {
        self.has_energy(who, Energy::new(1, 1));
        self.has_hit_points(who, Living::nearest(1, 1));
        self.stun(who);
    }

    /// A god has ended them, and they pay nothing for it. Whoever held something against them does so
    /// still.
    pub fn loses_nothing(&mut self, AtHome(death): AtHome) -> Lost {
        Lost(death)
    }

    /// A player is called what they are, whatever title they had taken: `set_title`.
    pub(super) fn takes_title(&mut self, who: CharacterId) {
        let numbers = self.numbers_of(who);
        let is_woman = numbers.is_some_and(|numbers| numbers.is_woman());
        if let Some(who) = self.characters.get_mut(who)
            && let Who::Player(_, player) = &mut who.who
        {
            let race = race::name(who.traits.race);
            let title = format!("the {race} {}", who.life.levels().titles(is_woman));
            player.title = Some(LongText::cut(title.as_bytes()).0);
        }
    }

    /// All that the dead had is in their corpse, and they have one hit point. The corpse of a player up
    /// to [`LAST_FOR_THE_MORGUE`] is taken away, as after [`Settled::for_the_morgue`], and all others
    /// lie where they died. The gold of a player up to [`LAST_WITH_A_BANK`] goes to their bank, and
    /// only what that has no room for is in the corpse.
    ///
    /// Whoever died in no room and is not taken away leaves no corpse, and what they had goes with
    /// them. If no corpse can come, what they had lies there without one. None if they are gone.
    ///
    /// The corpse has its hours from here on, so whoever makes a copy finds them. They
    /// [begin to pass](World::perishes_in) later.
    pub fn lay_out(
        &mut self,
        Lost(death): Lost,
        corpse: Item,
        hours: i32,
        random: &mut impl Random,
    ) -> Option<LaidOut> {
        let (who, for_the_morgue) = (death.who, death.for_the_morgue);
        self.character(who)?;
        self.revive(death);
        let taken_to = self.is_taken_to(who, for_the_morgue);
        let corpse = self.places_remains(who, corpse, hours, taken_to, random);
        Some(LaidOut {
            who,
            corpse,
            taken_to,
        })
    }

    /// A living monster about to be extracted. Neither a death nor a
    /// player, even in a shape, can take this way out.
    pub(crate) fn leaves_remains(
        &mut self,
        who: CharacterId,
        corpse: Item,
        hours: i32,
        random: &mut impl Random,
    ) -> Result<Option<ItemId>, CannotLeave> {
        self.may_be_taken(who)?;
        Ok(self.places_remains(who, corpse, hours, None, random))
    }

    fn places_remains(
        &mut self,
        who: CharacterId,
        mut corpse: Item,
        hours: i32,
        taken_to: Option<RoomId>,
        random: &mut impl Random,
    ) -> Option<ItemId> {
        corpse.has_hours(hours);
        let lies = taken_to.or(self.room_of(who)).map(Place::Room);
        let corpse = lies.and_then(|floor| self.add_item(corpse, floor).ok());
        let into = corpse.map(Place::Inside).or(lies);
        let of_the_dead = self.character(who)?;
        if of_the_dead.is_player() && of_the_dead.life.level() <= LAST_WITH_A_BANK {
            self.bring_to_the_bank(who);
        }
        let in_hand = Purse::Hand(who);
        let coins = self.gold_in(in_hand).unwrap_or_default() as u32;
        if let (Some(into), Some(coins)) = (into, Coins::new(coins)) {
            let pile = self.new_pile(in_hand, coins, into, random);
            debug_assert!(pile.is_ok(), "it is all that they had");
        }
        if let Some(into) = into {
            let given = self.hand_over(&[who], into);
            debug_assert!(
                given.is_ok(),
                "the corpse is new, and in nothing that they have"
            );
        }
        corpse
    }

    /// All that somebody had lies where they are, and they are about to leave the game as they are:
    /// `StuffToRoom`. None if they are gone or either body has a pending death.
    pub fn lay_down(&mut self, who: CharacterId) -> Option<LaidOut> {
        self.living_bodies(who).ok()?;
        self.drops_all(who);
        Some(LaidOut {
            who,
            corpse: None,
            taken_to: None,
        })
    }

    /// Whoever died is out of the game, with whatever they got since. A player has to be saved, as
    /// they are without what is in their corpse, or [`starts_again`](World::starts_again).
    pub fn let_go(
        &mut self,
        laid: LaidOut,
        saved: Option<Installed>,
    ) -> Result<(Character, Left), CannotLeave> {
        match saved {
            Some(saved) => self.extract_saved(laid.who, saved),
            None => self.extract_character(laid.who, Things::Go),
        }
    }

    /// Whoever died is in the game again and has nothing, because nobody could write their file: what
    /// is written there is what they had before, and that is in the corpse now. They stand where they
    /// died, and nobody hunts or fights them. Whoever would read that a fight is over does so before,
    /// while they lie there: what comes back is whoever has not. A later death
    /// still waiting to be settled prevents the return.
    pub fn starts_again(&mut self, laid: LaidOut) -> Result<EndsWithThem, CannotLeave> {
        let who = laid.ready(self)?;
        if self
            .character(who)
            .is_some_and(|is| is.life.hit_points() < 1)
        {
            self.has_hit_points(who, Living::nearest(1, 1));
        }
        self.is_as_born(who);
        self.is_hunted_no_more(who);
        let rooms = self.end_rites(who);
        let (attackers, too_few) = self.is_let_alone(who);
        let ends = EndsWithThem {
            rooms,
            attackers,
            too_few,
        };
        self.take_position(who, Position::Standing);
        Ok(ends)
    }

    /// The room to which a demon takes the corpse of somebody. None if it lies where they died.
    fn is_taken_to(&self, who: CharacterId, for_the_morgue: bool) -> Option<RoomId> {
        let is = self.character(who)?;
        let is_low = is.life.level() <= LAST_FOR_THE_MORGUE;
        if !is.is_player() || !(is_low || for_the_morgue) {
            return None;
        }
        let mut rooms = [MORGUE].into_iter().chain(INSTEAD);
        rooms.find_map(|room| self.find_room(room))
    }

    /// Whether somebody notices what happens around them: `AWAKE`. A number above all positions
    /// that have a name counts as one of somebody awake. Nobody does who is gone.
    pub fn is_awake(&self, who: CharacterId) -> bool {
        self.awake_during(who, LastWords::NONE)
    }

    /// The position shown for a last speech also counts for hearing a room act.
    /// Paralysis still keeps even a standing speaker from hearing.
    pub(crate) fn awake_during(&self, who: CharacterId, words: LastWords<'_, CharacterId>) -> bool {
        let (Some(is), Some(flags)) = (self.character(who), self.flags_of(who)) else {
            return false;
        };
        words.awake(who, is.life.position(), flags.affected)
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
        to.life.progress = match to.player() {
            Some(_) => life.progress.comes_home(to.life.progress),
            None => life.progress,
        };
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
                let attacked_first = self.is_aggressor(who);
                let too_few = self.disarm(who);
                Some(Death {
                    who,
                    attacked_first,
                    too_few,
                })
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

#[cfg(kani)]
mod proofs {
    use super::*;

    impl Settled {
        pub(crate) fn at_zone_for_proof(
            speaker: Option<Speech>,
            now: UnixTime,
            stays: bool,
        ) -> (Self, Option<(Living, UnixTime)>) {
            let died = Death {
                who: CharacterId::for_proof(),
                attacked_first: kani::any(),
                too_few: kani::any(),
            };
            let mut settled = died.unrewarded().after_words(speaker, now);
            if kani::any() {
                settled = settled.for_the_morgue();
            }
            let sent = if stays {
                None
            } else {
                settled.points_for_return()
            };
            (settled, sent)
        }
    }

    // The output of one rules call is the input of the next, even when
    // the body initially showed the position written in the monster file.
    fn between_changes(
        mut who: Life,
        next: life::Life,
        body: Body,
        keep: impl FnOnce(&mut Life, life::Life),
    ) {
        kani::cover!(
            next.is_dead()
                && next.hit_points() == 1
                && who.as_made == Some(Position::Stunned.into())
        );
        keep(&mut who, next);
        let later = who.before(body);
        if next.is_dead() {
            let (_, second) = later.ended();
            assert!(second == Outcome::Nothing, "a second death was issued");
        }
        assert!(later == next);
        assert!(who.hit_points() == next.hit_points());
        assert!(who.is_dead() == next.is_dead());
    }

    #[kani::proof]
    fn the_next_change_begins_at_the_settled_life() {
        let next = life::Life::any_for_proof();
        let body = Body {
            mounted: kani::any(),
            paralysed: kani::any(),
        };
        let who = Life {
            now: life::Life::any_for_proof(),
            as_made: kani::any::<bool>().then(|| Coded::from_number(kani::any())),
            progress: Progress::new(0, Levels::default().0),
        };
        kani::cover!(who.as_made.is_none() && next.hit_points() < 0 && !next.is_dead());
        kani::cover!(who.as_made == Some(Coded::from_number(10)) && body.mounted);
        between_changes(who, next, body, Life::settle);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_file_position_that_issues_another_death_is_noticed() {
        let who = Life::new(1, Position::Stunned.into(), 0, Levels::default());
        let (pending, _) = who.before(Life::FREE).ended();
        between_changes(who, pending, Life::FREE, |who, next| {
            let shown = who.as_made;
            who.settle(next);
            // Wrong: keep the file position whenever hit points remain.
            if next.hit_points() > 0 {
                who.as_made = shown;
            }
        });
    }

    #[kani::proof]
    fn a_door_leaves_at_least_zero() {
        let saved: i32 = kani::any();
        let by: i32 = kani::any();
        let who = Life::from_save(saved, 0, Levels::default());
        kani::cover!(saved < -10 && by == 20);
        kani::cover!(saved > by && by == 5);
        let left = who.after_door(by);
        let expected = i64::from(saved) - i64::from(by).max(0);
        assert_eq!(i64::from(left), expected.max(0));
    }

    #[kani::proof]
    fn a_player_from_a_save_stands_until_the_first_change() {
        let saved: i32 = kani::any();
        let mut who = Life::from_save(saved, 0, Levels::default());
        assert_eq!(who.hit_points(), saved);
        assert!(who.position() == Position::Standing.into());
        assert!(!who.is_dead());
        if saved < 1 {
            assert!(!who.takes(Position::Fighting));
            assert!(who.position() == Position::Standing.into());
            let mut riding = who;
            assert!(riding.rests(Seat::Saddle));
            assert!(riding.position() == Position::Mounted.into());
            assert_eq!(riding.hit_points(), saved);
            assert!(!riding.takes(Position::Standing));
            assert!(Life::is_down(riding.position()) && !riding.is_dead());
            assert!(who.rests(Seat::Ground(Down::Sitting)));
            assert!(who.position() == Position::Sitting.into());
            assert_eq!(who.hit_points(), saved);
            let mut up = who;
            assert!(!up.takes(Position::Standing));
            assert!(Life::is_down(up.position()) && !up.is_dead());
            assert_eq!(up.hit_points(), saved);
        }
        let gain: u64 = kani::any();
        let most: i32 = kani::any();
        kani::cover!(saved == 0 && gain == 0);
        kani::cover!(saved < -10 && gain == 20 && most > 20);
        assert!(who.recover(Life::FREE, gain, most));
        assert_eq!(who.hit_points(), life::restored(saved, gain, most).max(1));
        assert!(!who.is_dead());
    }

    /// One place chosen freely tells it for every place of the save, also beyond the last class.
    fn restores_once(
        restore: impl Fn(&mut Option<record::Death>, &mut u32, &mut [u8; 16]) -> bool,
    ) {
        let class: i8 = kani::any();
        let level = kani::any();
        let experience = kani::any();
        let mut death = Some(record::Death {
            class,
            level,
            experience,
        });
        let original = death.clone();
        let mut levels: [u8; 16] = kani::any();
        let mut points = kani::any();
        let at: usize = kani::any();
        kani::assume(at < levels.len());
        let had = (points, levels[at]);
        let valid = (0..16).contains(&class);
        let same = at as i8 == class;
        kani::cover!(same && at < Class::ALL.len() && level != had.1, "a class");
        kani::cover!(
            same && at >= Class::ALL.len() && level != had.1,
            "a spare place"
        );
        kani::cover!(class < 0, "a negative number");
        kani::cover!(class >= 16, "past the last place");
        assert_eq!(restore(&mut death, &mut points, &mut levels), valid);
        let expected = if valid { None } else { original };
        assert_eq!(death, expected);
        assert_eq!(points, if valid { experience } else { had.0 });
        assert_eq!(levels[at], if same { level } else { had.1 });
        let restored = (points, levels[at]);
        assert!(!restore(&mut death, &mut points, &mut levels));
        assert_eq!((points, levels[at]), restored);
        assert_eq!(death, expected);
    }

    #[kani::proof]
    fn one_death_gives_back_one_level_once() {
        restores_once(undo_in_save);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_death_that_stays_on_the_record_is_noticed() {
        restores_once(|death, points, levels| undo_in_save(&mut death.clone(), points, levels));
    }
}
