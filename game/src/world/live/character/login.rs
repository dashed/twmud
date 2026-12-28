//! Whose character it is, and the password that its next save gets.
//!
//! Nothing in the world changes either: a player changes the password at the menu, and `chpwd` is
//! refused for somebody who is in the game. Who plays the character now is not here, for
//! [`Sessions`](crate::session::Sessions) has it once.

use super::super::{Corpse, World};
use super::{CharacterId, Newcomer, Player, Who};
use crate::save::FileName;
use crate::session::{Arrival, Name, NewName, NotRenamed, Password, Sessions};
use crate::world::template::Definitions;
use crate::world::text::Text;

/// What makes a character a player's. A login lets a body into the world once, with an
/// [`Arrival`], and this takes it: so nobody comes into the world as a player in any other way,
///
/// ```compile_fail,E0451
/// use game::session::{Name, Password};
/// use game::world::live::Login;
/// let name = Name::saved(b"Zorbane".to_vec());
/// let login = Login { name, password: Password::Missing };
/// ```
///
/// and nobody a second time with what the body has that is there already:
///
/// ```compile_fail,E0308
/// use game::world::live::{CharacterId, Newcomer, Player, World};
/// fn twin(world: &mut World, who: CharacterId, body: Newcomer) {
///     let login = world.character(who).unwrap().login().unwrap().clone();
///     world.enter_player(login, body, Player::default());
/// }
/// ```
///
/// This is the way, which [`player::enter`](crate::player::enter) goes with a save:
///
/// ```
/// use game::session::{Arrival, Password};
/// use game::world::live::{CharacterId, Login, Newcomer, Player, World};
/// fn comes(world: &mut World, theirs: Arrival, body: Newcomer) -> CharacterId {
///     let login = Login::new(theirs, Password::Missing);
///     world.enter_player(login, body, Player::default())
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Login {
    name: Name,
    password: Password,
}

impl Login {
    /// The arrival says who comes, and nothing in their save does. It is spent.
    pub fn new(arrival: Arrival, password: Password) -> Login {
        Login {
            name: arrival.spent(),
            password,
        }
    }

    /// For somebody who is only looked at, in a world without anybody else.
    fn of_nobody() -> Login {
        Login {
            name: Name::saved(Vec::new()),
            password: Password::Missing,
        }
    }

    /// It says whose file a save is, and is the only name that a player has: see
    /// [`World::name_of`]. [`World::rename_player`] changes it, and nothing else.
    pub fn name(&self) -> &Name {
        &self.name
    }

    pub fn password(&self) -> &Password {
        &self.password
    }

    fn is_called(&mut self, name: NewName) {
        self.name = name.spent();
    }
}

impl World {
    /// A world in which there is nothing but this player, whose name nobody asks for. What a save makes
    /// of somebody can be seen there, and nothing goes from there into the world of the game.
    pub(crate) fn with_only(newcomer: Newcomer, player: Player) -> (World, CharacterId) {
        let mut world = World::new(Definitions::default());
        let who = world.enter_player(Login::of_nobody(), newcomer, player);
        (world, who)
    }

    /// The own body of the player with this name, if they are in the world.
    pub fn find_player(&self, name: &Name) -> Option<CharacterId> {
        let mut all = self.characters();
        all.find_map(|(id, is)| (is.login()?.name() == name).then_some(id))
    }

    /// A god gives a player another name (`RenameChar` in recept.c, compat/0178). It changes in the
    /// world, for whoever controls the body, and for the files, or nowhere:
    ///
    /// `moves` puts the save of the one name in the place of the other in one step, so that there is
    /// one of them whenever the server dies, and with it all else that is kept under a name, such as
    /// letters. It has to refuse if somebody has the new name already. Until the next save the old
    /// name is still in the file, and [`Writable::out_of`](crate::save::Writable::out_of) goes by
    /// that of the file. So save them now; nothing is lost if that fails.
    ///
    /// No save counts for somebody who plays, so nothing changes in what is there of each item. What is
    /// in their letters counts on, and letters that somebody of the new name has left behind are gone.
    pub fn rename_player<E>(
        &mut self,
        who: CharacterId,
        new: &[u8],
        sessions: &mut Sessions,
        moves: impl FnOnce(&FileName, &FileName) -> Result<(), NotRenamed<E>>,
    ) -> Result<(), NotRenamed<E>> {
        let pending = self
            .character(who)
            .and_then(|is| is.login())
            .is_some_and(|login| self.payment_pending(login.name()));
        let character = self.characters.get_mut(who);
        let (about, login) = match character.map(|one| (&mut one.about, &mut one.who)) {
            Some((about, Who::Player(login, _))) => (about, login),
            Some((_, Who::Monster(_) | Who::Shape(_))) | None => {
                return Err(NotRenamed::NotInTheWorld);
            }
        };
        let file = |name: &Name| FileName::of(name.as_bytes()).ok_or(NotRenamed::NoFile);
        let mut moved = None;
        let new = sessions.rename_seat(&login.name, new, |old, new| {
            if pending {
                return Err(NotRenamed::AwaitingPayment);
            }
            let (old, new) = (file(old)?, file(new)?);
            moves(&old, &new)?;
            moved = Some((old, new));
            Ok(())
        })?;
        let old = login.name.clone();
        login.is_called(new);
        let name = login.name.clone();
        let owner = Text::from(name.as_bytes());
        about.short_description = owner.clone();
        if let Some((old, new)) = moved {
            self.files_went_along(&old, &new);
        } else {
            // Even a change of capitals reaches the lists with the next save.
            self.known.forget(old.as_bytes());
        }
        // Only the owner changes. The words people use to look at the corpse stay.
        let theirs: Vec<_> = self
            .items()
            .filter_map(|(id, item)| match item.corpse() {
                Some(Corpse::OfPlayer(of))
                    if of.as_bytes().eq_ignore_ascii_case(old.as_bytes()) =>
                {
                    Some(id)
                }
                _ => None,
            })
            .collect();
        for id in theirs {
            if let Some(remains) = self.item_mut(id).and_then(|item| item.remains.as_mut()) {
                remains.name = Some(owner.clone());
            }
        }
        self.lots_are_of(&old, &name);
        self.election.is_called(&old, &name);
        Ok(())
    }
}
