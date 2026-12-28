//! Blackjack in casino.c. A seat, the pack and a hand all end with the visit.
//! The bank keeps its own gold in `money`.

use std::collections::BTreeMap;

use super::{CharacterId, RoomId, RoomNumber, World};
use cards::{Card, Deck, best, is_blackjack, least};

pub mod cards;
#[cfg(kani)]
mod proofs;

const CASINO: RoomNumber = RoomNumber(2629);
const SEATS: usize = 10;

#[derive(Debug, Default)]
pub(super) struct Table(BTreeMap<CharacterId, Seat>);

impl Table {
    pub(super) fn remove(&mut self, who: CharacterId) -> bool {
        self.0.remove(&who).is_some()
    }
}

#[derive(Debug)]
struct Seat {
    deck: Deck,
    round: Option<Round>,
}

#[derive(Debug)]
struct Round {
    wager: Wager,
    hand: Vec<Card>,
    dealer: [Card; 2],
}

/// What the player has put down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wager(u32);

impl Wager {
    pub fn new(coins: u32) -> Option<Wager> {
        (100..=10_000).contains(&coins).then_some(Wager(coins))
    }

    pub fn amount(self) -> u32 {
        self.0
    }

    /// The prize includes the stake. On a bust nobody gets it.
    pub fn pays(self, end: End) -> Payment {
        let coins = self.amount();
        match end {
            End::Blackjack => Payment::Player(Prize(coins * 5 / 2)),
            End::Stayed(Outcome::Win | Outcome::DealerBust) => Payment::Player(Prize(coins * 2)),
            End::Stayed(Outcome::Tie) => Payment::Player(Prize(coins)),
            End::DealerBlackjack | End::Stayed(Outcome::Loss) => Payment::Dealer,
            End::Bust => Payment::Neither,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Prize(u32);

impl Prize {
    pub fn amount(&self) -> u32 {
        self.0
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Payment {
    Player(Prize),
    Dealer,
    Neither,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Blackjack,
    DealerBlackjack,
    Bust,
    Stayed(Outcome),
}

/// The four possible results once the player stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    DealerBust,
    Win,
    Tie,
    Loss,
}

/// When both have blackjack the player is paid first. No stake is left for the dealer.
pub fn opening(player: bool, dealer: bool) -> Option<End> {
    match (player, dealer) {
        (true, _) => Some(End::Blackjack),
        (false, true) => Some(End::DealerBlackjack),
        _ => None,
    }
}

/// A hit loses only when even the lowest score is over twenty-one.
pub fn busted(least: u32) -> bool {
    least > 21
}

/// None while the dealer still has to draw.
pub fn finish(player: u32, dealer: u32) -> Option<Outcome> {
    Some(match dealer {
        ..17 => return None,
        22.. => Outcome::DealerBust,
        _ if player > dealer => Outcome::Win,
        _ if player == dealer => Outcome::Tie,
        _ => Outcome::Loss,
    })
}

#[derive(Clone, Copy)]
pub(crate) enum Play {
    Sit,
    Leave,
    Bet(Option<i32>),
    Peek,
    Hit,
    Stay,
}

pub(crate) enum Need {
    /// Nothing has changed or been paid yet. Only a new seat gets a greeting.
    Deck {
        returning: Option<bool>,
    },
    Elsewhere,
    Full,
    Seat,
    Round,
    TooLate,
    Number,
    Poor,
    Positive,
    Bank,
    Limits,
}

/// The order of refusals matters even when no more wagers are taken.
fn accepts(amount: Option<i32>, has: u32, bank: i32) -> Result<Wager, Need> {
    let coins = amount.ok_or(Need::Number)?;
    if i64::from(has) < i64::from(coins) {
        return Err(Need::Poor);
    }
    if coins <= 0 {
        return Err(Need::Positive);
    }
    if bank < 1 {
        return Err(Need::Bank);
    }
    Wager::new(coins as u32).ok_or(Need::Limits)
}

pub(crate) enum News {
    Sat,
    Left,
    Dealt {
        hand: [Card; 2],
        showing: Card,
        player: bool,
        dealer: bool,
    },
    Peeked {
        hand: Vec<Card>,
        showing: Card,
    },
    Drew {
        card: Card,
        busted: bool,
    },
    Stayed {
        hand: Vec<Card>,
        dealer: Vec<Card>,
        end: Outcome,
    },
}

pub(crate) struct Turn {
    pub news: News,
    /// What did not fit, and out of how much.
    pub lost: Option<(u32, u32)>,
}

impl Turn {
    fn new(news: News) -> Turn {
        Turn { news, lost: None }
    }
}

impl World {
    fn casino(&self, room: Option<RoomId>) -> bool {
        room.is_some_and(|room| self.find_room(CASINO) == Some(room))
    }

    pub(crate) fn in_the_casino(&self, who: CharacterId) -> bool {
        self.casino(self.room_of(who))
    }

    pub(super) fn check_table(&self) -> Vec<String> {
        let seats = &self.blackjack.0;
        let mut wrong = Vec::new();
        if seats.len() > SEATS {
            wrong.push("too many at the table".to_owned());
        }
        for &who in seats.keys() {
            // The hand is lost on a successful move. An unfinished
            // attempt holds the old place but gives no turn there.
            if !self.casino(self.kept_place(who)) {
                wrong.push(format!("a seat is kept for {who:?} who left"));
            }
        }
        wrong
    }

    /// If this asks for a shuffle, try again with a fresh deck.
    pub(crate) fn blackjack(
        &mut self,
        who: CharacterId,
        play: Play,
        deck: Option<Deck>,
    ) -> Result<Turn, Need> {
        if !self.in_the_casino(who) {
            return Err(Need::Elsewhere);
        }
        match play {
            Play::Sit => {
                let seats = &mut self.blackjack.0;
                let here = seats.contains_key(&who);
                if !here && seats.len() >= SEATS {
                    return Err(Need::Full);
                }
                let deck = deck.ok_or(Need::Deck {
                    returning: Some(here),
                })?;
                seats.insert(who, Seat { deck, round: None });
                Ok(Turn::new(News::Sat))
            }
            Play::Leave => self
                .blackjack
                .remove(who)
                .then_some(Turn::new(News::Left))
                .ok_or(Need::Seat),
            Play::Bet(amount) => self.deal(who, amount, deck),
            Play::Hit | Play::Peek | Play::Stay => self.plays_on(who, play),
        }
    }

    fn deal(
        &mut self,
        who: CharacterId,
        amount: Option<i32>,
        deck: Option<Deck>,
    ) -> Result<Turn, Need> {
        let has = self.money(who).ok_or(Need::Seat)?.in_hand();
        let bank = self.casino_gold();
        let seat = self.blackjack.0.get_mut(&who).ok_or(Need::Seat)?;
        if seat.round.is_some() {
            return Err(Need::TooLate);
        }
        let wager = accepts(amount, has, bank)?;
        let fresh = if seat.deck.is_used_up() {
            Some(deck.ok_or(Need::Deck { returning: None })?)
        } else {
            None
        };
        self.gold.stakes(who, wager).map_err(|_| Need::Poor)?;
        if let Some(deck) = fresh {
            seat.deck = deck;
        }
        let hand = [seat.deck.deal(), seat.deck.deal()];
        let dealer = [seat.deck.deal(), seat.deck.deal()];
        let player = is_blackjack(hand);
        let house = is_blackjack(dealer);
        let news = News::Dealt {
            hand,
            showing: dealer[1],
            player,
            dealer: house,
        };
        if let Some(end) = opening(player, house) {
            return Ok(self.settles(who, wager, end, news));
        }
        seat.round = Some(Round {
            wager,
            hand: hand.to_vec(),
            dealer,
        });
        Ok(Turn::new(news))
    }

    fn plays_on(&mut self, who: CharacterId, play: Play) -> Result<Turn, Need> {
        let seat = self.blackjack.0.get_mut(&who).ok_or(Need::Seat)?;
        let round = seat.round.as_mut().ok_or(Need::Round)?;
        if matches!(play, Play::Peek) {
            return Ok(Turn::new(News::Peeked {
                hand: round.hand.clone(),
                showing: round.dealer[1],
            }));
        }
        if matches!(play, Play::Hit) {
            let card = seat.deck.deal();
            round.hand.push(card);
            let busted = busted(least(&round.hand));
            let news = News::Drew { card, busted };
            if !busted {
                return Ok(Turn::new(news));
            }
            let wager = round.wager;
            seat.round = None;
            return Ok(self.settles(who, wager, End::Bust, news));
        }
        let Round {
            wager,
            hand,
            dealer,
        } = seat.round.take().ok_or(Need::Round)?;
        let mut dealer = dealer.to_vec();
        let player = best(&hand);
        let end = loop {
            if let Some(end) = finish(player, best(&dealer)) {
                break end;
            }
            dealer.push(seat.deck.deal());
        };
        Ok(self.settles(
            who,
            wager,
            End::Stayed(end),
            News::Stayed { hand, dealer, end },
        ))
    }

    fn settles(&mut self, who: CharacterId, wager: Wager, end: End, news: News) -> Turn {
        let mut turn = Turn::new(news);
        match wager.pays(end) {
            Payment::Player(prize) => {
                let coins = prize.amount();
                let lost = self.dealer_pays(who, prize);
                turn.lost = (lost > 0).then_some((lost, coins));
            }
            Payment::Dealer => self.dealer_takes(wager),
            Payment::Neither => {}
        }
        turn
    }
}
