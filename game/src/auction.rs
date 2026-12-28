//! The auction: `do_auction`, `auction_update`, `leave_auction` and `end_auction` in act.obj1.c of the C++
//! server. One thing at a time is for sale, everybody who listens hears of it, and whoever bids pays at once.
//!
//! What the auction has, and who is owed what, only the [`World`](crate::world::live::World) says: see `sale`
//! in [`world::live`](crate::world::live). Here is what everybody reads, in which order, and how somebody gets
//! what they are owed: into their hands, or into their save if they are at the menu. Whoever gets something is
//! saved with it at once. If their save cannot take it, it waits for them.
//!
//! When something is sold the buyer gets the item first and then the seller gets the gold.
//! Each delivery is separate. A player in the world keeps what they received until the next
//! save succeeds. The game remembers pending deliveries only while it is running.

use rules::auction::{Asked, Over, ROUNDS, Refused};

use crate::channels::{Announced, Channel, Listening, announce};
use crate::commands::{first_that_counts, number};
use crate::find::{self, Things, Wanted, unseen};
use crate::newcomers::{Making, Parts};
use crate::player::away;
use crate::player::saving::{Saving, save};
use crate::save::Writable;
use crate::session::{Name, Rank, Reader};
use crate::sight::{is_immortal, is_player};
use crate::spells::identify;
use crate::telling::{Act, Line, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::ItemFlags;
use crate::world::live::{CannotBid, CannotOffer, CharacterId, Ended, ItemId, LotId, Others};
use crate::world::trust;

/// For things above this level, whoever bids has to have some power.
const FOR_ANYBODY: i64 = 10;

/// So much of what a thing is called comes into the log.
const LONGEST_NAME: usize = 100;

/// What this needs besides telling, the world and the files of those who play.
pub trait Auctioning: Listening + Saving + Making {
    /// Their last save, as far as it can be read. The log says why if it cannot.
    fn save_of(&mut self, player: &Name) -> Option<Writable>;
    /// Whoever is at the menu with this character reads it. Nobody does if there is none.
    fn tells_at_the_menu(
        &mut self,
        player: &Name,
        text: impl FnOnce(Reader, Rank) -> Option<Vec<u8>>,
    );
}

/// Somebody types `auction` and this behind it.
pub fn auction(game: &mut impl Auctioning, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let Some(is) = world.character(who).filter(|is| is_player(is)) else {
        return;
    };
    let is_god = is_immortal(is, &world.rank(who));
    let (word, rest) = first_that_counts(argument);
    match &word[..] {
        b"" => shows(game, who),
        b"stop" if is_god => stops(game, who),
        b"listen" => listens(game, who, true),
        b"deaf" => listens(game, who, false),
        b"help" => helps(game, who, is_god),
        b"bid" => bids(game, who, rest),
        _ => offers(game, who, Wanted::read(&word), rest),
    }
}

fn says(game: &mut impl Auctioning, text: &[u8]) {
    announce(game, Announced::Auction, text);
}

/// What somebody reads of the thing.
fn called(game: &impl Auctioning, item: ItemId) -> Vec<u8> {
    let is = game.world().item(item);
    let name = is.map(|item| item.short_description.as_bytes());
    name.unwrap_or_default().to_vec()
}

fn shows(game: &mut impl Auctioning, who: CharacterId) {
    let Some(sale) = game.world().for_sale() else {
        return game.tell(who, Line::colored(b"$CwAuction WHAT?\n\r"));
    };
    let item = sale.item;
    let text = match sale.price {
        0 => "$CcNo bids on this item have been received.\n\r".to_owned(),
        price => format!("$CcCurrent bid on this item is$CY {price}$Cc gold.\n\r"),
    };
    game.tell(who, Line::colored(&text));
    let about = game.world().item(item).map(|item| identify::describe(item));
    game.tell(who, &about.unwrap_or_default());
}

fn listens(game: &mut impl Auctioning, who: CharacterId, on: bool) {
    let world = game.world_mut();
    let blocked = world.blocked(who).with(Channel::Auction, on);
    world.block(who, blocked);
    let text = match on {
        true => "$CcYou will be able to monitor auctions now.\n\r",
        false => "$CcYou are deaf to the auctioneer now.\n\r",
    };
    game.tell(who, Line::colored(text));
}

fn helps(game: &mut impl Auctioning, who: CharacterId, is_god: bool) {
    game.tell(who, Line::colored(b"$CCAuction Help---\n\r$CN"));
    game.tell(
        who,
        "   auction (no parameters)     -- will show the current item stats\n\r\
         \x20  auction <itemname> <minbid> -- auctions item starting at minbid\n\r\
         \x20  auction bid <bidamount>     -- Bids on the current item\n\r\
         \x20  auction listen              -- turns the channel on\n\r\
         \x20  auction deafen              -- turns the channel off\n\r\
         \x20  auction help                -- this list\n\r",
    );
    if is_god {
        let text = " * auction stop                -- stops the auction and gives item to you.\n\r";
        game.tell(who, text);
    }
}

/// Somebody wants to sell something that they carry.
fn offers(game: &mut impl Auctioning, who: CharacterId, what: Wanted, rest: &[u8]) {
    let item = find::item(game, who, what, Things::Carried);
    let (least, _) = first_that_counts(rest);
    let Some(least) = Asked::typed(number(&least).unwrap_or(0)) else {
        let text = b"$CYExqueeeeze me? $CcWhat kind of minimum bid is that?\n\r";
        return game.tell(who, Line::colored(text));
    };
    let Some(item) = item else {
        let text = b"$CcEither you aren't carrying that, or you can't see it.\n\r";
        return game.tell(who, Line::colored(text));
    };
    if let Err(text) = may_be_sold(game, who, item) {
        return game.tell(who, Line::colored(text));
    }
    match game.world_mut().offers(who, item, least) {
        Ok(()) => {}
        Err(CannotOffer::OneAtATime) => {
            let text = b"$CcSomeone frowns and says 'One auction at a time please.'\n\r";
            return game.tell(who, Line::colored(text));
        }
        // They carry it, as it was found there.
        Err(CannotOffer::NotTheirs) => return,
    }
    let name = called(game, item);
    let words = [b"$CcA new item has been received:$CG ", &name[..], b".\n\r"];
    says(game, &words.concat());
    says(
        game,
        format!("$CwMinimum bid on item:$CY {}$Cw coins\n\r", least.coins()).as_bytes(),
    );
}

/// Whether the auctioneer takes it, or what they say.
fn may_be_sold(game: &impl Auctioning, who: CharacterId, item: ItemId) -> Result<(), &'static str> {
    let world = game.world();
    if world.rank(who).trust >= trust::IMPLEMENTOR {
        return Ok(());
    }
    let is = world.item(item);
    if is.is_some_and(|item| item.flags.has(ItemFlags::NODROP)) {
        return Err("$CcOh sure... Try to auction a cursed item!\n\r");
    }
    // Whoever has to wait reads that first.
    let is_free = world.for_sale().is_none();
    let kind = is.and_then(|item| item.kind.known());
    let is_wanted = matches!(
        kind,
        Some(
            ItemKind::Weapon
                | ItemKind::Armor
                | ItemKind::Staff
                | ItemKind::Wand
                | ItemKind::Scroll
        )
    );
    match is_free && !is_wanted {
        true => Err("$CRYou cannot auction that!\n\r"),
        false => Ok(()),
    }
}

