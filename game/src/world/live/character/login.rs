//! Whose character it is, and the password that its next save gets.
//!
//! Nothing in the world changes either: a player changes the password at the menu, and `chpwd` is
//! refused for somebody who is in the game. Who plays the character now is not here, for
//! [`Sessions`](crate::session::Sessions) has it once.

use crate::session::{Arrival, Name, Password};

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
/// use game::session::{Arrival, Name, Password};
/// use game::world::live::{AnotherName, CharacterId, Login, Newcomer, Player, World};
/// fn comes(world: &mut World, theirs: Arrival, body: Newcomer) -> Result<CharacterId, AnotherName> {
///     let (name, password) = (Name::saved(b"Ann".to_vec()), Password::Missing);
///     let login = Login::new(theirs, name, password)?;
///     Ok(world.enter_player(login, body, Player::default()))
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Login {
    name: Name,
    password: Password,
}

/// The save has the name of another character. The server would write the next one over theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnotherName;

impl Login {
    /// `name` and `password` as the save has them. The arrival is spent, whatever comes of it.
    pub fn new(arrival: Arrival, name: Name, password: Password) -> Result<Login, AnotherName> {
        if arrival.spent() != name {
            return Err(AnotherName);
        }
        Ok(Login { name, password })
    }

    /// For the copy of a character, which only the files around this one can take apart.
    pub(super) fn of_a_copy(&self) -> Login {
        Login {
            name: self.name.clone(),
            password: self.password.clone(),
        }
    }

    /// It says whose file a save is, so it is this one that the next save has, and not the name in
    /// [`About`](super::About), which anybody may write. Nothing changes it yet: a god can
    /// (`do_string` in modify.c), and their old file has to go then.
    pub fn name(&self) -> &Name {
        &self.name
    }

    pub fn password(&self) -> &Password {
        &self.password
    }
}
