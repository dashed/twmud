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

use crate::player::MOST_TRUST;
use crate::world::live::{CharacterId, World};

#[cfg(kani)]
mod proofs;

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
    /// The trust of the body. That of another shape is 0, as that of any monster.
    Body,
    /// The trust of the player who acts in it.
    Player,
    /// The level of the body.
    Level,
}

impl Whom {
    fn may(self, own: i32, theirs: i32) -> bool {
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
    Transfer to NotHigher by Body;
    /// `transfer all`
    TransferAll to Lower by Body;
    /// `teleport NAME ROOM`
    Teleport to Lower by Body;
    /// `scatter`, also of players whom it names
    Scatter to Everybody by Body;
    /// `stealth NAME`
    Stealth to NotHigher by Body;
    /// `force NAME`. For players it takes the group of commands of `snoop`, too.
    Force to LowerOrHighest by Player;
    /// `force room` and `force all`
    ForceAll to Lower by Player;
    /// `deny NAME`
    Deny to NotHigher by Level;
    /// `freeze NAME`
    Freeze to Lower by Body;
    /// `logall NAME`
    LogAll to Everybody by Body;
    /// `allow NAME`
    Allow to Everybody by Body;
    /// `judge NAME`
    Judge to NotHigher by Body;
    /// `noshout NAME`
    NoShout to Lower by Body;
    /// `nohassle`, and for others `nohassle NAME`
    NoHassle to NotHigher by Body;
    /// `csocket NUMBER`
    CloseSocket to Lower by Body;
    /// `switch NAME`. The body of a player is refused besides, whoever they are.
    Switch to NotHigher by Body;
    /// `snoop NAME`
    Snoop to LowerOrHighest by Player;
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

/// What somebody is trusted with, by the body that they are in.
pub(super) fn trust(world: &World, who: CharacterId) -> i32 {
    world.rank(who).trust.number().into()
}

/// Whether one may do this to somebody who has no body in the world, and is trusted with this.
pub fn may<D: Deed>(world: &World, by: CharacterId, theirs: i32) -> bool {
    D::TO.may(trust(world, by), theirs)
}

/// Whether one may do this to the other.
pub fn right<D: Deed>(world: &World, by: CharacterId, to: CharacterId) -> Result<Right<D>, Above> {
    let trusted = |who| match D::OF {
        Of::Body => world.character(who).map(|_| trust(world, who)),
        Of::Player => world.character(who).map(|_| {
            let player = world
                .character(world.who_is(who))
                .and_then(|is| is.player());
            player.map_or(0, |player| player.rank.trust.into())
        }),
        Of::Level => world.character(who).map(|is| is.life().level().into()),
    };
    match (trusted(by), trusted(to)) {
        (Some(own), Some(theirs)) if D::TO.may(own, theirs) => Ok(Right {
            by,
            to,
            what: PhantomData,
        }),
        _ => Err(Above),
    }
}