fn bids(game: &mut impl Auctioning, who: CharacterId, rest: &[u8]) {
    let world = game.world();
    let Some(sale) = world.for_sale() else {
        let text = b"$CcThere isn't anything being auctioned right now.\n\r";
        return game.tell(who, Line::colored(text));
    };
    let item = sale.item;
    if world.player_name(who) == Some(sale.seller) {
        let text = b"$CcSure Sure... try and bid on your own item!\n\r";
        return game.tell(who, Line::colored(text));
    }
    let needs = world.item(item).map_or(0, |item| item.level);
    let level = world.character(who).map_or(0, |is| is.life().level());
    if needs > FOR_ANYBODY && i64::from(level) < needs.saturating_mul(4) / 5 {
        return game.tell(who, "I'm afraid you're too low level to bid on this.\n");
    }
    // do_auction reads the whole remainder with atoi, unlike the minimum bid.
    if rest.is_empty() {
        return game.tell(who, Line::colored(b"$CcBid how much?\n\r"));
    }
    let typed = number(rest).unwrap_or(0);
    let amount = match world.may_bid(who, typed) {
        Ok(amount) => amount,
        Err(why) => return refuses(game, who, why),
    };
    // Whoever has bid before has their gold back first, also if it is the same one.
    if let Some(bid) = game.world_mut().gives_back_the_bid() {
        gets(game, bid);
    }
    if let Err(why) = game.world_mut().bids(who, typed) {
        return refuses(game, who, why);
    }
    let name = called(game, item);
    let words = format!("$CcA bid of$CY {amount}$Cc gold has been received on $CG");
    says(game, &[words.as_bytes(), &name, b".\n\r"].concat());
}

