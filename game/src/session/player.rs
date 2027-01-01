//! Who may play which character.
//!
//! A [`Player`] has shown that a character is theirs. [`Seats`] keeps all bodies in the world,
//! including those without a link. A new body comes with one [`Arrival`]. A change of controller
//! only shows the world a [`Seat`].

use rules::session::ownership::{Permit, admission::Grant, seats};

use super::outside::{Account, Name, Newcomer, Room};
use super::password::{Hash, Password, Salt};
use super::{CannotLoad, Door, Id, Newcomers};

/// Somebody who has shown that this character is theirs, with what is known of it. There are four
/// ways to become one: the password, `--no-passwords`, to have made the character, and to have
/// played it until now ([`Seats::return_to_menu`]). Keep the grant independent of later reads.
#[derive(Debug)]
pub(super) struct Player(Account, Grant<Name>);

/// What came of asking somebody to show that a character is theirs.
pub(super) enum Shown {
    Player(Player),
    /// They have not shown it, and may try again.
    Stranger(Account),
}

/// Where a player finds themselves.
pub(super) enum Found {
    Seat(Seat),
    /// The connection or the seat cannot claim this grant.
    Refused,
    /// The character has no body in the world without a link.
    NoBody(Player),
}

impl Player {
    /// They know the password, or are strangers still.
    pub(super) fn by_password(
        id: Id,
        account: Account,
        crypt: impl FnOnce(Salt) -> Option<Hash>,
    ) -> Shown {
        let grant = account.password.response(crypt).and_then(|made| {
            Grant::password(
                id.0,
                account.name.clone(),
                account.password.as_bytes(),
                made.as_bytes(),
            )
        });
        match grant {
            Some(grant) => Shown::Player(Player(account, grant)),
            None => Shown::Stranger(account),
        }
    }

    /// With `--no-passwords` it is enough to know the name. `in_use`: by another connection.
    pub(super) fn by_name(id: Id, account: Account, in_use: bool, door: &Door) -> Shown {
        let has_password = account.password != Password::Missing;
        match Grant::by_name(
            id.0,
            account.name.clone(),
            door.passwords,
            has_password,
            in_use,
        ) {
            Some(grant) => Shown::Player(Player(account, grant)),
            None => Shown::Stranger(account),
        }
    }

    /// They have made the character, and typed its password twice.
    pub(super) fn who_made(
        id: Id,
        newcomer: Newcomer,
        door: &Door,
        approved: bool,
        create: impl FnOnce(&Newcomer),
    ) -> Result<Player, Newcomer> {
        let Some(grant) = Grant::newcomer(
            id.0,
            newcomer.name.clone(),
            door.nobody_yet,
            door.newcomers == Newcomers::Welcome,
            approved,
        ) else {
            return Err(newcomer);
        };
        create(&newcomer);
        Ok(Player(Account::new(newcomer.name, newcomer.hash), grant))
    }

    pub(super) fn account(&self) -> &Account {
        &self.0
    }

    pub(super) fn into_account(self) -> Account {
        self.0
    }

    pub(super) fn menu_effects(&mut self) -> &mut super::MenuEffects {
        &mut self.0.menu
    }

    pub(super) fn name(&self) -> &Name {
        &self.0.name
    }

    /// The text about the character, which goes while they write another.
    pub(super) fn description(&mut self) -> &mut Option<Vec<u8>> {
        &mut self.0.description
    }

    pub(super) fn has_changed_password(&mut self, hash: Hash) {
        self.0.password = Password::Hash(hash);
    }

    /// Compare the grant from login with the account just read for entry.
    /// Reserve that body before handing the one arrival to the world.
    pub(super) fn enters(
        self,
        id: Id,
        seats: &mut Seats,
        current: Account,
        at_menu: bool,
    ) -> Option<Arrival> {
        seats
            .0
            .enter(id.0, self.1, current.name, at_menu)
            .map(Arrival)
    }
}

/// A view of the body whose link was lost or restored. The world can neither make one
///
/// ```compile_fail,E0423
/// use game::session::{Name, Seat};
/// let seat = Seat(Name::saved(b"Zorbane".to_vec()));
/// ```
///
/// nor copy the one it was shown:
///
/// ```compile_fail,E0277
/// use game::session::Seat;
/// fn a_second_player(seat: &Seat) -> Seat {
///     Seat::clone(seat)
/// }
/// ```
///
/// What the world can do is to read whose it is:
///
/// ```
/// use game::session::{Name, Seat};
/// fn whose(seat: &Seat) -> &Name {
///     seat.body()
/// }
/// ```
#[derive(Debug)]
pub struct Seat(Name);

impl Seat {
    pub fn body(&self) -> &Name {
        &self.0
    }
}

/// All played and adrift bodies. Only this wrapper and [`Player::enters`] can change the table.
pub(super) struct Seats(seats::Seats<Name>);

impl Seats {
    pub(super) fn new() -> Self {
        Self(seats::Seats::new())
    }

    pub(super) fn body(&self, id: Id) -> Option<&Name> {
        self.0.body(id.0)
    }

    pub(super) fn controller(&self, body: &Name) -> Option<Id> {
        self.0.controller(body).map(Id)
    }

    pub(super) fn adrift(&self) -> &[Name] {
        self.0.adrift()
    }

    pub(super) fn has_adrift(&self, body: &Name) -> bool {
        self.0.has_adrift(body)
    }

