//! Gold: who has how much, and how it goes from one to another.
//!
//! All of it is in one [`rules::gold::Gold`], which has the rules and the proofs: also what lies in
//! a pile of coins, and not only what somebody has. A stake and [`World::pay`] use the same transfer.
//! Whatever one loses another gets in the same call, nobody pays what they do not have,
//! and gold that comes from nowhere or goes for good has a reason, an [`Outside`].
//!
//! Nothing else can write it. What somebody comes into the game with, a [`Money`], is a copy that
//! nobody in the game has:
//!
//! ```compile_fail,E0616
//! # use game::world::live::{CharacterId, World};
//! fn steal(world: &mut World) {
//!     world.gold = Default::default();
//! }
//! ```

use std::num::NonZeroU32;

use rules::gold::{self, Account};
pub use rules::gold::{CannotPay, MOST};

use super::super::making;
use super::tables::{Prize, Wager};
use super::{CannotPut, CharacterId, Given, Guild, Item, ItemId, LotId, Place, World};
use crate::random::Random;

/// Where gold can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purse {
    Hand(CharacterId),
    Bank(CharacterId),
    /// An item of the kind [`ItemKind::Money`](crate::world::code::ItemKind::Money).
    Pile(ItemId),
    /// Each has one, whether there is such a guild or not. It can have debts, but only a god makes
    /// some for it: [`World::guild_owes`].
    Guild(Guild),
    /// What was bid last, or is owed to somebody: see [`sale`](super::sale).
    Lot(LotId),
    /// Not in the game: whoever takes from there makes gold, and whoever pays there destroys it.
    Outside(Outside),
}

/// Why gold is there that was not, or is gone for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    /// A player came with it, and has it again in their save.
    Save,
    /// A new monster came with it, a program made it or a god gave it, or it was still there when a monster
    /// ended or became the shape of a player.
    New,
    /// It was in an item that came into the world, from a file or out of a save, or that ended.
    Item,
    /// Somebody has paid for something that nobody gets it for: the elf with the letters has no purse.
    Spent,
    /// It was a bid of somebody who ran away from the auction, or was owed to a player who is deleted.
    Forfeit,
    /// The casino opens with this much. The hours and the gods may give it more.
    House,
}

/// What somebody has who is not in the game: in a save, say, or before they come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Money {
    in_hand: u32,
    in_bank: u32,
}

/// A record for Stat and Probe. It has no way back into a purse.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Reading(u32);

impl Reading {
    /// A god can change this record until the shape is saved again.
    pub(super) fn sets_stored_coins(&mut self, amount: u32) {
        self.0 = amount;
    }
}

impl std::fmt::Display for Reading {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl Money {
    pub(super) fn reading(self) -> Reading {
        Reading(self.in_hand)
    }

    fn with_bank_of(self, own: Money) -> Money {
        Money {
            in_hand: self.in_hand,
            in_bank: own.in_bank,
        }
    }

    /// Whoever has less than nothing has nothing. The C++ server lets a god buy what they cannot
    /// pay, and saves what they have then: see FIXES.md.
    pub fn new(in_hand: i32, in_bank: i32) -> Money {
        let [in_hand, in_bank] = [in_hand, in_bank].map(|gold| gold.max(0).unsigned_abs());
        Money { in_hand, in_bank }
    }

    pub fn in_hand(&self) -> u32 {
        self.in_hand
    }

    pub fn in_bank(&self) -> u32 {
        self.in_bank
    }
}

/// A description for a possible drop. Preparing it leaves the coins in the player's hand.
#[derive(Debug)]
pub(crate) struct PreparedPile {
    coins: Coins,
    item: Item,
}

/// The coins of a pile: 1 to [`MOST`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coins(NonZeroU32);

impl Coins {
    /// None if there are none, or more than a purse holds.
    pub fn new(coins: u32) -> Option<Coins> {
        NonZeroU32::new(coins)
            .filter(|coins| coins.get() <= MOST)
            .map(Coins)
    }

