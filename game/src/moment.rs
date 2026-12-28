//! Who is in the game at this moment, as a value that is gone when the moment is.
//!
//! Whoever keeps a character or an item keeps its handle, which finds what it was made for or
//! nothing. What is left to forget is to ask, after somebody was struck, or has done something that
//! started who knows what. So whatever needs somebody who is there takes a [`Here`], which only the
//! question gives. It is good for one [`Moment`]:
//!
//! ```
//! use game::moment::{Holds, Moment};
//! fn twice<W: Holds<u32>>(world: &W, moment: &mut Moment, who: u32) {
//!     let _strikes = moment.last(world, who);
//!     // They may be gone since.
//!     let Some(here) = moment.here(world, who) else { return };
//!     assert_eq!(here.id(), who);
//! }
//! ```
//!
//! Something that can make anybody leave takes a [`Last`], which is only there when the moment is
//! over. Nobody of that moment can be used behind it:
//!
//! ```compile_fail,E0502
//! use game::moment::{Holds, Moment};
//! fn once<W: Holds<u32>>(world: &W, moment: &mut Moment, who: u32) {
//!     let Some(here) = moment.here(world, who) else { return };
//!     let _strikes = moment.last(world, who);
//!     assert_eq!(here.id(), who);
//! }
//! ```
//!
//! # For a part of the game that does one thing after the other
//!
//! - It has one [`Moment`], beside the world that it changes, and hands both on to whatever it calls
//!   that can make somebody leave.
//! - Between two things that it does it keeps handles: [`Here::id`].
//! - A function that needs somebody, and cannot make anybody leave, takes a [`Here`]. One that can
//!   takes a [`Last`].
//! - One that lets somebody do something of their own takes an [`Acting`].

use std::cell::Cell;
use std::marker::PhantomData;

use rules::life::Living;
use rules::position::Position;

use crate::world::code::Coded;
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, ItemId, Settled, World};

/// Whatever knows whether somebody or something is in the game: the world.
pub trait Holds<T> {
    fn holds(&self, id: T) -> bool;
}

impl Holds<CharacterId> for World {
    fn holds(&self, id: CharacterId) -> bool {
        self.character(id).is_some()
    }
}

impl Holds<ItemId> for World {
    fn holds(&self, id: ItemId) -> bool {
        self.item(id).is_some()
    }
}

/// Whatever knows who has died, too.
pub trait Deaths<T>: Holds<T> {
    /// What shows that somebody has died and that the rest of the game is still being told. There is
    /// one for each death, as long as they lie where they fell.
    type Death;

    fn who_died(&self, death: &Self::Death) -> T;
    fn is_dead(&self, id: T) -> bool;
}

impl Deaths<CharacterId> for World {
    type Death = Settled;

    fn who_died(&self, death: &Settled) -> CharacterId {
        death.who()
    }

    fn is_dead(&self, id: CharacterId) -> bool {
        self.character(id).is_some_and(|who| who.life().is_dead())
    }
}

/// A monster stands for its last words, without coming back to life.
pub const AT_DEATH: Position = Position::Standing;

/// Only a monster that stood for a program can still be standing when
/// the zone speaks. It may have stood without being given hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Standing(Option<Living>);

impl Standing {
    pub(crate) fn points(self) -> Option<Living> {
        self.0
    }
}

/// From the first program of a killing until the last. Both languages
/// see the same number of hit points. It never changes the life that ended.
pub struct WhileDying<'a, D = Settled> {
    pub death: &'a D,
    speaker: Cell<Option<Standing>>,
}

impl<'a, D> WhileDying<'a, D> {
    pub(crate) fn new(death: &'a D) -> Self {
        Self::with_speaker(death, None)
    }

    fn with_speaker(death: &'a D, speaker: Option<Standing>) -> Self {
        Self {
            death,
            speaker: Cell::new(speaker),
        }
    }

    pub(crate) fn finish(self) -> Option<Standing> {
        self.speaker.into_inner()
    }
}

impl<'a> WhileDying<'a> {
    /// The shape still speaks as its followers part. Coming out of it consumes
    /// its last words. A shape that remains can still speak to the zone.
    pub(crate) fn from_speech(death: &'a Settled) -> Self {
        Self::with_speaker(death, death.speaker())
    }
}

