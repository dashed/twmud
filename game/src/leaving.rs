//! The one way out of the world, for whoever leaves it: `extract_char` in handler.c.
//!
//! [`World`](crate::world::live::World) keeps itself whole when somebody goes, and tells nobody. What
//! the others read and do then is here, in this order:
//!
//! 1. A god who is in a monster goes back to their own body (`do_return` in `purge_char`). What comes now
//!    is not for them, and they stay, and so does whoever listens to them.
//! 2. They part from whom they follow and from those who follow them (`die_follower`). Both sides read
//!    of it, and what they read has names in it, so all of them have to be there still.
//! 3. Nobody listens to them any more, nor they to anybody (`forget_snooping`). The listener has read
//!    the step before with them, and reads nothing that comes after they are gone.
//! 4. The dead come to their senses, if they were berserk (`stop_fighting(ch)`). In C++ that is after
//!    the next step, but then nobody is there any more who could be asked.
//! 5. They are out of the world, with all that they have. From here on nobody finds them.
//! 6. Whoever fought them stops (`stop_fighting` for each `k`). That is the last step because they get
//!    up and may come to their senses, which the room reads, and whoever left is not in it any more.
//!
//! Not everybody takes each step: `Leaver::steps` says who does, and why the others do not.
//!
//! Each step is an action of its own in a model: `go` in `spec/followers.spock` and
//! `spec/company.spock`, `goes` in `spec/snoop.spock`, and `go` in `spec/fights.spock`.
//!
//! No type can say that nobody goes another way, as the comparisons with the C++ server ask the world
//! alone. The semguard rule `world-through-its-owner` does.

use crate::fight;
use crate::following;
use crate::gods::snoop;
use crate::save::Installed;
use crate::shapes;
use crate::telling::Stage;
use crate::world::live::life::LaidOut;
use crate::world::live::{CannotLeave, CharacterId, Settled, Things};

/// Somebody who leaves the world, and what lets them.
#[derive(Debug)]
pub enum Leaver<'a> {
    /// A monster that is taken away with all that it has. The dead go in one of the other ways.
    Monster(CharacterId),
    /// A monster whose death is still being told. It leaves no corpse.
    Dying(&'a Settled),
    /// A player with all that they own, as it is in this file.
    Player(CharacterId, Installed),
    /// Somebody whose things lie in their corpse, or on the floor of a trap. A player is in this file
    /// as they are without them.
    Dead(LaidOut, Option<Installed>),
}

/// The steps that not everybody takes.
struct Steps {
    /// They may be refused, so the world is asked before anything is done.
    asks_first: bool,
    /// Somebody else may be in them, and goes back to their own body.
    gives_back: bool,
    /// Nobody listens to them any more, nor they to anybody.
    ends_listening: bool,
    /// They are berserk no longer, and read it.
    comes_to_their_senses: bool,
}

impl Leaver<'_> {
    fn steps(&self) -> Steps {
        match self {
            // A sweep can come upon one that is dead already, and that one leaves with its death. Nobody
            // listens to a monster, only to the god who was in it.
            Leaver::Monster(_) => Steps {
                asks_first: true,
                gives_back: true,
                ends_listening: false,
                comes_to_their_senses: false,
            },
            // As above, but for this death the world lets it go.
            Leaver::Dying(_) => Steps {
                asks_first: false,
                gives_back: true,
                ends_listening: false,
                comes_to_their_senses: false,
            },
            // They quit in their own body, and nobody can go into that of a player.
            // In C++ their equipment and their effects are gone before `stop_fighting`, so whoever is
            // berserk by one of these reads nothing. Here they still have them.
            // TODO(#20): whoever is so by the skill reads it there. They can quit in a fight if they sit, as
            // `do_quit` only refuses who stands in one. Nobody gets there before `berserk` is ported.
            Leaver::Player(..) => Steps {
                asks_first: false,
                gives_back: false,
                ends_listening: true,
                comes_to_their_senses: false,
            },
            // Their death has brought everybody home (`World::comes_home`), and nobody reads of that. What
            // they wore is in the corpse. What is left is from the fight in which they died.
            Leaver::Dead(..) => Steps {
                asks_first: false,
                gives_back: false,
                ends_listening: true,
                comes_to_their_senses: true,
            },
        }
    }

    fn who(&self) -> CharacterId {
        match self {
            Leaver::Monster(who) | Leaver::Player(who, _) => *who,
            Leaver::Dying(death) => death.who(),
            Leaver::Dead(laid, _) => laid.who(),
        }
    }
}

/// They are out of the world, and everybody who had to do with them knows. A monster that may not go,
/// as it is dead already and has not left yet, stays, and nothing has happened to it. The other ways
/// need a death or a save, and whoever leaves by one has got it for them just before.
pub fn leaves(game: &mut impl Stage, leaver: Leaver<'_>) -> Result<(), CannotLeave> {
    let (who, steps) = (leaver.who(), leaver.steps());
    if steps.asks_first {
        game.world().may_be_taken(who)?;
    }
    if steps.gives_back {
        shapes::give_back(game, who);
    }
    following::part(game, who);
    if steps.ends_listening {
        snoop::is_gone(game, who);
    }
    if steps.comes_to_their_senses {
        // The room reads nothing of it: they are out of it.
        fight::comes_to_their_senses(game, who);
    }
    let world = game.world_mut();
    let (_, left) = match leaver {
        Leaver::Monster(who) => world.extract_character(who, Things::Go),
        Leaver::Dying(death) => world.vanish(death, Things::Go),
        Leaver::Player(who, saved) => world.extract_saved(who, saved),
        Leaver::Dead(laid, saved) => world.let_go(laid, saved),
    }?;
    fight::stop_all(game, left.attackers);
    Ok(())
}