    pub fn get(self) -> u32 {
        self.0.get()
    }
}

/// Why there is no new pile. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotHeap {
    Pay(CannotPay),
    /// It cannot be in that place.
    Put(CannotPut),
}

/// How an auction pays somebody, also at the menu: take_owed in act.obj1.c.
/// Both amounts were in a single purse before.
pub(crate) fn hand_or_pile(has: u32, gold: u32) -> (u32, Option<Coins>) {
    let fits = gold.min(MOST.saturating_sub(has));
    (fits, Coins::new(gold - fits))
}

/// What came of [`World::split`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    pub share: u32,
    /// Those who got nothing.
    pub without: Vec<CharacterId>,
}

// The kinds of purses in the core.
const HAND: u8 = 0;
const BANK: u8 = 1;
const PILE: u8 = 2;
const LOT: u8 = 3;

/// The accounts of the guilds stand behind those of the reasons, since only these can owe something in
/// the core.
const GUILDS: u8 = 100;

/// Like a guild it may owe gold. Nobody pays from this account by naming a purse.
const CASINO: Account = Account::Outside(GUILDS - 1);

/// Even an empty bank can be in debt, so its room may exceed a signed integer.
pub fn house_takes(has: i32, coins: u32) -> u32 {
    coins.min(i32::MAX.abs_diff(has))
}

impl From<Purse> for Account {
    fn from(purse: Purse) -> Account {
        match purse {
            Purse::Hand(who) => Account::Purse(HAND, who.birth()),
            Purse::Bank(who) => Account::Purse(BANK, who.birth()),
            Purse::Pile(item) => Account::Purse(PILE, item.birth()),
            Purse::Lot(lot) => Account::Purse(LOT, lot.birth()),
            Purse::Guild(guild) => Account::Outside(GUILDS + guild.number() as u8),
            Purse::Outside(why) => Account::Outside(why as u8),
        }
    }
}

/// An unclaimed lot closes with nothing in it. A sale or a debt says
/// where any gold left in its purse belongs.
pub(super) enum LotEnd {
    Empty,
    To(Outside),
}

/// See the head of this module.
#[derive(Debug)]
pub(super) struct Gold(gold::Gold);

impl Default for Gold {
    fn default() -> Gold {
        let mut gold = gold::Gold::new();
        let opened = gold.pay(Purse::Outside(Outside::House).into(), CASINO, 300_000);
        debug_assert_eq!(opened, Ok(()), "both accounts open empty");
        Gold(gold)
    }
}

impl Gold {
    fn transfer(&mut self, from: Purse, to: Purse, amount: u32) -> Result<(), CannotPay> {
        let is_guild = matches!(from, Purse::Guild(_));
        if is_guild
            && self
                .0
                .has(from.into())
                .is_some_and(|has| has < amount.into())
        {
            return Err(CannotPay::TooLittle);
        }
        self.0.pay(from.into(), to.into(), amount)
    }

    /// A stake is gone at once. The bank takes it only if the dealer wins it later.
    pub(super) fn stakes(&mut self, who: CharacterId, wager: Wager) -> Result<(), CannotPay> {
        self.transfer(
            Purse::Hand(who),
            Purse::Outside(Outside::Spent),
            wager.amount(),
        )
    }

    /// Somebody or something has come, and brings this.
    fn open(&mut self, purse: Purse, amount: u32, from: Outside) {
        assert!(self.0.open(purse.into()), "{purse:?} is there already");
        let paid = self
            .0
            .pay(Purse::Outside(from).into(), purse.into(), amount);
        paid.expect("a new purse has room");
    }

    /// They are gone, with what they had. None if there was no such purse.
    fn close(&mut self, purse: Purse, to: Outside) -> Option<u32> {
        let amount = self.0.has(purse.into())? as u32;
        let paid = self.0.pay(purse.into(), Purse::Outside(to).into(), amount);
        paid.expect("this is what is in it");
        self.0.close(purse.into()).expect("it is empty now");
        Some(amount)
    }

    /// Nothing is in it yet.
    pub(super) fn opens_a_lot(&mut self, lot: LotId) {
        self.open(Purse::Lot(lot), 0, Outside::New);
    }