/// What a program can see during a death. A reply can start another death.
/// The speakers outside it still stand. This cannot let anyone act.
#[derive(Clone, Copy)]
pub struct LastWords<'a, T> {
    speaker: Option<(T, &'a Cell<Option<Standing>>)>,
    outside: Option<&'a LastWords<'a, T>>,
}

impl<T: Copy + Eq> LastWords<'_, T> {
    pub const NONE: Self = Self {
        speaker: None,
        outside: None,
    };

    pub fn inside<'a, W: Deaths<T> + ?Sized>(
        &'a self,
        world: &W,
        during: &'a WhileDying<'_, W::Death>,
    ) -> LastWords<'a, T> {
        LastWords {
            speaker: Some((world.who_died(during.death), &during.speaker)),
            outside: Some(self),
        }
    }

    pub fn rises<W: Deaths<T> + ?Sized>(&mut self, world: &W, death: &W::Death) {
        if let Some((who, speaker)) = self.speaker
            && who == world.who_died(death)
            && speaker.get().is_none()
        {
            speaker.set(Some(Standing(None)));
        }
    }

    fn shown(&self, who: T) -> Option<&Cell<Option<Standing>>> {
        let mut next = Some(self);
        while let Some(words) = next {
            if let Some((speaker, points)) = words.speaker
                && speaker == who
                && points.get().is_some()
            {
                return Some(points);
            }
            next = words.outside;
        }
        None
    }

    pub fn position(&self, who: T) -> Option<Position> {
        self.shown(who).map(|_| AT_DEATH)
    }

    /// The position of a speaker counts when a room hears an act.
    pub(crate) fn awake(&self, who: T, now: Coded<Position>, affected: AffectFlags) -> bool {
        let position = self.position(who).map_or(now, Coded::from);
        position.is_above(Position::Sleeping) && !affected.has(AffectFlags::PARALYSIS)
    }

    pub fn hit_points(&self, who: T) -> Option<i32> {
        self.shown(who)?.get()?.points().map(Living::points)
    }

    /// Only the standing speaker gets a number for the rest of the programs.
    /// For anybody else the request still goes to the world.
    pub fn gives(&self, who: T, asked: i64, most: impl FnOnce() -> i32) -> bool {
        let Some(points) = self.shown(who) else {
            return false;
        };
        points.set(Some(Standing(Some(Living::nearest(asked, most())))));
        true
    }
}

/// As long as nobody can leave. It ends with each [`Moment::last`].
#[derive(Debug)]
pub struct Moment(());

/// Somebody or something that is in the game at this moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Here<'moment, T> {
    id: T,
    moment: PhantomData<&'moment Moment>,
}

/// Somebody who is in the game, for one thing that can make anybody leave.
#[derive(Debug)]
pub struct Last<'moment, T> {
    id: T,
    moment: &'moment mut Moment,
}

/// Somebody who does something of their own, such as a command.
///
/// Nobody who is dead can, but for one time: a monster has last words, a last spell, or something to
/// give away, while its death is still being told. Whoever lets them do it shows that death, and
/// whoever does it for them has to look which of the two it is. Only [`Moment::acting`] makes one,
/// so nobody can take the dead for alive:
///
/// ```compile_fail,E0451
/// use game::moment::{Acting, Alive, Last};
/// use game::world::live::{CharacterId, Settled};
/// fn alive<'a>(who: Last<'a, CharacterId>) -> Acting<'a, CharacterId, Settled> {
///     Acting::Lives(Alive { who })
/// }
/// ```
#[derive(Debug)]
pub enum Acting<'moment, T, D> {
    Lives(Alive<'moment, T>),
    Dies(Dying<'moment, T, D>),
}

/// Somebody who is there and not dead.
#[derive(Debug)]
pub struct Alive<'moment, T> {
    who: Last<'moment, T>,
}

/// Somebody whose death is still being told.
#[derive(Debug)]
pub struct Dying<'moment, T, D> {
    who: Last<'moment, T>,
    death: &'moment D,
}

impl Moment {
    /// There is one at a time. Only whoever starts something out of nothing begins one: the loop of
    /// the server, and a test. Whoever was handed one hands that on.
    pub fn begins() -> Moment {
        Moment(())
    }

