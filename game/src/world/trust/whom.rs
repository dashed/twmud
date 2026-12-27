//! Whom a god may touch. Each command says it in one line of the table here, and nothing else asks for
//! the trust of the other one.
//!
//! [`right`] answers with a [`Right`] to do this one thing to this one body. What a command does to
//! somebody asks for that, so it cannot be done without having asked, nor to somebody else, nor twice:
//!
//! ```compile_fail,E0451
//! # use std::marker::PhantomData;
//! # use game::gods::whom::{Right, Transfer};
//! # fn steal(by: game::world::live::CharacterId) -> Right<Transfer> {
//! Right { by, to: by, what: PhantomData }
//! # }
//! ```

use std::marker::PhantomData;

use super::MOST_TRUST;
use crate::world::live::{CharacterId, World};

/// The trust of the other one, or what counts instead ([`Of`]), beside that of the god.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Whom {
    /// Nobody of the same trust, and so not themselves.
    Lower,
    /// The same, but gods of the highest trust may do it to each other and to themselves.
    LowerOrHighest,
    NotHigher,
    /// It is not asked.
    Everybody,
}

/// What is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// The trust of the player who acts in this body, whatever body it is. A monster that nobody is in
    /// has none.
    Trust,
    /// The level of the body.
    Level,
}

impl Whom {
    pub(crate) fn may(self, own: i32, theirs: i32) -> bool {
        match self {
            Whom::Lower => theirs < own,
            Whom::LowerOrHighest => theirs < own || own == MOST_TRUST.into(),
            Whom::NotHigher => theirs <= own,
            Whom::Everybody => true,
        }
    }
}

mod sealed {
    pub trait Sealed {
        const TO: super::Whom;
        const OF: super::Of;
    }
}

/// Something that a god does to somebody.
pub trait Deed: sealed::Sealed {}

macro_rules! deeds {
    ($($(#[$about:meta])* $deed:ident to $whom:ident by $of:ident;)*) => {$(
        $(#[$about])*
        #[derive(Debug)]
        pub enum $deed {}

        impl sealed::Sealed for $deed {
            const TO: Whom = Whom::$whom;
            const OF: Of = Of::$of;
        }

        impl Deed for $deed {}
    )*

        /// The lines of the table, for whoever reads it as a whole.
        pub const DEEDS: &[(&str, Whom)] = &[$((stringify!($deed), Whom::$whom)),*];
    };
}

deeds! {
    /// `transfer NAME`
    Transfer to NotHigher by Trust;
    /// `transfer all`
    TransferAll to Lower by Trust;
    /// `teleport NAME ROOM`
    Teleport to Lower by Trust;
    /// `scatter`, also of players whom it names
    Scatter to Everybody by Trust;
    /// `stealth NAME`
    Stealth to NotHigher by Trust;
    /// `force NAME`. For players it takes the group of commands of `snoop`, too.
    Force to LowerOrHighest by Trust;
    /// `force room` and `force all`
    ForceAll to Lower by Trust;
    /// `deny NAME`
    Deny to NotHigher by Level;
    /// `freeze NAME`
    Freeze to Lower by Trust;
    /// `logall NAME`
    LogAll to Everybody by Trust;
    /// `allow NAME`
    Allow to Everybody by Trust;
    /// `player WHAT NAME`
    Inspect to NotHigher by Trust;
    /// `judge NAME`
    Judge to NotHigher by Trust;
    /// `meteor NAME`
    Meteor to NotHigher by Trust;
    /// `noshout NAME`
    NoShout to Lower by Trust;
    /// `nohassle`, and for others `nohassle NAME`
    NoHassle to NotHigher by Trust;
    /// `csocket NUMBER`
    CloseSocket to Lower by Trust;
    /// `switch NAME`. The body of a player is refused besides, whoever they are.
    Switch to NotHigher by Trust;
    /// `snoop NAME`
    Snoop to LowerOrHighest by Trust;
    /// `purge NAME`, of a player in whatever body
    Purge to NotHigher by Trust;
    /// `string char NAME title`, never their own.
    Title to NotHigher by Trust;
    /// `string char NAME short`. It takes a lord for the body of a player.
    Short to Everybody by Trust;
    /// `string char NAME description`
    Describe to Everybody by Trust;
}

/// That a god may do this to somebody. It is asked for each time.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "it is not done yet"]
pub struct Right<D: Deed> {
    by: CharacterId,
    to: CharacterId,
    what: PhantomData<D>,
}

/// They are above this god, or one of the two is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Above;

impl<D: Deed> Right<D> {
    pub fn by(&self) -> CharacterId {
        self.by
    }

    pub fn to(&self) -> CharacterId {
        self.to
    }
}

/// What somebody is trusted with, by the body that they are in: in another shape it is nothing. Nobody is
/// compared with another by it.
pub(crate) fn trust(world: &World, who: CharacterId) -> i32 {
    world.rank(who).trust.number().into()
}

/// What the player who acts in this body is trusted with.
pub(crate) fn trust_of_player(world: &World, body: CharacterId) -> i32 {
    trust(world, world.who_is(body))
}

/// Whether one may do this to somebody who has no body in the world, and is trusted with this.
pub fn may<D: Deed>(world: &World, by: CharacterId, theirs: i32) -> bool {
    D::TO.may(trust_of_player(world, by), theirs)
}

/// Whether one may do this to the other.
pub fn right<D: Deed>(world: &World, by: CharacterId, to: CharacterId) -> Result<Right<D>, Above> {
    right_now(by, to, |who, of| match of {
        Of::Trust => world.character(who).map(|_| trust_of_player(world, who)),
        Of::Level => world.character(who).map(|is| is.life().level().into()),
    })
}

fn right_now<D: Deed>(
    by: CharacterId,
    to: CharacterId,
    trusted: impl Fn(CharacterId, Of) -> Option<i32>,
) -> Result<Right<D>, Above> {
    match (trusted(by, D::OF), trusted(to, D::OF)) {
        (Some(own), Some(theirs)) if D::TO.may(own, theirs) => Ok(Right {
            by,
            to,
            what: PhantomData,
        }),
        _ => Err(Above),
    }
}

#[cfg(kani)]
mod proofs {
    use super::super::Title as Editor;
    use super::*;

    /// One arbitrary line after opening, including when either body has gone.
    #[kani::proof]
    #[kani::unwind(6)]
    fn each_title_line_needs_the_current_right() {
        let (by, other) = CharacterId::two_for_proof();
        let same: bool = kani::any();
        let of = if same { by } else { other };
        let editor = Editor { by, of };
        let line = |own: Option<i8>, owner: Option<i8>| {
            let held = editor.current(|writer, holder| {
                right_now(writer, holder, |who, of| {
                    assert!(of == Of::Trust);
                    (if who == by { own } else { owner }).map(i32::from)
                })
            });
            let expected = matches!((own, owner), (Some(a), Some(b)) if !same && a >= b);
            assert!(held == expected.then_some(of));
            held.is_some()
        };

        let (first, theirs): (i8, i8) = kani::any();
        let opened = line(Some(first), Some(theirs));
        kani::cover!(same && !opened);
        if opened {
            let (now, owner): (Option<i8>, Option<i8>) = kani::any();
            let writes = line(now, owner);
            kani::cover!(writes && now == owner);
            kani::cover!(!writes && now.is_none() && owner.is_some());
            kani::cover!(!writes && now.is_some() && owner.is_none());
            kani::cover!(!writes && now == Some(first) && owner > Some(first));
            kani::cover!(!writes && now.is_some() && now < Some(theirs) && owner == Some(theirs));
        }
    }
}