fn refuses(game: &mut impl Auctioning, who: CharacterId, why: CannotBid) {
    let text = match why {
        CannotBid::Refused(Refused::TooLow) => {
            "$CwYou must bid at least 100  coins over the current bid.\n\r"
        }
        CannotBid::Refused(Refused::TooPoor) => "$CwYou don't have that much money!\n\r",
        CannotBid::NothingForSale | CannotBid::NotTheirs => return,
    };
    game.tell(who, Line::colored(text));
}

/// A god stops the auction, and has the thing.
fn stops(game: &mut impl Auctioning, who: CharacterId) {
    let Some(item) = game.world().for_sale().map(|sale| sale.item) else {
        return game.tell(who, "There is no auction going on you can stop.\n\r");
    };
    let name = called(game, item);
    let words: [&[u8]; 3] = [
        b"$CcSale of$CG ",
        &name,
        b"$Cc has been stopped by God. Item confiscated.\n\r",
    ];
    says(game, &words.concat());
    let others = Others {
        god: game.world().player_name(who).cloned(),
        grocer: None,
    };
    let ended = game.world_mut().sale_ends(Over::Stopped, others);
    let Ended { thing, gold } = ended.unwrap_or_default();
    thing.map(|lot| gets(game, lot));
    returns(game, gold);
}

/// The bid of a sale that is called off comes back.
fn returns(game: &mut impl Auctioning, gold: Option<LotId>) {
    let Some(lot) = gold else { return };
    let to = game.world().due(lot).map(|due| due.to.clone());
    if gets(game, lot)
        && let Some(to) = to
    {
        reads(
            game,
            &to,
            Line::colored(b"$CcYour money has been returned.\n\r"),
        );
    }
}

/// A player reads this wherever they are: in the game, in any shape, or at the menu.
fn reads(game: &mut impl Auctioning, player: &Name, line: Line<'_>) {
    match game.world().find_player(player) {
        Some(own) => {
            let body = game.world().body_of(own);
            game.tell(body, line);
        }
        None => game.tells_at_the_menu(player, |reader, _| Some(line.sent(reader.colors))),
    }
}

/// Every 20 seconds and before a player's file gets another name.
pub(crate) fn pay_what_is_owed(game: &mut impl Auctioning) {
    pays_what_is_owed(game, false);
}

/// Every 20 seconds. First everybody gets what they are owed, and then the sale is a round nearer to its
/// end.
pub fn round(game: &mut impl Auctioning) {
    pay_what_is_owed(game);
    let Some(rounds) = game.world_mut().another_round() else {
        return;
    };
    let Some(sale) = game.world().for_sale() else {
        return;
    };
    let (item, price, bidder) = (sale.item, sale.price, sale.bidder.cloned());
    let name = called(game, item);
    if rounds < ROUNDS {
        let time = if rounds == 1 { "once" } else { "twice" };
        let words = match price {
            0 => format!(":$Cc going {time} (no bid received yet).\n\r"),
            price => format!(":$Cc going {time} for $CY{price}.\n\r"),
        };
        return says(game, &[b"$CG", &name[..], words.as_bytes()].concat());
    }
    match bidder {
        Some(buyer) => is_sold(game, &buyer, item, price),
        None => nobody_wants_it(game, item),
    }
}

