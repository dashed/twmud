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
use crate::world::live::{CharacterId, Down, ItemId, Settled, World, life};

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

/// Only a monster that stood for a program has a pose of its own for
/// the rest of the death. It may stand without being given hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Speech {
    position: Position,
    points: Option<Living>,
}

impl Speech {
    pub(crate) fn points(self) -> Option<Living> {
        self.points
    }
}

/// From the first program of a killing until the last. Both languages
/// see the same number of hit points. It never changes the life that ended.
pub struct WhileDying<'a, D = Settled> {
    pub death: &'a D,
    speaker: Cell<Option<Speech>>,
}

impl<'a, D> WhileDying<'a, D> {
    pub(crate) fn new(death: &'a D) -> Self {
        Self::with_speaker(death, None)
    }

    fn with_speaker(death: &'a D, speaker: Option<Speech>) -> Self {
        Self {
            death,
            speaker: Cell::new(speaker),
        }
    }

    /// A monster can greet a visitor or answer a spell in its last program.
    /// Only that monster can take its death into its own reply. The
    /// interpreter still checks who does each command, including DoWith.
    pub(crate) fn answering<T: Copy + Eq>(
        &self,
        world: &(impl Deaths<T, Death = D> + ?Sized),
        owner: Here<'_, T>,
    ) -> Option<&D> {
        let who = owner.id();
        (who == world.who_died(self.death) && world.is_dead(who) && self.speaker.get().is_some())
            .then_some(self.death)
    }

