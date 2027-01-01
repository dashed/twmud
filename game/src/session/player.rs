//! Who may play which character.
//!
//! A [`Player`] has shown that a character is theirs, and a [`Seat`] is the right to control its
//! body. Nobody but this module can make either of them. A new seat comes with one [`Arrival`].
//! A seat that changes hands goes through [`Connected`] without another arrival.

use std::collections::{BTreeMap, btree_map::Entry};

use rules::session::ownership::{Links, Permit, admission::Grant};

use super::outside::{Account, Name, Newcomer, Room};
use super::password::{Hash, Password, Salt};
use super::{Door, Id, Newcomers};

/// Somebody who has shown that this character is theirs, with what is known of it. There are four
/// ways to become one: the password, `--no-passwords`, to have made the character, and to have
/// played it until now ([`Returned::left`]). Keep the grant independent of later reads.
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
        connected: &mut Connected,
        current: Account,
        adrift: bool,
        at_menu: bool,
    ) -> Option<Arrival> {
        connected
            .0
            .enter(id.0, self.1, current.name, adrift, at_menu)
            .map(Arrival)
    }
}

/// The right to control one body in the world. There is one for each.
///
/// The world lets nobody play a body without being shown its seat, and only a login makes one or
/// gives it to somebody else. So there is no way for the rest of the game to say that somebody
/// plays a character: not by making a seat,
///
/// ```compile_fail,E0423
/// use game::session::{Name, Seat};
/// let seat = Seat(Name::saved(b"Zorbane".to_vec()));
/// ```
///
/// and not by copying the one that it was shown:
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
#[must_use = "a body without its seat can never be controlled again"]
pub struct Seat(Name);

impl Seat {
    pub fn body(&self) -> &Name {
        &self.0
    }

    /// The same body has this name from now on. No other has it, and nobody is making a character
    /// with it.
    pub(super) fn renamed(&mut self, new: Name) -> NewName {
        let old = std::mem::replace(&mut self.0, new.clone());
        NewName { old, new }
    }
}

/// Only removing the current link can give this character back to its menu.
pub(super) struct Returned(Grant<Name>);

impl Returned {
    /// The body has left the world. Its player still has the character, which is like this now,
    /// but in no room, wherever it was: so the time at the menu heals nothing.
    pub(super) fn left(self, account: Account) -> Player {
        Player(
            Account {
                name: self.0.confirmed().clone(),
                room: Room::NOWHERE,
                ..account
            },
            self.0,
        )
    }
}

/// A seat belongs to the link for as long as somebody plays. Both directions of a lookup
/// and the right to take the seat back come from the same table.
#[derive(Default)]
pub(super) struct Connected(Links<Name>);

impl Connected {
    pub(super) fn body(&self, id: Id) -> Option<&Name> {
        self.0.body(id.0)
    }

    pub(super) fn controller(&self, body: &Name) -> Option<Id> {
        self.0.controller(body).map(Id)
    }

    pub(super) fn attach(&mut self, id: Id, seat: Seat) -> Result<(), Seat> {
        self.0.attach(id.0, seat.0).map_err(Seat)
    }

    pub(super) fn release(&mut self, id: Id) -> Option<Seat> {
        self.0.release(id.0).map(Seat)
    }

    pub(super) fn return_to_menu(&mut self, id: Id) -> Option<Returned> {
        self.0.to_menu(id.0).map(Returned)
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
    fn issue(body: Name) -> (Seat, Arrival) {
        let (body, permit) = Permit::issue(body);
        (Seat(body), Arrival(permit))
    }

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

/// The seats of the bodies whose link is lost, and of those that a god has brought into the world.
#[derive(Debug, Default)]
pub(super) struct Adrift(BTreeMap<Name, Seat>);

impl Adrift {
    pub(super) fn bodies(&self) -> impl Iterator<Item = &Name> {
        self.0.keys()
    }

    pub(super) fn has(&self, body: &Name) -> bool {
        self.0.contains_key(body)
    }

    /// The link is lost.
    pub(super) fn add(&mut self, seat: Seat) {
        self.0.insert(seat.0.clone(), seat);
    }

    /// A god brings this body into the world, without its player. It is not there yet.
    pub(super) fn load_adrift(&mut self, body: Name) -> Arrival {
        let (seat, arrival) = Arrival::issue(body);
        self.add(seat);
        arrival
    }

    /// The seat of this body, to give it another name.
    pub(super) fn take_for_rename(&mut self, body: &Name) -> Option<Seat> {
        self.0.remove(body)
    }

    /// Its player is back, or stays without a body if there is none.
    pub(super) fn back(&mut self, id: Id, player: Player, connected: &mut Connected) -> Found {
        let Entry::Occupied(seat) = self.0.entry(player.name().clone()) else {
            return Found::NoBody(player);
        };
        if connected
            .0
            .reserve(id.0, player.1, seat.get().body().clone())
            .is_err()
        {
            return Found::Refused;
        }
        Found::Seat(seat.remove())
    }

    /// The body has left the world. Whether it was here.
    pub(super) fn gone(&mut self, body: &Name) -> bool {
        self.0.remove(body).is_some()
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
        let (seat, arrival) = Arrival::issue(name.clone());
        let arrival = arrival.spelled(saved.clone());
        assert!(*arrival.body() == name);
        let is_as_saved = arrival.body().as_bytes() == saved.as_bytes();
        assert!(is_as_saved == is_theirs);
        assert!(arrival.spent() == *seat.body());
        kani::cover!(is_theirs && name.as_bytes() != saved.as_bytes(), "capitals");
        kani::cover!(!is_theirs && length == 3, "another name");
    }
}