    /// An unclaimed lot cannot pay out. Leave it open if it has anything.
    #[must_use]
    pub(super) fn closes_a_lot(&mut self, lot: LotId, end: LotEnd) -> bool {
        let purse = Purse::Lot(lot);
        match end {
            LotEnd::Empty => self.0.close(purse.into()).is_ok(),
            LotEnd::To(to) => self.close(purse, to).is_some(),
        }
    }
}

impl World {
    /// What is in there. None if there is no such purse. The world outside has less than nothing
    /// when more came from it than went back.
    pub fn gold_in(&self, purse: Purse) -> Option<i64> {
        self.gold.0.has(purse.into())
    }

    /// What somebody has.
    pub fn money(&self, who: CharacterId) -> Option<Money> {
        let gold = |purse| Some(self.gold_in(purse)? as u32);
        Some(Money {
            in_hand: gold(Purse::Hand(who))?,
            in_bank: gold(Purse::Bank(who))?,
        })
    }

    /// Takes from one and gives the same to another, or does nothing and says why. How much
    /// somebody may carry or have in the bank, whoever calls this has to ask before.
    pub fn pay(&mut self, from: Purse, to: Purse, amount: u32) -> Result<(), CannotPay> {
        self.gold.transfer(from, to, amount)
    }

    /// What was paid just now goes back. So there is room for it, and it is there, also in a guild with
    /// debts.
    pub(super) fn pay_back(&mut self, from: Purse, to: Purse, amount: u32) {
        let paid = self.gold.0.pay(to.into(), from.into(), amount);
        debug_assert_eq!(paid, Ok(()), "{amount} from {to:?} to {from:?}");
    }

    /// Coins go from hand to hand, and both have to be saved: see [`Given`]. If they are `made` for it,
    /// whoever gives them has as many as before.
    pub(crate) fn give_gold(
        &mut self,
        from: CharacterId,
        to: CharacterId,
        coins: u32,
        made: bool,
    ) -> Result<Given, CannotPay> {
        let out_of = match made {
            true => Purse::Outside(Outside::New),
            false => Purse::Hand(from),
        };
        self.pay(out_of, Purse::Hand(to), coins)?;
        Ok(Given { from, to })
    }

    /// Reverses a tentative [`give_gold`] when a paired delivery is refused before committing.
    pub(crate) fn undo_give_gold(
        &mut self,
        from: CharacterId,
        to: CharacterId,
        coins: u32,
        made: bool,
    ) {
        let back = match made {
            true => Purse::Outside(Outside::New),
            false => Purse::Hand(from),
        };
        let _ = self.pay(Purse::Hand(to), back, coins);
    }

    /// What the casino has, or owes.
    pub fn casino_gold(&self) -> i32 {
        // An outside account exists from the start. Only outstanding hands can
        // put the bank in debt. See paying_every_hand_cannot_overdraw_an_integer.
        let gold = self.gold.0.has(CASINO).unwrap_or_default();
        debug_assert!(i32::try_from(gold).is_ok());
        gold as i32
    }

    /// A god sets the balance. A debt can be paid off this way too.
    pub fn casino_has(&mut self, gold: i32) {
        if gold < 0 {
            return;
        }
        let has = self.casino_gold();
        let house = Purse::Outside(Outside::House).into();
        let (from, to) = if has < gold {
            (house, CASINO)
        } else {
            (CASINO, house)
        };
        let paid = self.gold.0.pay(from, to, has.abs_diff(gold));
        debug_assert_eq!(paid, Ok(()), "the balance is within the limit");
    }

    /// The bank earns with the hours.
    pub fn casino_gets(&mut self, gold: i32) {
        if let Ok(coins) = u32::try_from(gold) {
            self.bank_takes(Outside::House, coins);
        }
    }

    fn bank_takes(&mut self, from: Outside, coins: u32) {
        let fits = house_takes(self.casino_gold(), coins);
        let paid = self.gold.0.pay(Purse::Outside(from).into(), CASINO, fits);
        debug_assert_eq!(paid, Ok(()), "a credit up to the ceiling");
    }