    pub(super) fn may_load(&self, body: &Name, at_menu: bool) -> Result<(), CannotLoad> {
        self.0.may_load(body, at_menu)
    }

    pub(super) fn load_adrift(&mut self, body: Name, at_menu: bool) -> Result<Arrival, CannotLoad> {
        self.0.load(body, at_menu).map(Arrival)
    }

    /// Keep the same grant if there is no body to take back.
    pub(super) fn back(&mut self, id: Id, mut player: Player) -> Found {
        match self.0.back(id.0, player.1) {
            seats::Return::Back(body) => Found::Seat(Seat(body)),
            seats::Return::Absent(grant) => {
                player.1 = grant;
                Found::NoBody(player)
            }
            seats::Return::Refused => Found::Refused,
        }
    }

    /// Show the world which link ended without releasing the name during the callback.
    pub(super) fn view(&self, id: Id) -> Option<Seat> {
        self.body(id).cloned().map(Seat)
    }

    pub(super) fn leave_adrift(&mut self, id: Id) {
        drop(self.0.disconnect(id.0));
    }

    /// Only removing the current link gives this character back to its menu. There it is in
    /// no room, wherever it was, so the time at the menu heals nothing.
    pub(super) fn return_to_menu(&mut self, id: Id, account: Account) -> Option<Player> {
        let grant = self.0.to_menu(id.0)?;
        Some(Player(
            Account {
                name: grant.confirmed().clone(),
                room: Room::NOWHERE,
                ..account
            },
            grant,
        ))
    }

    pub(super) fn discard(&mut self, id: Id) {
        drop(self.0.discard(id.0));
    }

    pub(super) fn remove_adrift(&mut self, body: &Name) -> bool {
        self.0.gone(body)
    }

    pub(super) fn may_rename(&self, body: &Name, new: &Name, in_use: bool) -> bool {
        self.0.may_rename(body, new, in_use)
    }

    pub(super) fn rename(&mut self, body: &Name, new: Name, in_use: bool) -> Option<NewName> {
        let old = self.0.rename(body, new.clone(), in_use)?;
        Some(NewName { old, new })
    }
}

/// The right to bring the body of one [`Seat`] into the world, once. The world spends it to make a
/// player's character ([`Login`](crate::world::live::Login)), so there are no more bodies of players
/// than seats were made. It cannot be made elsewhere,
///
/// ```compile_fail,E0423
/// use game::session::{Arrival, Name};
/// let arrival = Arrival(Name::saved(b"Zorbane".to_vec()));
/// ```
///
/// nor spent twice:
///
/// ```compile_fail,E0599
/// use game::session::{Arrival, Password};
/// use game::world::live::Login;
/// fn twins(arrival: Arrival) -> [Login; 2] {
///     let twin = arrival.clone();
///     [arrival, twin].map(|one| Login::new(one, Password::Missing))
/// }
/// ```
#[derive(Debug)]
#[must_use = "a seat was made for a body that does not come"]
pub struct Arrival(Permit<Name>);

impl Arrival {
    pub fn body(&self) -> &Name {
        // semguard: -nothing-stops-the-game -- only spent removes the name and consumes this arrival
        self.0.body().expect("an unspent arrival")
    }

    /// Their name with the capital letters that their save has. Another name changes nothing.
    pub(crate) fn spelled(mut self, name: Name) -> Arrival {
        self.0.spell(name);
        self
    }

    pub(crate) fn spent(mut self) -> Name {
        // semguard: -nothing-stops-the-game -- issue made the permit and this takes the whole arrival
        self.0.spend().expect("an unspent arrival")
    }
}

/// A player has another name: their body is controlled under it, and what was kept under the old one
/// has moved. The world spends this to call them so, in
/// [`rename_player`](crate::world::live::World::rename_player). Only
/// [`Sessions::rename_seat`](super::Sessions::rename_seat) makes one:
///
/// ```compile_fail,E0451
/// use game::session::{Name, NewName};
/// let (old, new) = (Name::saved(b"Ann".to_vec()), Name::saved(b"Zorbane".to_vec()));
/// let name = NewName { old, new };
/// ```
#[derive(Debug)]
#[must_use = "the world still calls them by the old name"]
pub struct NewName {
    old: Name,
    new: Name,
}

impl NewName {
    pub fn old(&self) -> &Name {
        &self.old
    }

    pub fn new_name(&self) -> &Name {
        &self.new
    }

    pub(crate) fn spent(self) -> Name {
        self.new
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Whoever has the right to come in cannot come in as somebody else by the name in a save.
    #[kani::proof]
    #[kani::unwind(5)]
    fn an_arrival_stays_whose_it_is() {
        let [name, saved]: [[u8; 3]; 2] = kani::any();
        let length: usize = kani::any_where(|length| *length <= 3);
        let [name, saved] = [&name[..], &saved[..length]].map(|name| Name::saved(name.to_vec()));
        let is_theirs = saved == name;
        let (body, permit) = Permit::issue(name.clone());
        let arrival = Arrival(permit).spelled(saved.clone());
        assert!(*arrival.body() == name);
        let is_as_saved = arrival.body().as_bytes() == saved.as_bytes();
        assert!(is_as_saved == is_theirs);
        assert!(arrival.spent() == body);
        kani::cover!(is_theirs && name.as_bytes() != saved.as_bytes(), "capitals");
        kani::cover!(!is_theirs && length == 3, "another name");
    }
}