    /// None if they are gone.
    pub fn here<T: Copy>(&self, world: &(impl Holds<T> + ?Sized), id: T) -> Option<Here<'_, T>> {
        world.holds(id).then_some(Here {
            id,
            moment: PhantomData,
        })
    }

    /// The same, and this moment is over.
    pub fn last<T: Copy>(
        &mut self,
        world: &(impl Holds<T> + ?Sized),
        id: T,
    ) -> Option<Last<'_, T>> {
        world.holds(id).then_some(Last { id, moment: self })
    }

    /// The same for somebody who does something. If it is about a death, `death` is that, and whoever
    /// has died in it can do something, too. Of all others none can who is dead.
    pub fn acting<'a, T: Copy + Eq, W: Deaths<T> + ?Sized>(
        &'a mut self,
        world: &W,
        id: T,
        death: Option<&'a W::Death>,
    ) -> Option<Acting<'a, T, W::Death>> {
        let who = self.last(world, id)?;
        match death.filter(|death| world.who_died(death) == id) {
            Some(death) => Some(Acting::Dies(Dying { who, death })),
            None => (!world.is_dead(id)).then_some(Acting::Lives(Alive { who })),
        }
    }
}

impl<T, D> Acting<'_, T, D> {
    /// How they stand there, for whatever takes a better position than one that somebody is in: who
    /// dies stands for as long as it lasts.
    pub fn position(&self, now: Option<Position>) -> Option<Position> {
        match self {
            Acting::Lives(_) => now,
            Acting::Dies(_) => Some(AT_DEATH),
        }
    }
}

impl<'moment, T: Copy> Alive<'moment, T> {
    pub fn id(&self) -> T {
        self.who.id
    }

    /// See [`Last::begins`].
    pub fn begins(self) -> (T, &'moment mut Moment) {
        self.who.begins()
    }
}

impl<'moment, T: Copy, D> Dying<'moment, T, D> {
    pub fn id(&self) -> T {
        self.who.id
    }

    /// See [`Last::begins`].
    pub fn begins(self) -> (T, &'moment mut Moment) {
        self.who.begins()
    }

    /// For what is only done with the dead, such as to leave the game without a corpse.
    pub fn death(&self) -> &D {
        self.death
    }
}

impl<T: Copy> Here<'_, T> {
    /// To keep, or to compare.
    pub fn id(self) -> T {
        self.id
    }
}

impl<'moment, T: Copy> Last<'moment, T> {
    pub fn id(&self) -> T {
        self.id
    }

    /// To do it: who it is, and the moment in which it happens, for whatever that starts.
    pub fn begins(self) -> (T, &'moment mut Moment) {
        (self.id, self.moment)
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Acting, AffectFlags, Coded, Deaths, Holds, LastWords, Moment, WhileDying};
    use rules::life::Living;
    use rules::position::Position;

    /// What a world says of the one who is asked for.
    struct OfOne {
        is_there: bool,
        is_dead: bool,
    }

    impl Holds<u8> for OfOne {
        fn holds(&self, _: u8) -> bool {
            self.is_there
        }
    }

    impl Deaths<u8> for OfOne {
        type Death = u8;

        fn who_died(&self, death: &u8) -> u8 {
            *death
        }

        fn is_dead(&self, _: u8) -> bool {
            self.is_dead
        }
    }