    pub(super) fn dealer_takes(&mut self, wager: Wager) {
        self.bank_takes(Outside::Spent, wager.amount());
    }

    /// The house pays the whole prize. Gold that does not fit is gone.
    pub(super) fn dealer_pays(&mut self, who: CharacterId, prize: Prize) -> u32 {
        let spent = Purse::Outside(Outside::Spent);
        let coins = prize.amount();
        let paid = self.gold.0.pay(CASINO, spent.into(), coins);
        debug_assert_eq!(paid, Ok(()), "the house pays even on credit");
        if paid.is_err() {
            return coins;
        }
        coins - self.pay_what_fits(spent, who, coins)
    }

    /// A guild pays for something, also what it does not have.
    pub(crate) fn guild_owes(&mut self, guild: Guild, amount: u32) -> Result<(), CannotPay> {
        let (from, to) = (Purse::Guild(guild), Purse::Outside(Outside::Spent));
        self.gold.0.pay(from.into(), to.into(), amount)
    }

    /// A god takes so much from a guild, or gives it some with a number below 0. False, and nothing
    /// changes, if it has less.
    pub(crate) fn charge_gold(&mut self, guild: Guild, amount: i32) -> bool {
        let purse = Purse::Guild(guild);
        if self.gold_in(purse).unwrap_or_default() < amount.into() {
            return false;
        }
        let (from, to) = match amount {
            ..0 => (Purse::Outside(Outside::New), purse),
            _ => (purse, Purse::Outside(Outside::Spent)),
        };
        self.pay(from, to, amount.unsigned_abs()).is_ok()
    }

    /// A guild has this from its file, or these debts.
    pub(super) fn guild_comes_with(&mut self, guild: Guild, gold: i64) -> Result<(), CannotPay> {
        let (purse, save) = (Purse::Guild(guild), Purse::Outside(Outside::Save));
        let (from, to) = match gold {
            ..0 => (purse, save),
            _ => (save, purse),
        };
        let mut left = gold.unsigned_abs();
        while left > 0 {
            let part = u32::try_from(left).unwrap_or(u32::MAX);
            self.gold.0.pay(from.into(), to.into(), part)?;
            left -= u64::from(part);
        }
        Ok(())
    }

    /// What a monster has in its hands is gone.
    pub(super) fn loses_all_gold(&mut self, monster: CharacterId) {
        let hand = Purse::Hand(monster);
        let all = self.gold_in(hand).and_then(|gold| u32::try_from(gold).ok());
        let paid = self.pay(hand, Purse::Outside(Outside::New), all.unwrap_or(0));
        debug_assert!(paid.is_ok(), "this is what it has");
    }

    /// Somebody splits coins with others: `do_split`. Each of the others gets the same, and whoever
    /// splits keeps their own share, what does not divide, and the share of whoever has no room for
    /// it. Those who are `full` have none either: whoever calls this knows what they may carry. Nobody
    /// gets anything if whoever splits has less than that.
    pub fn split(
        &mut self,
        who: CharacterId,
        others: &[CharacterId],
        full: &[CharacterId],
        coins: u32,
    ) -> Result<Split, CannotPay> {
        let hand = Purse::Hand(who);
        if self.gold_in(hand).ok_or(CannotPay::NoPurse)? < coins.into() {
            return Err(CannotPay::TooLittle);
        }
        let share = coins / (others.len() as u32 + 1);
        let mut received = Vec::new();
        let mut without = others.to_vec();
        without.retain(|other| {
            if full.contains(other) || self.pay(hand, Purse::Hand(*other), share).is_err() {
                true
            } else {
                received.push(*other);
                false
            }
        });
        self.split_copy_shares(who, &received, share);
        Ok(Split { share, without })
    }

    /// What somebody has in hand goes to their bank, and stays with them if there is no room for it:
    /// `bank_gold` in utility.c.
    pub(super) fn bring_to_the_bank(&mut self, who: CharacterId) {
        if let Some(money) = self.money(who) {
            let fits = money.in_hand().min(MOST - money.in_bank());
            let paid = self.pay(Purse::Hand(who), Purse::Bank(who), fits);
            debug_assert_eq!(paid, Ok(()), "they have it, and there is room for it");
        }
    }