    pub(crate) fn finish(self) -> Option<Speech> {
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

/// The pose and hit points other people can read. Neither gives permission to act.
pub(crate) struct Reported {
    pub position: Coded<Position>,
    pub hit_points: i32,
}

/// What a program can see during a death. A reply can start another death.
/// The speakers outside it keep their positions. This cannot let anyone act.
#[derive(Clone, Copy)]
pub struct LastWords<'a, T> {
    speaker: Option<(T, &'a Cell<Option<Speech>>)>,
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
        {
            // Each death_prog starts standing, even after another one sat down.
            speaker.set(Some(Speech {
                position: Position::Standing,
                points: speaker.get().and_then(Speech::points),
            }));
        }
    }

    fn shown(&self, who: T) -> Option<&Cell<Option<Speech>>> {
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
        Some(self.shown(who)?.get()?.position)
    }

    /// The command already has to be theirs. Being mentioned in another
    /// speaker's program gives nobody a better position.
    pub fn command_position<W: Deaths<T> + ?Sized>(
        &self,
        world: &W,
        who: T,
        death: Option<&W::Death>,
        now: Option<Position>,
    ) -> Option<Position> {
        if death.is_some_and(|died| world.who_died(died) == who) {
            Some(self.position(who).unwrap_or(Position::Dead))
        } else {
            now
        }
    }

    /// Sitting, resting, sleeping and waking put the speaker there directly.
    pub(crate) fn sits(&self, who: T, down: Down) -> bool {
        let Some(speaker) = self.shown(who) else {
            return false;
        };
        speaker.set(speaker.get().map(|said| Speech {
            position: down.position(),
            ..said
        }));
        true
    }

    /// gets_up asks about wounds. With no points from a program, the
    /// wounds still say dead. A later death_prog may stand the speaker up again.
    pub(crate) fn gets_up(&self, who: T, mounted: bool) -> bool {
        let Some(speaker) = self.shown(who) else {
            return false;
        };
        let points = speaker.get().and_then(Speech::points);
        speaker.set(points.map(|given| Speech {
            position: life::upright(mounted),
            points: Some(given),
        }));
        true
    }

    fn shown_position(&self, who: T, now: Coded<Position>) -> Coded<Position> {
        self.position(who).map_or(now, Coded::from)
    }

    pub(crate) fn report(&self, who: T, now: Coded<Position>, points: i32) -> Reported {
        Reported {
            position: self.shown_position(who, now),
            hit_points: self.hit_points(who).unwrap_or(points),
        }
    }

    /// The position of a speaker counts when a room hears an act.
    pub(crate) fn awake(&self, who: T, now: Coded<Position>, affected: AffectFlags) -> bool {
        let position = self.shown_position(who, now);
        position.is_above(Position::Sleeping) && !affected.has(AffectFlags::PARALYSIS)
    }

    pub fn hit_points(&self, who: T) -> Option<i32> {
        self.shown(who)?.get()?.points().map(Living::points)
    }

    /// Only the speaker gets a number for the rest of the programs.
    /// For anybody else the request still goes to the world.
    pub fn gives(&self, who: T, asked: i64, most: impl FnOnce() -> i32) -> bool {
        let Some(speaker) = self.shown(who) else {
            return false;
        };
        speaker.set(speaker.get().map(|said| Speech {
            points: Some(Living::nearest(asked, most())),
            ..said
        }));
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
    use super::{Acting, AffectFlags, Coded, Deaths, Down, Holds, LastWords, Moment, WhileDying};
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

    /// The visitor, the owner of the greeting and the body that does the
    /// line need not be the same. Even the right body needs its own program.
    fn nested_greeting(other_owner: bool) {
        let world = OfOne {
            is_there: kani::any(),
            is_dead: kani::any(),
        };
        let (speaker, owner, actor): (u8, u8, u8) = (kani::any(), kani::any(), kani::any());
        let during = WhileDying::new(&speaker);
        let rose: bool = kani::any();
        if rose {
            let none = LastWords::NONE;
            let mut first = none.inside(&world, &during);
            first.rises(&world, &speaker);
        }
        let active: bool = kani::any();
        let mut moment = Moment::begins();
        let death = active.then_some(&during).and_then(|program| {
            let here = moment.here(&world, if other_owner { speaker } else { owner })?;
            program.answering(&world, here)
        });
        let own = active && rose && owner == speaker && actor == speaker;
        let acts = moment.acting(&world, actor, death);
        let last = world.is_there && world.is_dead && own;
        kani::cover!(last, "the guest hears the dying monster");
        kani::cover!(
            world.is_there
                && world.is_dead
                && active
                && rose
                && owner != speaker
                && actor == speaker,
            "another greeting tries to speak through the monster"
        );
        match acts {
            None => assert!(!world.is_there || world.is_dead && !own),
            Some(Acting::Lives(who)) => {
                assert!(world.is_there && !world.is_dead && who.id() == actor)
            }
            Some(Acting::Dies(who)) => assert!(last && who.id() == speaker),
        }
    }

    #[kani::proof]
    fn only_a_speakers_own_greeting_can_continue_its_last_words() {
        nested_greeting(false);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn lending_the_speaker_to_another_greeting_is_noticed() {
        nested_greeting(true);
    }

    /// Whoever lives does what they do as they are. Whoever is dead does nothing, but for whoever
    /// this death is of, who stands for the program.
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
        let none = LastWords::NONE;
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
                assert_eq!(alive.id(), who);
                assert_eq!(none.command_position(&world, who, death, now), now);
            }
            Some(Acting::Dies(dying)) => {
                assert!(world.is_there && is_theirs);
                assert!(dying.id() == who && *dying.death() == who);
                assert_eq!(
                    none.command_position(&world, who, death, now),
                    Some(Position::Dead)
                );
                let during = WhileDying::new(dying.death());
                let mut first = none.inside(&world, &during);
                assert!(!first.gives(who, 1, || 1));
                first.rises(&world, dying.death());
                assert_eq!(
                    first.command_position(&world, who, death, now),
                    Some(Position::Standing)
                );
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
                // GET_POS(target) == POSITION_DEAD in spell_parser.c and skills.c.
                let target = reply.report(seen, now, 0).position;
                assert_eq!(target == Position::Dead.into(), now.number() == 0 && !both);
                kani::cover!(now.number() == 0 && both && !free, "target cannot answer");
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
                    assert_eq!(removed.position(who), Some(Position::Standing));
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

    /// A posture command can reach a speaker from another program, even
    /// inside a reply. Only the matching death lets a command use this pose.
    #[kani::proof]
    // Reading the reported pose can visit all ten entries of Position::ALL.
    #[kani::unwind(11)]
    fn taking_a_seat_does_not_revive_a_speaker() {
        use crate::posture::{Leads, Posture, change};

        let world = OfOne {
            is_there: true,
            is_dead: true,
        };
        let (who, other): (u8, u8) = (kani::any(), kani::any());
        if who == other {
            return;
        }
        let none = LastWords::NONE;
        let during = WhileDying::new(&who);
        let nested = WhileDying::new(&other);
        let mut first = none.inside(&world, &during);
        let (asked, down, at) = match kani::any::<u8>() {
            0 => (Posture::Rest, Down::Resting, Position::Resting),
            1 => (Posture::Sit, Down::Sitting, Position::Sitting),
            _ => (Posture::Sleep, Down::Sleeping, Position::Sleeping),
        };
        assert!(!first.sits(who, down));
        assert!(!first.gets_up(who, false));
        first.rises(&world, &who);
        let mut reply = first.inside(&world, &nested);
        reply.rises(&world, &other);
        let dead = Some(Position::Dead);
        let next = |request| {
            let from = reply.command_position(&world, who, Some(&who), dead);
            change(from, request).and_then(|row| row.leads)
        };
        assert_eq!(next(asked), Some(Leads::To(down)));
        assert!(reply.sits(who, down));
        let given: bool = kani::any();
        if given {
            assert!(reply.gives(who, 7, || 7));
        }
        assert_eq!(first.position(who), Some(at));
        assert_eq!(reply.position(other), Some(Position::Standing));
        assert_eq!(
            reply.command_position(&world, who, Some(&who), dead),
            Some(at)
        );
        assert_eq!(
            reply.command_position(&world, who, Some(&other), dead),
            dead
        );
        assert_eq!(reply.command_position(&world, who, None, dead), dead);
        let shown = reply.shown_position(who, Position::Dead.into());
        assert_ne!(shown, Position::Dead.into());
        assert_eq!(shown.known(), Some(at));
        let wounds: i32 = kani::any();
        let report = reply.report(who, Position::Dead.into(), wounds);
        assert_eq!(report.position.known(), Some(at));
        assert_eq!(report.hit_points, if given { 7 } else { wounds });
        let silent = none.report(who, Position::Dead.into(), wounds);
        assert_eq!(silent.position.known(), dead);
        assert_eq!(silent.hit_points, wounds);
        assert_eq!(
            reply.awake(who, Position::Dead.into(), AffectFlags(0)),
            at != Position::Sleeping
        );
        if at == Position::Sleeping {
            assert!(next(Posture::Stand).is_none());
            assert_eq!(next(Posture::Wake), Some(Leads::To(Down::Sitting)));
            assert!(reply.sits(who, Down::Sitting));
            assert_eq!(first.position(who), Some(Position::Sitting));
        }
        assert_eq!(next(Posture::Stand), Some(Leads::Up));
        let mounted: bool = kani::any();
        assert!(reply.gets_up(who, mounted));
        let up = if mounted {
            Position::Mounted
        } else {
            Position::Standing
        };
        assert_eq!(first.position(who), given.then_some(up));
        assert_eq!(first.hit_points(who), given.then_some(7));
        let another = (given && !mounted).then_some(Leads::To(down));
        assert_eq!(next(asked), another);
        assert_eq!(
            reply.command_position(&world, who, Some(&who), dead),
            given.then_some(up).or(dead)
        );
        assert_eq!(reply.position(other), Some(Position::Standing));
        assert_eq!(reply.sits(who, down), given);
        assert_eq!(reply.gives(who, 2, || 2), given);
        // The next death_prog stands up again and keeps the number.
        first.rises(&world, &who);
        assert_eq!(first.position(who), Some(Position::Standing));
        assert_eq!(first.hit_points(who), given.then_some(2));
        assert!(!none.sits(who, down));
        assert!(none.position(who).is_none());
        assert!(Moment::begins().acting(&world, who, None).is_none());
        kani::cover!(given && mounted, "back in the saddle");
        kani::cover!(
            given && !mounted && at == Position::Sleeping,
            "awake and up"
        );
        kani::cover!(!given && at == Position::Sleeping, "no points to stand on");
    }
}