fn is_sold(game: &mut impl Auctioning, buyer: &Name, item: ItemId, price: u32) {
    let name = called(game, item);
    let whom = looks_like(game, buyer);
    let coins = format!(" for $CY{price}.\n\r");
    let words = [b"$CG", &name[..], b" $Ccsold to ", &whom, coins.as_bytes()].concat();
    says(game, &words);
    comes_to(
        game,
        buyer,
        item,
        "$CBThe auctioneer appears before you in a puff of smoke and hands you $p.\n\r",
        "$CBThe auctioneer appears before $n, and hands $m $p\n\r",
    );
    let ended = game.world_mut().sale_ends(Over::Struck, Others::default());
    let Ended { thing, gold } = ended.unwrap_or_default();
    thing.map(|lot| gets(game, lot));
    says(game, b"$CCAuction Concluded.\n\r");
    gold.map(|lot| gets(game, lot));
}

/// What everybody reads of a buyer: how their shape looks, or their name.
fn looks_like(game: &impl Auctioning, player: &Name) -> Vec<u8> {
    let world = game.world();
    let own = world.find_player(player);
    let shape = own
        .map(|own| world.body_of(own))
        .filter(|body| own != Some(*body));
    match shape.and_then(|shape| world.character(shape)) {
        Some(shape) => shape.about().short_description.as_bytes().to_vec(),
        None => player.as_bytes().to_vec(),
    }
}

/// The auctioneer brings somebody the thing, and the room sees it if they are in one.
fn comes_to(
    game: &mut impl Auctioning,
    player: &Name,
    item: ItemId,
    text: &'static str,
    room: &'static str,
) {
    let Some(own) = game.world().find_player(player) else {
        // At the menu there is no room. A god can still see the delivery.
        let name = called(game, item);
        return game.tells_at_the_menu(player, |reader, rank| {
            crate::sight::sees_self_at_the_menu(rank)
                .then(|| crate::telling::delivery(text, &name, reader.colors))
        });
    };
    let body = game.world().body_of(own);
    game.act(&Act::new(text, body).with(item).hidden(), To::Actor);
    game.act(&Act::new(room, body).with(item).hidden(), To::Room);
}

fn nobody_wants_it(game: &mut impl Auctioning, item: ItemId) {
    let name = called(game, item);
    let words: [&[u8]; 3] = [
        b"$CcNo bids received for $CG",
        &name,
        b"$CN$Cc - Item Kept by Auction Inc.\n\r",
    ];
    says(game, &words.concat());
    let others = Others {
        god: None,
        grocer: unseen::person(game.world(), Wanted::read(b"grocer")),
    };
    // Nobody has bid, so nobody is owed anything.
    let _ = game.world_mut().sale_ends(Over::Struck, others);
}

/// The connection of this player is gone, or their body is without one. An auction does not go on without its
/// seller, nor without whoever has bid last: `leave_auction`.
pub fn is_left_by(game: &mut impl Auctioning, player: &Name) {
    let Some(sale) = game.world().for_sale() else {
        return;
    };
    let item = sale.item;
    if sale.bidder == Some(player) {
        let seller = sale.seller.clone();
        says(
            game,
            b"Auction cancelled by the strange disappearance of the buyer!\n\r",
        );
        says(game, b"Item returned to seller.\n\r");
        comes_to(
            game,
            &seller,
            item,
            "The auctioneer appears before you to return $p to you.\n\r",
            "The auctioneer appears before $n to return $p to $m.\n\r",
        );
        ends(game, Over::BidderIsGone);
    } else if sale.seller == player {
        says(game, b"Auction cancelled...  Someone stole the seller!\n\r");
        says(game, b"Item kept by Auction Inc.\n\r");
        ends(game, Over::SellerIsGone);
    }
}

/// Nobody is there any more with this character: at the menu the connection is gone, and in the game the body
/// of somebody without one. They win no vote either: `forget_char`.
pub fn is_gone(game: &mut impl Auctioning, player: &Name) {
    is_left_by(game, player);
    game.world_mut().election_mut().is_left_by(player);
}