    /// Somebody gets so much of it as their hand has room for: `add_gold` in utility.c. How much they may
    /// carry, whoever calls this has to ask before. The C++ server logs what has no room.
    /// Returns how much reached the player.
    pub(crate) fn pay_what_fits(&mut self, from: Purse, who: CharacterId, amount: u32) -> u32 {
        let Some(money) = self.money(who) else {
            return 0;
        };
        let fits = amount.min(MOST - money.in_hand());
        let paid = self.pay(from, Purse::Hand(who), fits);
        debug_assert_eq!(paid, Ok(()), "there is room for it");
        if paid.is_ok() { fits } else { 0 }
    }

    fn coins_in_hand(&self, who: CharacterId) -> Option<Coins> {
        Coins::new(self.money(who)?.in_hand())
    }

    /// `do_melt` draws the description before storage wakes. No item enters the world yet.
    pub(crate) fn prepare_drop(
        &self,
        who: CharacterId,
        random: &mut impl Random,
    ) -> Option<PreparedPile> {
        let coins = self.coins_in_hand(who)?;
        Some(PreparedPile {
            coins,
            item: making::coins(coins, random),
        })
    }

    /// Drop only what the new body has now, in the room where it actually stands.
    pub(crate) fn drops_coins(
        &mut self,
        who: CharacterId,
        prepared: Option<PreparedPile>,
        random: &mut impl Random,
    ) {
        let Some((room, coins)) = self.room_of(who).zip(self.coins_in_hand(who)) else {
            return;
        };
        let same = prepared.filter(|pile| pile.coins == coins);
        let pile = self.lay_pile(Purse::Hand(who), coins, Place::Room(room), |coins| {
            same.map_or_else(|| making::coins(coins, random), |pile| pile.item)
        });
        debug_assert!(pile.is_ok(), "they have as many, and the room is there");
    }

    /// So many coins of somebody become a pile, in a place.
    pub fn new_pile(
        &mut self,
        from: Purse,
        coins: Coins,
        place: Place,
        random: &mut impl Random,
    ) -> Result<ItemId, CannotHeap> {
        self.lay_pile(from, coins, place, |coins| making::coins(coins, random))
    }

    fn lay_pile(
        &mut self,
        from: Purse,
        coins: Coins,
        place: Place,
        make: impl FnOnce(Coins) -> Item,
    ) -> Result<ItemId, CannotHeap> {
        let has = self.gold_in(from);
        let has = has.ok_or(CannotHeap::Pay(CannotPay::NoPurse))?;
        if !matches!(from, Purse::Outside(_)) && has < coins.get().into() {
            return Err(CannotHeap::Pay(CannotPay::TooLittle));
        }
        let pile = self.add_item(make(coins), place);
        let pile = pile.map_err(CannotHeap::Put)?;
        if let Err(why) = self.pay(from, Purse::Pile(pile), coins.get()) {
            self.remove_item(pile);
            return Err(CannotHeap::Pay(why));
        }
        Ok(pile)
    }

    /// Whoever takes a pile has its coins in hand, and there is no pile any more. Says how many
    /// they were. Nothing happens if they have no room for them, or if it is no pile.
    pub fn gather(&mut self, pile: ItemId, who: CharacterId) -> Result<u32, CannotPay> {
        let from = Purse::Pile(pile);
        let coins = self.gold_in(from).ok_or(CannotPay::NoPurse)? as u32;
        self.pay(from, Purse::Hand(who), coins)?;
        self.remove_item(pile);
        self.gathered_from_copy(pile, who, coins);
        Ok(coins)
    }

    /// What somebody has whose shape has it in hand. The bank knows only their own body.
    pub(super) fn money_of_both(&self, shape: CharacterId, own: CharacterId) -> Option<Money> {
        Some(self.money(shape)?.with_bank_of(self.money(own)?))
    }

