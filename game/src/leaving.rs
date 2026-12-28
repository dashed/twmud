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
//! 4. They come to their senses, if they were berserk (`stop_fighting(ch)`), be they dead or somebody who
//!    sat in a fight and quit. In C++ that is after the next step, but then nobody is there any more who
//!    could be asked. What they wear and what they are under is gone there by then, so whoever is berserk
//!    by one of these reads nothing.
//! 5. They are out of the world, with all that they have. From here on nobody finds them.
//! 6. What they made forests by magic are the rooms that they were (`spevent_remove_all_char`), and whoever
//!    is there reads of it.
//! 7. Whoever fought them stops (`stop_fighting` for each `k`). That is the last step because they get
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
use crate::player::away::Deleted;
use crate::save::{FileName, Installed};
use crate::shapes;
use crate::telling::Stage;
use crate::world::flags::AffectFlags;
use crate::world::live::life::LaidOut;
use crate::world::live::{CannotLeave, CharacterId, Settled, Things, World};

/// A matching receipt and the player's own body, after any return.
#[derive(Debug)]
pub struct DeletedPlayer {
    who: CharacterId,
    gone: Deleted,
}

/// Somebody who leaves the world, and what lets them.
#[derive(Debug)]
pub enum Leaver<'a> {
    /// A monster that is taken away with all that it has. The dead go in one of the other ways.
    Monster(CharacterId),
    /// A monster whose death is still being told. It leaves no corpse.
    Dying(&'a Settled),
    /// A player with all that they own, as it is in this file.
    Player(CharacterId, Installed),
    /// A player with all that they own, whose file is gone for good.
    Deleted(DeletedPlayer),
    /// Somebody whose things lie in their corpse, or on the floor of a trap. A player is in this file
    /// as they are without them.
    Dead(LaidOut, Option<Installed>),
}

/// The steps that not everybody takes.
struct Steps {
    /// They may be refused, so the world is asked before anything is done.
    asks_first: bool,
    /// It is the own body of a player: nobody listens to them any more, nor they to anybody, and they come
    /// to their senses. Nobody else is in it, as nobody can go into the body of a player, and a death has
    /// brought everybody home (`World::comes_home`). In a monster there can be a god, who goes back.
    is_played: bool,
}

impl Leaver<'_> {
    fn steps(&self) -> Steps {
        match self {
            // A sweep can come upon one that is dead already, and that one leaves with its death. Nobody
            // listens to a monster, only to the god who was in it.
            Leaver::Monster(_) => Steps {
                asks_first: true,
                is_played: false,
            },
            // As above, but for this death the world lets it go.
            Leaver::Dying(_) => Steps {
                asks_first: false,
                is_played: false,
            },
            Leaver::Player(..) | Leaver::Deleted(..) | Leaver::Dead(..) => Steps {
                asks_first: false,
                is_played: true,
            },
        }
    }

    fn who(&self) -> CharacterId {
        match self {
            Leaver::Monster(who) | Leaver::Player(who, _) => *who,
            Leaver::Deleted(player) => player.who,
            Leaver::Dying(death) => death.who(),
            Leaver::Dead(laid, _) => laid.who(),
        }
    }
}

/// Only once their own file is gone may a player be taken out this
/// way. If the shape was named, the player enters its room first.
pub(crate) fn after_deletion(
    game: &mut impl fight::Dying,
    who: CharacterId,
    gone: Deleted,
) -> Result<(), CannotLeave> {
    if !is_theirs(game.world(), who, &gone) {
        return Err(CannotLeave::Unsaved);
    }
    let who = if game.world().leaves_as_a_shape(who)? {
        let now = game.now();
        fight::leaves_in_their_body(game, who, now)
    } else {
        who
    };
    leaves(game, Leaver::Deleted(DeletedPlayer { who, gone }))
}

/// They are out of the world, and everybody who had to do with them knows. A monster that may not go,
/// as it is dead already and has not left yet, stays, and nothing has happened to it. The other ways
/// need a death or a save, and whoever leaves by one has got it for them just before.
pub fn leaves(game: &mut impl Stage, leaver: Leaver<'_>) -> Result<(), CannotLeave> {
    let (who, steps) = (leaver.who(), leaver.steps());
    if steps.asks_first {
        game.world().may_be_taken(who)?;
    }
    if !steps.is_played {
        shapes::give_back(game, who);
    }
    following::part(game, who);
    if steps.is_played {
        snoop::is_gone(game, who);
        let bare = game.world().bare_flags_of(who);
        if bare.is_some_and(|flags| flags.affected.has(AffectFlags::BERSERK)) {
            // The room reads nothing of it: they are out of it.
            fight::comes_to_their_senses(game, who);
        }
    }
    let world = game.world_mut();
    let (_, left) = match leaver {
        Leaver::Monster(who) => world.extract_character(who, Things::Go),
        Leaver::Dying(death) => world.vanish(death, Things::Go),
        Leaver::Player(who, saved) => world.extract_saved(who, saved),
        Leaver::Deleted(DeletedPlayer { who, gone }) if is_theirs(world, who, &gone) => {
            world.extract_unsaved(who, Things::Go)
        }
        Leaver::Deleted(..) => Err(CannotLeave::Unsaved),
        Leaver::Dead(laid, saved) => world.let_go(laid, saved),
    }?;
    fight::stop_all(game, left.ends);
    Ok(())
}

/// Whether it is their file that is gone, and not that of somebody else.
fn is_theirs(world: &World, who: CharacterId, gone: &Deleted) -> bool {
    let own = world.character(world.who_is(who));
    let name = own.and_then(|own| own.login()).map(|login| login.name());
    name.and_then(|name| FileName::of(name.as_bytes())).as_ref() == Some(gone.of())
}