/// The thing goes back to the seller, and then the bid to whoever has bid.
fn ends(game: &mut impl Auctioning, why: Over) {
    let ended = game.world_mut().sale_ends(why, Others::default());
    let Ended { thing, gold } = ended.unwrap_or_default();
    thing.map(|lot| gets(game, lot));
    returns(game, gold);
}

/// `leave_auction` for an item. Closing a sale takes the item out of the game with the lot.
/// True if it was for sale and is now gone.
#[must_use]
pub fn vanishes(game: &mut impl Auctioning, item: ItemId) -> bool {
    if game
        .world()
        .for_sale()
        .is_some_and(|sale| sale.item == item)
    {
        says(game, b"Auction cancelled...  The item has vanished!\n\r");
        ends(game, Over::ThingIsGone);
        true
    } else {
        false
    }
}

/// The game ends in good order, and the connections are still there: `end_auction`. Whoever is owed something
/// has it now or never.
pub fn game_ends(game: &mut impl Auctioning) {
    if game.world().for_sale().is_some() {
        let text = b"Auction cancelled, as the game ends.  Everybody gets back what is theirs.\n\r";
        says(game, text);
        ends(game, Over::GameEnds);
    }
    pays_what_is_owed(game, true);
}

/// Each for whom something waits gets it, if it is time for the next try or they are in the game:
/// `pay_what_is_owed`.
fn pays_what_is_owed(game: &mut impl Auctioning, is_last: bool) {
    for lot in game.world().all_owed() {
        let world = game.world_mut();
        let Some(to) = world.due(lot).map(|due| due.to.clone()) else {
            continue;
        };
        let is_here = world.find_player(&to).is_some();
        if !is_here && !world.waits_a_round(lot) && !is_last {
            continue;
        }
        if !into_their_hands(game, lot) && !into_their_save(game, lot) {
            game.world_mut().waits_longer(lot);
        } else if is_here {
            let text = "You get what the game could not store for you.\n\r";
            reads(game, &to, text.into());
        }
    }
}

/// Whoever is owed this gets it now, or it waits for them and they read so. True if they have it:
/// `give_from_auction`.
pub(crate) fn gets(game: &mut impl Auctioning, lot: LotId) -> bool {
    if into_their_hands(game, lot) || into_their_save(game, lot) {
        return true;
    }
    let Some(due) = game.world().due(lot) else {
        return false;
    };
    let (to, gold, hero_points) = (due.to.clone(), due.gold, due.hero_points);
    let item = due.item.and_then(|item| game.world().item(item));
    let item = item.map_or(&b"nothing"[..], |item| item.name.as_bytes());
    let item = item.get(..LONGEST_NAME).unwrap_or(item);
    let words = [
        b"The save of ",
        to.as_bytes(),
        format!(" cannot take {gold} coins, ").as_bytes(),
        item,
        format!(" and {hero_points} hero points").as_bytes(),
    ]
    .concat();
    crate::channels::log::all_gods_read(game, &words);
    let text = "The game cannot store what is yours now. It waits for you.\n\r";
    reads(game, &to, text.into());
    false
}

/// They are in the game and carry it now, in whatever shape. They are saved with it. If that fails, any later
/// save does it.
fn into_their_hands(game: &mut impl Auctioning, lot: LotId) -> bool {
    let Parts { world, random, .. } = game.parts();
    let has_it = world.hands_over_what_is_owed(lot, random);
    if let Some(body) = has_it {
        save(game, body, false);
    }
    has_it.is_some()
}

/// They are not in the game, and so their save is all that there is of them. Nothing has changed unless it is
/// in there.
fn into_their_save(game: &mut impl Auctioning, lot: LotId) -> bool {
    let to = game.world().due(lot).map(|due| due.to.clone());
    let save = to.and_then(|to| game.save_of(&to));
    let Some(save) = save else { return false };
    // That read may already have settled this payment.
    if game.world().due(lot).is_none() {
        return true;
    }
    let Some(save) = away::pay(&mut game.parts(), save, lot) else {
        return false;
    };
    let kept = game.keeps(save);
    // The server reads the save again while keeping it. That read can have
    // confirmed this very payment and closed the lot.
    let world = game.world_mut();
    world.due(lot).is_none() || world.is_in_their_save(lot, &kept)
}
