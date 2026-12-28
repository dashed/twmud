//! What the auction has: the thing that is for sale, what was bid for it, and what is somebody's who could
//! not have it yet. [`crate::auction`] says what everybody reads of it.
//!
//! A gift that a master refuses and a rod that Lattimore cannot put in the
//! giver's hand have lots of their own, without an offer, a bid or a debt.
//!
//! Each of these is a [`Lot`]. A lot is a [`Place`] and a [`Purse`] of its own, so its thing and its gold are
//! nowhere else, and there is one lot for sale at most. That gold which somebody has bid is with the bidder, the
//! auction or the seller, at any moment, comes from three things:
//!
//! - Nobody but this file puts something into a lot, or takes it out: [`World::put`] refuses that, and the
//!   semguard rule `gold-for-a-reason` knows who may name the purse of one.
//! - A sale ends in one step, and [`rules::auction::end`] says who has what then. What goes to somebody is
//!   *owed* from that step on, in a lot of its own. So nobody can end a sale and forget the bidder.
//! - What is owed stays until somebody shows that they have it: they are in the world and it is in their hands,
//!   or their save has it, whether or not its folder could be flushed. It is nobody's any more
//!   when their save is gone for good ([`World::save_is_gone`]).
//!
//! Who sells, who has bid and who is owed something is a player and not a body: they may change their
//! shape, die, and come back from the menu in another one. If they get another name, they have it here too.
//!
//! What is owed is in no file. When the server is killed it is gone, as in the C++ server.

use rules::auction::{self, Asked, End, Over, Refused, Whose};

use super::arena::Id;
use super::money::{CannotPay, LotEnd, Outside, Purse, hand_or_pile};
use super::{CharacterId, ItemId, Place, World, enter};
use crate::random::Random;
use crate::save::{FileName, InFile, Installed, Save};
use crate::session::Name;

pub type LotId = Id<Lot>;

/// So many rounds of the auction are an hour. Nobody who is not in the game waits longer for the next try.
const LONGEST_WAIT: u8 = 180;

/// See the head of this module. What is in it, its place and its purse say.
#[derive(Debug)]
pub struct Lot(Is);

#[derive(Debug)]
enum Is {
    ForSale(Sale),
    Owed(Owed),
    Unclaimed,
}

/// Only the same giver can have this item back, even after a move.
#[must_use]
pub(crate) struct RefusedGift {
    from: CharacterId,
    item: ItemId,
    lot: LotId,
}

impl RefusedGift {
    pub(crate) fn goes_back(self, world: &mut World) -> bool {
        let Self { from, item, lot } = self;
        if world.place(item) != Some(Place::Lot(lot)) {
            // Removing the item already closed its lot.
            return false;
        }
        // If the giver has left, closing the lot also removes its contents.
        let back = world.goes(item, Place::Carried(from)).is_ok();
        world.close_lot(lot, LotEnd::Empty);
        back
    }
}

#[derive(Debug)]
struct Sale {
    seller: Name,
    /// The least that they want. After the first bid that counts.
    least: u32,
    bidder: Option<Name>,
    /// So many rounds have gone by since the last bid.
    rounds: u8,
}

#[derive(Debug)]
struct Owed {
    to: Name,
    hero_points: i32,
    /// Nobody tries for so many rounds, unless they are in the game.
    wait: u8,
    /// The same before the last try.
    waited: u8,
    // How the save will differ if the last swap, whose result nobody could read, went through.
    attempt: Attempt,
}

/// A payment changes one of these amounts. Before any other change to the same
/// file, its next read must find either the old save or precisely these amounts. See
/// [`Saves`](crate::player::away::Saves) and [`read`](crate::player::away::read).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Receipt {
    coins: i32,
    things: usize,
    hero: i32,
}

impl Receipt {
    fn of(save: &Save) -> Receipt {
        Receipt {
            coins: save.character.points.gold,
            things: save.items.len(),
            hero: save.character.points.hero,
        }
    }
}

/// A single attempt to pay through a file. There is only one possible writer
/// and it must read that file before it can change it again.
#[derive(Debug, Default)]
struct Attempt(Option<Receipt>);

impl Attempt {
    fn waiting(&self) -> bool {
        self.0.is_some()
    }