    /// What somebody has in hand goes along into another body: `SwitchStuff` in magicutils.c. The
    /// monster that they become has nothing any more of what it had before. What is in the bank stays
    /// with their own body, as in the C++ server: a monster has nothing there, and is let into none.
    pub(super) fn gold_goes_along(&mut self, from: CharacterId, to: CharacterId) {
        let [from, to] = [from, to].map(Purse::Hand);
        let mut empties = |purse, into| {
            let coins = self.gold_in(purse).unwrap_or_default() as u32;
            self.pay(purse, into, coins)
        };
        let gone = empties(to, Purse::Outside(Outside::New));
        let paid = gone.and_then(|()| empties(from, to));
        paid.expect("both are there, and the other one has nothing");
    }

    /// Somebody new brings this.
    pub(super) fn brings(&mut self, who: CharacterId, money: Money, from: Outside) {
        self.gold.open(Purse::Hand(who), money.in_hand, from);
        self.gold.open(Purse::Bank(who), money.in_bank, from);
    }

    /// Somebody who is gone had this.
    pub(super) fn takes_along(&mut self, who: CharacterId, to: Outside) -> Money {
        let mut close = |purse| self.gold.close(purse, to).unwrap_or_default();
        Money {
            in_hand: close(Purse::Hand(who)),
            in_bank: close(Purse::Bank(who)),
        }
    }

    /// A new pile of coins.
    pub(super) fn heaps(&mut self, pile: ItemId, amount: u32, from: Outside) {
        self.gold.open(Purse::Pile(pile), amount, from);
    }

    /// An item is gone, and these coins with it if it was a pile.
    pub(super) fn melts(&mut self, item: ItemId, to: Outside) -> Option<u32> {
        self.gold.close(Purse::Pile(item), to)
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_gold(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut purses = 0;
        for (id, _) in self.characters.iter() {
            match self.money(id) {
                Some(_) => purses += 2,
                None => wrong.push(format!("character {id:?} has no purse")),
            }
        }
        let piles = self.things.iter().map(|(id, _)| Purse::Pile(id));
        purses += piles.filter(|pile| self.gold_in(*pile).is_some()).count();
        purses += self.lots.len();
        if self.gold.0.purses() != purses {
            wrong.push("a purse is there of somebody who is gone".to_owned());
        }
        wrong
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn a_save_has_the_live_hand_and_the_owners_bank() {
        let own = Money::new(kani::any(), kani::any());
        let acting = Money::new(kani::any(), kani::any());
        let mut seen = own.reading();
        let saved = acting.with_bank_of(own);
        assert_eq!(saved.in_hand(), acting.in_hand());
        assert_eq!(saved.in_bank(), own.in_bank());
        assert_eq!(seen.0, own.in_hand());
        let amount: u32 = kani::any();
        seen.sets_stored_coins(amount);
        assert_eq!(seen.0, amount);
        assert_eq!(acting.with_bank_of(own), saved);
        assert_eq!(saved.reading().0, acting.in_hand());
        kani::cover!(seen.0 != saved.in_hand() && own.in_bank() != acting.in_bank());
    }

    fn all_the_coins(keep: fn(Option<Coins>) -> Option<Coins>) {
        let (has, paid): (u32, u32) = (kani::any(), kani::any());
        kani::assume(has <= MOST && paid <= MOST);
        let (fits, pile) = hand_or_pile(has, paid);
        // Reach both splits before the control discards the pile.
        kani::cover!(fits > 0 && pile.is_some(), "part in each");
        kani::cover!(pile.map(Coins::get) == Some(MOST), "all in one pile");

        let pile = keep(pile);
        let coins = pile.map_or(0, Coins::get);
        assert!(fits <= MOST - has);
        assert!(u64::from(fits) + u64::from(coins) == u64::from(paid));
        assert!(pile.is_none() || has + fits == MOST);
    }

    #[kani::proof]
    fn what_does_not_fit_is_in_the_pile() {
        all_the_coins(|pile| pile);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_missing_pile_is_noticed() {
        all_the_coins(|_| None);
    }
}
