//! What counts as a bid, and who has what when an auction is over: `do_auction`, `auction_update`,
//! `leave_auction` and `end_auction` in `src/act.obj1.c`.
//!
//! Somebody sells one thing, and whoever has bid last has paid already. So the auction has the thing and
//! the gold, and when it ends each of the two goes to somebody. [`end`] is the only one who says to whom.

use crate::gold;

/// So much more than the price is the least that somebody can bid.
pub const STEP: u32 = 100;

/// So many rounds without a new bid does an auction take. The first two only say so.
pub const ROUNDS: u8 = 3;

/// Whether so much can be bid when this is the price: the last bid, or the least that the seller wants.
#[must_use]
pub fn is_high_enough(bid: u32, price: u32) -> bool {
    bid as u64 >= price as u64 + STEP as u64
}

/// The least that a seller wants. There is a bid that is high enough for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked(u32);

impl Asked {
    /// From the number that they have typed. None if it is below 0, or if nobody could bid enough.
    #[must_use]
    pub fn typed(number: i32) -> Option<Asked> {
        if number < 0 {
            return None;
        }
        let least = number as u32;
        if is_high_enough(gold::MOST, least) {
            Some(Asked(least))
        } else {
            None
        }
    }

    #[must_use]
    pub fn coins(self) -> u32 {
        self.0
    }
}

/// Why a bid does not count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It is not [`STEP`] above the price.
    TooLow,
    /// They do not have so much in hand.
    TooPoor,
}

/// What somebody pays now for the bid that they have typed, who has so much in hand.
pub fn bid(number: i32, price: u32, has: u32) -> Result<u32, Refused> {
    if number < 0 || !is_high_enough(number as u32, price) {
        return Err(Refused::TooLow);
    }
    let bid = number as u32;
    if bid > has {
        return Err(Refused::TooPoor);
    }
    Ok(bid)
}

/// Why an auction is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    /// Nobody has bid more for so many [`ROUNDS`].
    Struck,
    /// Whoever has bid last has lost the link or left the game.
    BidderIsGone,
    /// The same of the seller.
    SellerIsGone,
    /// A god has stopped it.
    Stopped,
    /// The thing is not there any more: it has faded.
    ThingIsGone,
    /// The game ends in good order.
    GameEnds,
}

/// Who has something from now on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    Seller,
    Bidder,
    /// Who has stopped it.
    God,
    /// The grocer, if there is one.
    Grocer,
    /// It is gone for good.
    Nobodys,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct End {
    pub thing: Whose,
    /// What was bid last. Nobody's if nobody has bid.
    pub gold: Whose,
}

/// Who has the thing and the gold when an auction is over.
#[must_use]
pub fn end(why: Over, has_a_bid: bool) -> End {
    let thing = match why {
        Over::Struck => {
            if has_a_bid {
                Whose::Bidder
            } else {
                Whose::Grocer
            }
        }
        Over::BidderIsGone | Over::GameEnds => Whose::Seller,
        Over::SellerIsGone | Over::ThingIsGone => Whose::Nobodys,
        Over::Stopped => Whose::God,
    };
    let gold = match why {
        _ if !has_a_bid => Whose::Nobodys,
        Over::Struck => Whose::Seller,
        // They pay for it that they have run away.
        Over::BidderIsGone => Whose::Nobodys,
        Over::SellerIsGone | Over::Stopped | Over::ThingIsGone | Over::GameEnds => Whose::Bidder,
    };
    End { thing, gold }
}