    fn begins(&mut self, receipt: Receipt) -> Option<()> {
        if self.waiting() {
            return None;
        }
        self.0 = Some(receipt);
        Some(())
    }

    /// The outcome once we can read the file. A save with an older name is the old file too.
    fn sees(&self, now: Option<Receipt>) -> InFile {
        if self.waiting() && now == self.0 {
            InFile::This
        } else {
            InFile::Last
        }
    }

    /// An unreadable file proves neither that the payment failed nor that it succeeded.
    fn has_it(&mut self, file: InFile) -> bool {
        if file == InFile::Unknown {
            return false;
        }
        self.0.take().is_some() && file.has_it()
    }
}

/// What is for sale now, for whoever asks.
#[derive(Clone, Copy, Debug)]
pub struct ForSale<'a> {
    pub item: ItemId,
    pub seller: &'a Name,
    pub bidder: Option<&'a Name>,
    /// The last bid, or the least that the seller wants.
    pub price: u32,
}

/// Why nothing is offered. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotOffer {
    /// Something else is for sale.
    OneAtATime,
    /// They do not carry it, or are no player.
    NotTheirs,
}

/// Why a bid does not count. Nothing has changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotBid {
    NothingForSale,
    /// They sell it themselves, or are no player.
    NotTheirs,
    Refused(Refused),
}

/// What goes to somebody after a sale: these lots are owed now.
#[derive(Debug, Default)]
#[must_use = "they are to have it"]
pub(crate) struct Ended {
    pub(crate) thing: Option<LotId>,
    pub(crate) gold: Option<LotId>,
}

/// Who else can get what was for sale.
#[derive(Clone, Debug, Default)]
pub(crate) struct Others {
    /// Whoever has stopped it.
    pub(crate) god: Option<Name>,
    pub(crate) grocer: Option<CharacterId>,
}

/// What is owed to somebody, for whoever writes it into their save.
#[derive(Debug)]
pub(crate) struct Due<'a> {
    pub(crate) to: &'a Name,
    pub(crate) gold: u32,
    pub(crate) item: Option<ItemId>,
    pub(crate) hero_points: i32,
}

impl World {
    fn sale(&self) -> Option<(LotId, &Sale)> {
        self.lots.iter().find_map(|(id, lot)| match &lot.0 {
            Is::ForSale(sale) => Some((id, sale)),
            Is::Owed(_) | Is::Unclaimed => None,
        })
    }

    fn sale_mut(&mut self) -> Option<(LotId, &mut Sale)> {
        let (id, _) = self.sale()?;
        match &mut self.lots.get_mut(id)?.0 {
            Is::ForSale(sale) => Some((id, sale)),
            Is::Owed(_) | Is::Unclaimed => None,
        }
    }

    fn owed(&self, lot: LotId) -> Option<&Owed> {
        match &self.lots.get(lot)?.0 {
            Is::Owed(owed) => Some(owed),
            Is::ForSale(_) | Is::Unclaimed => None,
        }
    }

    pub(super) fn is_lot(&self, lot: LotId) -> bool {
        self.lots.get(lot).is_some()
    }

