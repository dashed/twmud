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

use std::marker::PhantomData;

use rules::position::Position;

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

/// What a program can see during a death. A reply can start another death.
/// The speakers outside it still stand. This cannot let anyone act.
#[derive(Clone, Copy)]
pub struct LastWords<'a, T> {
    speaker: Option<T>,
    outside: Option<&'a LastWords<'a, T>>,
}

impl<T: Copy + Eq> LastWords<'_, T> {
    pub const NONE: Self = Self {
        speaker: None,
        outside: None,
    };

    pub fn inside(&self) -> LastWords<'_, T> {
        LastWords {
            speaker: None,
            outside: Some(self),
        }
    }

    pub fn rises<W: Deaths<T> + ?Sized>(&mut self, world: &W, death: &W::Death) {
        self.speaker = Some(world.who_died(death));
    }

    pub fn position(&self, who: T) -> Option<Position> {
        let mut next = Some(self);
        while let Some(words) = next {
            if words.speaker == Some(who) {
                return Some(AT_DEATH);
            }
            next = words.outside;
        }
        None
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
    use super::{Acting, Deaths, Holds, LastWords, Moment};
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
                let mut first = none.inside();
                first.rises(&world, dying.death());
                let (also, seen): (u8, u8) = (kani::any(), kani::any());
                let mut reply = first.inside();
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
                kani::cover!(who != also && seen == who, "the first speaker");
                kani::cover!(who != also && seen == also, "the second speaker");
                kani::cover!(!both, "a witness");
            }
        }
    }
}
