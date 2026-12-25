//! An inn in a small land: what the C++ server does (`drive/rent.h`), and the same in the world of
//! `game`.

use game::commands::CommandNumber;
use game::inn;
use game::player::saving::Kept;
use game::rent::{self, Offer, Rates};
use game::sight::View;
use game::world::live::money::Purse;
use game::world::live::player::Player;
use game::world::live::{Character, CharacterId};

use crate::commands::hex;
use crate::telling::{Event, Ours, Server};

/// Somebody types the command with this number, and this behind it, where a receptionist is.
#[derive(Clone, Debug)]
pub struct Stay {
    pub receptionist: usize,
    pub who: usize,
    pub command: u16,
    pub argument: String,
}

/// Who sells what is up for auction, and who bids the most.
pub type Auction = [Option<usize>; 2];

/// The gold in their hand, what the inn asks for a day, whether they have paid for as long as they stay
/// away, and how often they have lost their link.
pub type Guest = (i64, i64, bool, i32);

impl Server {
    /// The monster is a receptionist from here on.
    pub fn opens_an_inn(&mut self, receptionist: usize, auction: Auction) {
        self.0.tell(&format!("inn {receptionist}"));
        for (what, who) in ["sells", "bids"].into_iter().zip(auction) {
            if let Some(who) = who {
                self.0.tell(&format!("auctions {what} {who}"));
            }
        }
    }

    /// What happens, and whether the receptionist took it. Whoever leaves is still in the land.
    pub fn stays(&mut self, stay: &Stay) -> (Vec<Event>, bool) {
        let Stay {
            receptionist,
            who,
            command,
            argument,
        } = stay;
        let argument = hex(argument.as_bytes());
        let events = self.events(&format!("rents {receptionist} {who} {command} {argument}"));
        (events, self.0.ask("served") == "1")
    }

    /// Nobody wants anything of the receptionist.
    pub fn idles(&mut self, receptionist: usize) -> (Vec<Event>, bool) {
        let events = self.events(&format!("idles {receptionist}"));
        (events, self.0.ask("served") == "1")
    }

    /// The sums for all that somebody has, where they are.
    pub fn costs(&mut self, who: usize) -> Offer {
        let sums: (i64, usize, usize) =
            serde_json::from_str(&self.0.ask(&format!("sums {who}"))).expect("three sums");
        let (price, things, limited) = sums;
        Offer {
            price,
            things,
            limited,
        }
    }

    pub fn guests(&mut self) -> Vec<Guest> {
        serde_json::from_str(&self.0.ask("guests")).expect("four for each")
    }
}

impl inn::Scene for Ours<'_> {
    fn is_at_auction(&self, who: CharacterId) -> bool {
        let is = |one: &Option<usize>| one.is_some_and(|one| self.land.characters[one] == who);
        self.auction.iter().any(is)
    }

    fn ends_timers(&mut self, who: CharacterId) {
        let who = self.land.number(who);
        self.events.push(Event::Timers(who));
    }

    fn leaves(&mut self, who: CharacterId, _: Kept) {
        let who = self.land.number(who);
        self.events.push(Event::Gone(who));
    }
}

impl Ours<'_> {
    pub fn stays(&mut self, stay: &Stay) -> (Vec<Event>, bool) {
        let [receptionist, who] =
            [stay.receptionist, stay.who].map(|who| self.land.characters[who]);
        let command = CommandNumber(stay.command);
        let took = inn::command(self, receptionist, who, command);
        (self.happened(), took)
    }

    pub fn idles(&mut self, receptionist: usize) -> (Vec<Event>, bool) {
        let receptionist = self.land.characters[receptionist];
        let did = inn::idles(self, receptionist);
        (self.happened(), did)
    }

    pub fn costs(&self, who: usize) -> Offer {
        let who = self.land.characters[who];
        let room = self.world().room_of(who).expect("they are somewhere");
        let room = self.world().room(room).expect("it is there");
        let room = room.number().0 as i32;
        rent::offer(self.world(), who, Rates::of(room))
    }

    pub fn guests(&self) -> Vec<Guest> {
        let of = |who: &CharacterId| {
            let gold = self.world().gold_in(Purse::Hand(*who)).unwrap_or_default();
            let player = self.world().character(*who).and_then(Character::player);
            let of_nobody = Player::default();
            let is = player.unwrap_or(&of_nobody);
            let is_checked_in = is.account.deletion & 4 != 0;
            let rent = is.home.rent.into();
            (gold, rent, is_checked_in, is.account.dropped)
        };
        self.land.characters.iter().map(of).collect()
    }
}