    pub fn for_sale(&self) -> Option<ForSale<'_>> {
        let (lot, sale) = self.sale()?;
        Some(ForSale {
            item: self.items_in(Place::Lot(lot)).next()?,
            seller: &sale.seller,
            bidder: sale.bidder.as_ref(),
            price: match sale.bidder {
                Some(_) => self.gold_of_lot(lot),
                None => sale.least,
            },
        })
    }

    fn gold_of_lot(&self, lot: LotId) -> u32 {
        let gold = self.gold_in(Purse::Lot(lot));
        gold.and_then(|gold| u32::try_from(gold).ok())
            .unwrap_or_default()
    }

    /// Whether they sell or have bid last. In any shape.
    pub fn is_in_a_sale(&self, who: CharacterId) -> bool {
        let is_in = |(_, sale): (_, &Sale)| {
            let name = self.player_name(who)?;
            Some(sale.seller == *name || sale.bidder.as_ref() == Some(name))
        };
        self.sale().and_then(is_in).unwrap_or(false)
    }

    /// Whose body this is, or who is in it. None for a monster with nobody in it.
    pub(crate) fn player_name(&self, who: CharacterId) -> Option<&Name> {
        let own = self.character(self.who_is(who))?;
        Some(own.login()?.name())
    }

    fn new_lot(&mut self, is: Is) -> LotId {
        let lot = enter(&mut self.lots, Lot(is));
        self.gold.opens_a_lot(lot);
        lot
    }

    /// Close its purse first. Only the lot owner can take away what remains.
    fn close_lot(&mut self, lot: LotId, end: LotEnd) {
        if !self.gold.closes_a_lot(lot, end) {
            return;
        }
        self.lots.remove(lot);
        let rest: Vec<_> = self.items_in(Place::Lot(lot)).collect();
        for item in rest {
            self.remove_item(item);
        }
    }

    fn sets_aside(&mut self, who: CharacterId, item: ItemId) -> Option<LotId> {
        if self.place(item) != Some(Place::Carried(who)) {
            return None;
        }
        let lot = self.new_lot(Is::Unclaimed);
        self.changes_hands(item, Place::Lot(lot));
        Some(lot)
    }

    /// The room hears both replies while the offering is out of the giver's hands.
    pub(crate) fn refuses_gift(&mut self, from: CharacterId, item: ItemId) -> Option<RefusedGift> {
        let lot = self.sets_aside(from, item)?;
        Some(RefusedGift { from, item, lot })
    }

    /// The rod stays in the world until it is removed by name.
    pub(crate) fn leaves_the_rod_unclaimed(&mut self, who: CharacterId, rod: ItemId) {
        let _ = self.sets_aside(who, rod);
    }

    /// Something that somebody carries is for sale from now on, and not theirs until it comes back.
    pub fn offers(
        &mut self,
        who: CharacterId,
        item: ItemId,
        least: Asked,
    ) -> Result<(), CannotOffer> {
        if self.sale().is_some() {
            return Err(CannotOffer::OneAtATime);
        }
        let seller = self.player_name(who).cloned();
        let is_theirs = self.place(item) == Some(Place::Carried(who));
        let seller = seller.filter(|_| is_theirs).ok_or(CannotOffer::NotTheirs)?;
        let lot = self.new_lot(Is::ForSale(Sale {
            seller,
            least: least.coins(),
            bidder: None,
            rounds: 0,
        }));
        self.changes_hands(item, Place::Lot(lot));
        Ok(())
    }

    /// Whether somebody can bid the number that they have typed now, and how much that is: [`auction::bid`].
    pub fn may_bid(&self, who: CharacterId, number: i32) -> Result<u32, CannotBid> {
        let sale = self.for_sale().ok_or(CannotBid::NothingForSale)?;
        let name = self.player_name(who).ok_or(CannotBid::NotTheirs)?;
        if name == sale.seller {
            return Err(CannotBid::NotTheirs);
        }
        let has = self.gold_in(Purse::Hand(who)).unwrap_or_default();
        let has = u32::try_from(has).unwrap_or_default();
        auction::bid(number, sale.price, has).map_err(CannotBid::Refused)
    }

    /// Whoever has bid last is to have it back, as somebody bids more. The price stays until they do:
    /// [`World::bids`].
    pub(crate) fn gives_back_the_bid(&mut self) -> Option<LotId> {
        let price = self.for_sale()?.price;
        let (lot, sale) = self.sale_mut()?;
        let bidder = sale.bidder.take()?;
        sale.least = price;
        Some(self.owe(bidder, Some(lot), None, 0))
    }

    /// Somebody pays this for what is for sale. The auction has it from now on, and begins from the start.
    pub(crate) fn bids(&mut self, who: CharacterId, number: i32) -> Result<(), CannotBid> {
        let amount = self.may_bid(who, number)?;
        let name = self.player_name(who).cloned();
        let (lot, sale) = self.sale().ok_or(CannotBid::NothingForSale)?;
        // Theirs would be lost in it.
        if sale.bidder.is_some() {
            return Err(CannotBid::NotTheirs);
        }
        let paid = self.pay(Purse::Hand(who), Purse::Lot(lot), amount);
        paid.map_err(|_: CannotPay| CannotBid::Refused(Refused::TooPoor))?;
        if let Some((_, sale)) = self.sale_mut() {
            sale.bidder = name;
            sale.rounds = 0;
        }
        Ok(())
    }

    /// Another round has gone by without a bid: so many now, up to [`auction::ROUNDS`], and then the sale has
    /// to end.
    pub(crate) fn another_round(&mut self) -> Option<u8> {
        let (_, sale) = self.sale_mut()?;
        sale.rounds = (sale.rounds + 1).min(auction::ROUNDS);
        Some(sale.rounds)
    }

    /// The sale ends, and everybody is owed what is theirs. Nothing if nothing is for sale.
    pub(crate) fn sale_ends(&mut self, why: Over, others: Others) -> Option<Ended> {
        let (lot, sale) = self.sale()?;
        let (seller, bidder) = (sale.seller.clone(), sale.bidder.clone());
        let End { thing, gold } = auction::end(why, bidder.is_some());
        let player = |whose| match whose {
            Whose::Seller => Some(seller.clone()),
            Whose::Bidder => bidder.clone(),
            Whose::God => others.god.clone(),
            Whose::Grocer | Whose::Nobodys => None,
        };
        let item = self.items_in(Place::Lot(lot)).next();
        let grocer = others.grocer.filter(|_| thing == Whose::Grocer);
        let grocer = grocer.filter(|grocer| self.character(*grocer).is_some());
        let mut ended = Ended::default();
        match (item, player(thing)) {
            (Some(item), Some(to)) => ended.thing = Some(self.owe(to, None, Some(item), 0)),
            (Some(item), None) => {
                if let Some(grocer) = grocer {
                    self.changes_hands(item, Place::Carried(grocer));
                }
                // Or it goes with the lot.
            }
            (None, _) => {}
        }
        ended.gold = player(gold).map(|to| self.owe(to, Some(lot), None, 0));
        self.close_lot(lot, LotEnd::To(Outside::Forfeit));
        Some(ended)
    }

    /// To or from a lot. Both ends are there, as whoever calls this has just asked for them.
    fn changes_hands(&mut self, item: ItemId, place: Place) {
        let gone = self.goes(item, place);
        debug_assert!(gone.is_ok(), "{item:?} cannot go to {place:?}: {gone:?}");
    }

    /// This is somebody's from now on: all gold of another lot, an item, or points for what a hero does.
    fn owe(
        &mut self,
        to: Name,
        gold_of: Option<LotId>,
        item: Option<ItemId>,
        hero_points: i32,
    ) -> LotId {
        let lot = self.new_lot(Is::Owed(Owed {
            to,
            hero_points,
            wait: 1,
            waited: 1,
            attempt: Attempt::default(),
        }));
        if let Some(of) = gold_of {
            let gold = self.gold_of_lot(of);
            let paid = self.pay(Purse::Lot(of), Purse::Lot(lot), gold);
            debug_assert_eq!(paid, Ok(()), "it is there, and the new one is empty");
        }
        if let Some(item) = item {
            self.changes_hands(item, Place::Lot(lot));
        }
        lot
    }

    /// Whoever has won a vote gets a point.
    pub(crate) fn owes_a_hero_point(&mut self, to: Name) -> LotId {
        self.owe(to, None, None, 1)
    }

    /// The oldest first.
    pub(crate) fn all_owed(&self) -> Vec<LotId> {
        let owed = self
            .lots
            .iter()
            .filter(|(lot, _)| self.owed(*lot).is_some());
        owed.map(|(lot, _)| lot).collect()
    }

    pub(crate) fn due(&self, lot: LotId) -> Option<Due<'_>> {
        let owed = self.owed(lot)?;
        Some(Due {
            to: &owed.to,
            gold: self.gold_of_lot(lot),
            item: self.items_in(Place::Lot(lot)).next(),
            hero_points: owed.hero_points,
        })
    }

    /// Another round has gone by for whoever is owed this and not in the game. Whether it is time for the
    /// next try.
    pub(crate) fn waits_a_round(&mut self, lot: LotId) -> bool {
        let Some(Lot(Is::Owed(owed))) = self.lots.get_mut(lot) else {
            return false;
        };
        owed.wait = owed.wait.saturating_sub(1);
        owed.wait == 0
    }

    /// Their save could not take it, and so the next try is later than this one was.
    pub(crate) fn waits_longer(&mut self, lot: LotId) {
        if let Some(Lot(Is::Owed(owed))) = self.lots.get_mut(lot) {
            owed.waited = owed.waited.saturating_mul(2).min(LONGEST_WAIT);
            owed.wait = owed.waited;
        }
    }

    /// Whoever is owed this is in the game, and has it in their hands from now on, in whatever shape: that one
    /// is the answer. Of more gold than they have room for the rest is a pile among their things. None, and
    /// nothing changes, if they are not there.
    pub(crate) fn hands_over_what_is_owed(
        &mut self,
        lot: LotId,
        random: &mut impl Random,
    ) -> Option<CharacterId> {
        let Due {
            to,
            gold,
            item,
            hero_points,
        } = self.due(lot)?;
        if self.owed(lot)?.attempt.waiting() {
            return None;
        }
        let own = self.find_player(to)?;
        let body = self.body_of(own);
        let from = Purse::Lot(lot);
        let has = u32::try_from(self.gold_in(Purse::Hand(body))?).ok()?;
        let (fits, rest) = hand_or_pile(has, gold);
        if let Some(rest) = rest {
            self.new_pile(from, rest, Place::Carried(body), random)
                .ok()?;
        }
        let paid = self.pay(from, Purse::Hand(body), fits);
        debug_assert_eq!(paid, Ok(()), "there is room for it");
        if let Some(item) = item {
            self.changes_hands(item, Place::Carried(body));
        }
        // Those of a shape would end with it.
        if let Some(player) = self.player_mut(own) {
            player.learned.hero = player.learned.hero.saturating_add(hero_points);
        }
        self.close_lot(lot, LotEnd::To(Outside::Forfeit));
        Some(body)
    }

    /// One attempt to pay this debt through the file. If the swap cannot be checked right
    /// away, neither this nor any other way to pay it can go ahead before the next read.
    pub(crate) fn expects_to_see(&mut self, lot: LotId, save: &Save) -> Option<()> {
        let Lot(Is::Owed(owed)) = self.lots.get_mut(lot)? else {
            return None;
        };
        let name = save.character.names.name.as_bytes();
        if !owed.to.as_bytes().eq_ignore_ascii_case(name) {
            return None;
        }
        owed.attempt.begins(Receipt::of(save))
    }

    fn unconfirmed(&self, name: &Name) -> Option<(LotId, &Attempt)> {
        self.lots.iter().find_map(|(id, _)| {
            let owed = self.owed(id)?;
            (&owed.to == name && owed.attempt.waiting()).then_some((id, &owed.attempt))
        })
    }

    /// The name inside a save is part of the evidence of a payment.
    pub(super) fn payment_pending(&self, name: &Name) -> bool {
        self.unconfirmed(name).is_some()
    }

    /// The first good read after an uncertain swap, including a login or a change at the menu.
    /// True if the save has the payment and the world has to count it from now on.
    pub(crate) fn sees_payment(&mut self, name: &Name, save: &Save) -> bool {
        let Some((lot, attempt)) = self.unconfirmed(name) else {
            return false;
        };
        let same = save
            .character
            .names
            .name
            .as_bytes()
            .eq_ignore_ascii_case(name.as_bytes());
        let file = attempt.sees(same.then(|| Receipt::of(save)));
        self.confirm(lot, file)
    }

    /// What came of a save of whoever is owed this, with it in there. If that is in their file it is
    /// out of the game, also if a loss of power may still take it back.
    pub(crate) fn is_in_their_save(
        &mut self,
        lot: LotId,
        kept: &Result<Installed, InFile>,
    ) -> bool {
        let file = match kept {
            Ok(saved) => {
                let name = self
                    .owed(lot)
                    .and_then(|owed| FileName::of(owed.to.as_bytes()));
                if name.as_ref() != Some(saved.of()) {
                    return false;
                }
                InFile::This
            }
            Err(file) => *file,
        };
        self.confirm(lot, file)
    }

    fn confirm(&mut self, lot: LotId, file: InFile) -> bool {
        let Some(Lot(Is::Owed(owed))) = self.lots.get_mut(lot) else {
            return false;
        };
        let has_it = owed.attempt.has_it(file);
        if has_it {
            self.close_lot(lot, LotEnd::To(Outside::Save));
        }
        has_it
    }

    /// The save of this player is gone for good, and so nobody is there any more to whom something is owed:
    /// `owe_nothing`. What they sell or have bid for ends when their connection does.
    pub(super) fn owes_nothing(&mut self, name: &[u8]) {
        let is_called = |one: &Name| one.as_bytes().eq_ignore_ascii_case(name);
        let mut gone = self.all_owed();
        gone.retain(|lot| self.owed(*lot).is_some_and(|owed| is_called(&owed.to)));
        for lot in gone {
            self.close_lot(lot, LotEnd::To(Outside::Forfeit));
        }
    }

    /// Somebody has another name now, and is owed what they were owed.
    pub(super) fn lots_are_of(&mut self, old: &Name, new: &Name) {
        let lots: Vec<_> = self.lots.iter().map(|(lot, _)| lot).collect();
        for lot in lots {
            let names = match self.lots.get_mut(lot) {
                Some(Lot(Is::Owed(owed))) => [Some(&mut owed.to), None],
                Some(Lot(Is::ForSale(sale))) => [Some(&mut sale.seller), sale.bidder.as_mut()],
                Some(Lot(Is::Unclaimed)) | None => [None, None],
            };
            for name in names.into_iter().flatten().filter(|name| *name == old) {
                *name = new.clone();
            }
        }
    }

    /// What was for sale has left the game, or what was owed to somebody. So the sale is over, and the bid is
    /// owed, whoever has taken the thing away: [`World::remove_item`] asks here. Whoever has to tell of it does
    /// before.
    pub(super) fn has_lost_its_thing(&mut self, lot: LotId) {
        if matches!(self.lots.get(lot), Some(Lot(Is::Unclaimed))) {
            self.close_lot(lot, LotEnd::Empty);
        } else if self.sale().is_some_and(|(for_sale, _)| for_sale == lot) {
            let ended = self.sale_ends(Over::ThingIsGone, Others::default());
            debug_assert!(ended.is_some_and(|ended| ended.thing.is_none()));
        }
    }

    /// What does not fit, for [`World::check`].
    pub(super) fn check_lots(&self) -> Vec<String> {
        let mut wrong = Vec::new();
        let mut sales = 0;
        for (id, lot) in self.lots.iter() {
            let things = self.items_in(Place::Lot(id)).count();
            let is_right = match &lot.0 {
                Is::ForSale(sale) => {
                    sales += 1;
                    // Before the first bid there is no gold in it, and that is never 0.
                    things == 1 && sale.bidder.is_some() == (self.gold_of_lot(id) > 0)
                }
                Is::Owed(_) => things <= 1,
                Is::Unclaimed => things == 1 && self.gold_in(Purse::Lot(id)) == Some(0),
            };
            if !is_right {
                wrong.push(format!("{lot:?} has {things} things"));
            }
        }
        if sales > 1 {
            wrong.push(format!("{sales} things are for sale"));
        }
        wrong
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn amounts() -> Receipt {
        Receipt {
            coins: kani::any(),
            things: kani::any(),
            hero: kani::any(),
        }
    }

    fn once(sees: fn(&Attempt, Option<Receipt>) -> InFile) {
        let (before, after) = (amounts(), amounts());
        kani::assume(before != after);
        let installed: bool = kani::any();
        let same_name: bool = kani::any();
        let old = same_name.then_some(before);
        let found = if installed { Some(after) } else { old };

        let mut attempt = Attempt::default();
        assert!(attempt.begins(after).is_some());
        assert!(!attempt.has_it(InFile::Unknown));
        assert!(attempt.waiting());
        assert!(attempt.begins(before).is_none());
        kani::cover!(installed, "it is there");
        kani::cover!(!installed && !same_name, "it still has the old name");
        kani::cover!(!installed && same_name, "it is still owed");
        let file = sees(&attempt, found);
        assert!(attempt.has_it(file) == installed);
        assert!(!attempt.waiting());
        assert!(!attempt.has_it(file));

        // A known result settles the same question immediately.
        let mut known = Attempt::default();
        assert!(known.begins(after).is_some());
        let result = if installed {
            InFile::This
        } else {
            InFile::Last
        };
        assert!(known.has_it(result) == installed);
        assert!(!known.waiting());
        assert!(!known.has_it(result));
    }

    #[kani::proof]
    fn one_read_settles_one_attempt() {
        once(Attempt::sees);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn retrying_an_installed_payment_is_noticed() {
        once(|_, _| InFile::Last);
    }
}
