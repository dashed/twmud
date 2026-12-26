//! The cards at the table for blackjack, and what a hand of them is worth. No world is in here.

use std::fmt;

use crate::random::Random;

/// How many cards of the ones that are dealt from a deck may be gone when a new round begins.
const MOST_GONE: usize = 30;
const SUIT: usize = 13;
const ALL: usize = SUIT * Suit::ALL.len();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suit {
    Hearts,
    Diamonds,
    Clubs,
    Spades,
}

impl Suit {
    const ALL: [Suit; 4] = [Suit::Hearts, Suit::Diamonds, Suit::Clubs, Suit::Spades];
}

/// A card, which only a [`Deck`] has: from 1, the ace, to 13, the king.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    rank: u8,
    suit: Suit,
}

impl Card {
    /// None if there is no such card.
    pub const fn new(rank: u8, suit: Suit) -> Option<Card> {
        match rank {
            1..=13 => Some(Card { rank, suit }),
            _ => None,
        }
    }

    const fn is_an_ace(self) -> bool {
        self.rank == 1
    }

    /// The ace counts 1 here, and whoever has a face counts 10.
    fn points(self) -> u32 {
        u32::from(self.rank.min(10))
    }
}

/// `Ace of Hearts`
impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        const RANKS: [&str; SUIT] = [
            "Ace", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Jack",
            "Queen", "King",
        ];
        write!(
            f,
            "{} of {:?}",
            RANKS[usize::from(self.rank) - 1],
            self.suit
        )
    }
}

/// What a hand is worth if each ace counts 1: `min_bj_score`. Above 21 it is lost.
pub fn least(hand: &[Card]) -> u32 {
    hand.iter().map(|card| card.points()).sum()
}

/// What a hand is worth: `best_bj_score` and `best_bj_dealer`. An ace counts 11 if that makes no more than 20.
/// In blackjack it may make 21: here an ace and two fives are 11.
pub fn best(hand: &[Card]) -> u32 {
    let least = least(hand);
    match hand.iter().any(|card| card.is_an_ace()) && least <= 10 {
        true => least + 10,
        false => least,
    }
}

/// An ace, and a ten or a face.
pub fn is_blackjack([one, other]: [Card; 2]) -> bool {
    let both = |ace: Card, ten: Card| ace.is_an_ace() && ten.rank >= 10;
    both(one, other) || both(other, one)
}

/// Shuffled cards, and how many of them are dealt.
#[derive(Debug)]
pub(crate) struct Deck {
    cards: [Card; ALL],
    dealt: usize,
}

const SPAN: i32 = 8 * ALL as i32;

fn slot(number: i32) -> usize {
    number as usize / 8
}

impl Deck {
    /// `bj_shuffle`
    pub(crate) fn shuffled(random: &mut impl Random) -> Deck {
        let mut cards = std::array::from_fn(|place| Card {
            rank: (place % SUIT) as u8 + 1,
            suit: Suit::ALL[place / SUIT],
        });
        // The server takes `(rand() >> 3) % 52`, which is the same.
        let mut any = || slot(random.number(0, SPAN - 1));
        for _ in 0..1_000 {
            let (one, other) = (any(), any());
            cards.swap(one, other);
        }
        Deck { cards, dealt: 0 }
    }

    /// Whether it is shuffled again before the next round.
    pub(super) fn is_used_up(&self) -> bool {
        self.dealt > MOST_GONE
    }

    /// Twelve cards are worth at least 24, so the player takes at most twelve
    /// while the dealer has two. Before a dealer draw the total is at most 21 + 16.
    /// Sixteen cards are worth at least 40, so at most sixteen are dealt in all.
    /// A round begins with at least twenty-two.
    pub(super) fn deal(&mut self) -> Card {
        let card = self.cards[self.dealt];
        self.dealt += 1;
        card
    }
}

#[cfg(kani)]
mod proofs {
    use super::{ALL, SPAN, slot};

    #[kani::proof]
    fn each_shuffle_draw_finds_the_same_place() {
        // The generator takes the remainder of its draw from the C library.
        let bits = kani::any::<u32>() & i32::MAX as u32;
        let place = slot((bits as i32) % SPAN);
        assert!(place == ((bits >> 3) % 52) as usize && place < ALL);
        kani::cover!(place == 0, "the first card");
        kani::cover!(place == 51, "the last card");
    }
}