/// For every price, every bid and every way in which an auction can end.
#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_end() -> Over {
        match kani::any() {
            0u8 => Over::Struck,
            1 => Over::BidderIsGone,
            2 => Over::SellerIsGone,
            3 => Over::Stopped,
            4 => Over::ThingIsGone,
            _ => Over::GameEnds,
        }
    }

    /// What must be true of whoever says who has what.
    fn everybody_has_their_due(ends: fn(Over, bool) -> End) -> (End, bool) {
        let (why, has_a_bid) = (any_end(), kani::any());
        // Nobody has bid who could be gone.
        kani::assume(has_a_bid || why != Over::BidderIsGone);
        let end = ends(why, has_a_bid);
        // Each way it ends has exactly these recipients, including where nobody gets it.
        assert!((end.thing == Whose::God) == (why == Over::Stopped));
        assert!((end.thing == Whose::Grocer) == (why == Over::Struck && !has_a_bid));
        assert!((end.thing == Whose::Seller) == matches!(why, Over::GameEnds | Over::BidderIsGone));
        assert!((end.thing == Whose::Bidder) == (why == Over::Struck && has_a_bid));
        assert!((end.gold == Whose::Nobodys) == (!has_a_bid || why == Over::BidderIsGone));
        // Whoever gets the thing has paid the seller, and nobody else does.
        assert!((end.thing == Whose::Bidder) == (end.gold == Whose::Seller));
        // Whoever has bid has the gold again or the thing, unless they are gone.
        let has_something = end.thing == Whose::Bidder || end.gold == Whose::Bidder;
        assert!(has_something == (has_a_bid && why != Over::BidderIsGone));
        assert!(has_a_bid || end.gold == Whose::Nobodys);
        // Nobody else ever has the gold.
        assert!(end.gold != Whose::God && end.gold != Whose::Grocer);
        // Whoever is gone gets nothing, and what is not there goes to nobody.
        assert!(why != Over::SellerIsGone || end.thing != Whose::Seller);
        assert!(why != Over::ThingIsGone || end.thing == Whose::Nobodys);
        kani::cover!(end.thing == Whose::Bidder, "sold");
        kani::cover!(end.thing == Whose::Seller, "it goes back");
        kani::cover!(end.thing == Whose::God);
        kani::cover!(end.thing == Whose::Grocer);
        (end, has_a_bid)
    }

    #[kani::proof]
    fn whoever_has_bid_has_the_thing_or_the_gold() {
        let (end, has_a_bid) = everybody_has_their_due(end);
        kani::cover!(end.gold == Whose::Nobodys && has_a_bid, "the bid is lost");
    }

    /// The bid comes back to whoever is gone, as to all others.
    #[kani::proof]
    #[kani::should_panic]
    fn a_bid_that_is_safe_from_running_away_is_noticed() {
        everybody_has_their_due(|why, has_a_bid| match end(why, has_a_bid) {
            End { thing, .. } if why == Over::BidderIsGone => End {
                thing,
                gold: Whose::Bidder,
            },
            end => end,
        });
    }

    /// The gold comes back, but the grocer gets somebody else's item.
    #[kani::proof]
    #[kani::should_panic]
    fn a_lost_item_at_shutdown_is_noticed() {
        everybody_has_their_due(|why, has_a_bid| {
            let mut answer = end(why, has_a_bid);
            if why == Over::GameEnds {
                answer.thing = Whose::Grocer;
            }
            answer
        });
    }

    /// What must be true of whoever reads the numbers that a seller and a bidder type, whatever they are.
    fn no_number_makes_gold(asked: fn(i32) -> Option<u32>, bid: fn(i32, u32, u32) -> Option<u32>) {
        let (number, has): (i32, u32) = (kani::any(), kani::any());
        if let Some(least) = asked(number) {
            assert!(least as i64 == number as i64);
            assert!(bid(gold::MOST as i32, least, gold::MOST).is_some());
            kani::cover!(least == gold::MOST - STEP, "the highest price");
        }
        let price: u32 = kani::any();
        kani::assume(price <= gold::MOST);
        match bid(number, price, has) {
            // They have it, and less afterwards by what the auction has more. Each bid is higher than the last, so
            // there are not more than `MOST / STEP` of them.
            Some(paid) => {
                assert!(paid as i64 == number as i64 && paid <= has);
                assert!(paid >= STEP && paid - STEP >= price);
            }
            None => {
                assert!((number as i64) < price as i64 + STEP as i64 || number as i64 > has as i64)
            }
        }
        kani::cover!(bid(number, price, has).is_some());
        kani::cover!(number < 0, "less than nothing");
    }

    #[kani::proof]
    fn whatever_is_typed_makes_no_gold() {
        no_number_makes_gold(
            |number| Asked::typed(number).map(Asked::coins),
            |number, price, has| bid(number, price, has).ok(),
        );
    }

    /// An `int` has no room for the sum above the highest prices.
    #[kani::proof]
    #[kani::should_panic]
    fn a_sum_without_room_is_noticed() {
        no_number_makes_gold(
            |number| u32::try_from(number).ok(),
            |number, price, has| {
                let is_enough = number >= (price as i32).wrapping_add(STEP as i32);
                (is_enough && number as i64 <= has as i64).then_some(number as u32)
            },
        );
    }

    const SELLER: usize = 0;
    const PLAYERS: usize = 3;

    /// Somebody sells, and others bid. `purses` are what each has in hand.
    struct Sale {
        purses: [u32; PLAYERS],
        price: u32,
        bidder: Option<usize>,
    }

    impl Sale {
        /// Any that there can be: what was bid last fits back into the purse from which it came.
        fn any() -> Sale {
            let sale = Sale {
                purses: kani::any(),
                price: kani::any(),
                bidder: kani::any(),
            };
            kani::assume(sale.price <= gold::MOST);
            kani::assume(sale.bidder.is_none_or(|one| one != SELLER && one < PLAYERS));
            for one in 0..PLAYERS {
                kani::assume(sale.purses[one] <= gold::MOST);
            }
            sale
        }

        /// What the auction has: the last bid, and nothing before the first.
        fn held(&self) -> u32 {
            if self.bidder.is_some() { self.price } else { 0 }
        }

        fn all(&self) -> u64 {
            let mut all = self.held() as u64;
            for one in 0..PLAYERS {
                all += self.purses[one] as u64;
            }
            all
        }
    }

    /// Each coin of a bid is with the bidder, the auction or the seller, after whatever happens next: somebody
    /// bids any number, also the one who has bid last, or it ends in any way. Only whoever runs away loses it.
    #[kani::proof]
    #[kani::unwind(4)]
    fn all_gold_of_a_sale_is_somebodys() {
        let mut sale = Sale::any();
        let before = sale.all();
        let (who, number): (usize, i32) = (kani::any(), kani::any());
        kani::assume(who != SELLER && who < PLAYERS);
        // As much as they have when they have back what they bid before, which fits: it came from there.
        if bid(number, sale.price, sale.purses[who]).is_ok() && kani::any() {
            if let Some(last) = sale.bidder.take() {
                sale.purses[last] = sale.purses[last].saturating_add(sale.price);
            }
            let paid = bid(number, sale.price, sale.purses[who]);
            assert!(paid.is_ok(), "nobody is poorer after what they get back");
            let paid = paid.unwrap_or_default();
            sale.purses[who] -= paid;
            (sale.price, sale.bidder) = (paid, Some(who));
            assert!(sale.all() == before);
            kani::cover!(sale.held() > 0, "a bid counts");
            return;
        }
        let why = any_end();
        kani::assume(sale.bidder.is_some() || why != Over::BidderIsGone);
        let held = sale.held();
        let gets = match end(why, sale.bidder.is_some()).gold {
            Whose::Seller => Some(SELLER),
            Whose::Bidder => sale.bidder,
            _ => None,
        };
        sale.bidder = None;
        let paid = gets.map_or(0, |one| {
            sale.purses[one] = sale.purses[one].saturating_add(held);
            held
        });
        assert!(paid == held || why == Over::BidderIsGone);
        assert!(sale.all() + (held - paid) as u64 == before);
        kani::cover!(paid > 0, "it ends with a bid");
    }
}