    /// Whoever lives does what they do as they are. Whoever is dead does nothing, but for whoever
    /// this death is of, who stands meanwhile.
    #[kani::proof]
    #[kani::unwind(5)]
    fn only_a_death_that_is_told_has_last_words() {
        let world = OfOne {
            is_there: kani::any(),
            is_dead: kani::any(),
        };
        let (who, died): (u8, u8) = (kani::any(), kani::any());
        let death = kani::any::<bool>().then_some(&died);
        let now = kani::any::<bool>().then_some(Position::Sleeping);
        let mut moment = Moment::begins();
        let acting = moment.acting(&world, who, death);
        let position = acting.as_ref().map(|acting| acting.position(now));
        let is_theirs = death == Some(&who);
        match acting {
            None => {
                kani::cover!(
                    world.is_there && death.is_some(),
                    "the death of somebody else"
                );
                assert!(!world.is_there || world.is_dead && !is_theirs);
            }
            Some(Acting::Lives(alive)) => {
                kani::cover!(death.is_some(), "whoever killed them");
                assert!(world.is_there && !world.is_dead && !is_theirs);
                assert!(alive.id() == who && position == Some(now));
            }
            Some(Acting::Dies(dying)) => {
                assert!(world.is_there && is_theirs);
                assert!(dying.id() == who && *dying.death() == who);
                assert!(position == Some(Some(Position::Standing)));
                let none = LastWords::NONE;
                let during = WhileDying::new(dying.death());
                let mut first = none.inside(&world, &during);
                assert!(!first.gives(who, 1, || 1));
                first.rises(&world, dying.death());
                assert!(first.hit_points(who).is_none());
                let (also, seen): (u8, u8) = (kani::any(), kani::any());
                let other = WhileDying::new(&also);
                let mut reply = first.inside(&world, &other);
                assert_eq!(
                    reply.position(seen),
                    (seen == who).then_some(Position::Standing)
                );
                reply.rises(&world, &also);
                let both = seen == who || seen == also;
                assert_eq!(reply.position(seen), both.then_some(Position::Standing));
                assert_eq!(
                    first.position(seen),
                    (seen == who).then_some(Position::Standing)
                );
                assert!(none.position(seen).is_none());
                // AWAKE in utils.h, with POSITION_SLEEPING and AFF_PARALYSIS from structs.h.
                let now = Coded::from_number(kani::any());
                let signs = AffectFlags(kani::any());
                let free = signs.0 & 0x4000 == 0;
                let up = now.number() > 4;
                assert_eq!(none.awake(seen, now, signs), up && free);
                assert_eq!(first.awake(seen, now, signs), (up || seen == who) && free);
                assert_eq!(reply.awake(seen, now, signs), (up || both) && free);
                kani::cover!(both && !up && !free, "a paralysed speaker");
                kani::cover!(seen == who && who != also && !up && free, "the outer voice");
                if who != also {
                    let (asked, most) = (kani::any(), kani::any());
                    let shown = Living::nearest(asked, most).points();
                    assert!(reply.gives(also, 2, || 2));
                    assert_eq!(reply.gives(seen, asked, || most), both);
                    let left = (seen == who).then_some(shown);
                    assert_eq!(first.hit_points(who), left);
                    assert!(first.hit_points(also).is_none());
                    let inner = if seen == also { shown } else { 2 };
                    assert_eq!(reply.hit_points(also), Some(inner));
                    // The other language sees what the first one left.
                    let mut next = none.inside(&world, &during);
                    next.rises(&world, dying.death());
                    assert_eq!(next.hit_points(who), left);
                    assert!(none.hit_points(seen).is_none());
                    // Even the same character's next death starts afresh.
                    let new = WhileDying::new(dying.death());
                    let mut later = none.inside(&world, &new);
                    later.rises(&world, dying.death());
                    assert!(later.hit_points(who).is_none());
                    assert!(new.finish().unwrap().points().is_none());
                    assert_eq!(other.finish().unwrap().points().unwrap().points(), inner);
                    // An item taken before the return has a program too.
                    let removed = none.inside(&world, &during);
                    assert_eq!(removed.position(who), Some(super::AT_DEATH));
                    assert_eq!(removed.position(also), None);
                    assert_eq!(removed.hit_points(who), left);
                    assert!(removed.hit_points(also).is_none());
                    let take: bool = kani::any();
                    let left = if take {
                        assert!(removed.gives(who, 7, || 7));
                        Some(7)
                    } else {
                        left
                    };
                    let speaker = during.finish();
                    assert_eq!(speaker.unwrap().points().map(Living::points), left);

                    // The zone can ask again only if the same shape remains.
                    let stays: bool = kani::any();
                    let now = crate::calendar::UnixTime(kani::any());
                    let (death, sent) = super::Settled::at_zone_for_proof(speaker, now, stays);
                    let remaining = WhileDying::from_speech(&death).finish();
                    assert_eq!(remaining, if stays { speaker } else { None });
                    assert_eq!(
                        sent.map(|(points, time)| (points.points(), time)),
                        left.filter(|_| !stays).map(|points| (points, now))
                    );
                    let at_zone = WhileDying::with_speaker(dying.death(), remaining);
                    let zone = none.inside(&world, &at_zone);
                    assert_eq!(zone.hit_points(who), left.filter(|_| stays));
                    assert_eq!(zone.gives(who, 7, || 7), stays);
                    assert_eq!(zone.hit_points(who), stays.then_some(7));
                    assert!(zone.hit_points(also).is_none());
                    assert!(none.hit_points(who).is_none());
                    kani::cover!(stays && seen == who, "the flag field");
                    kani::cover!(!stays && seen == who, "back in their own body");
                }
                kani::cover!(who != also && seen == who, "the first speaker");
                kani::cover!(who != also && seen == also, "the second speaker");
                kani::cover!(!both, "a witness");
            }
        }
    }
}
