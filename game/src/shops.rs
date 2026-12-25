//! Shops: `shop.c`. A keeper sells what they carry, and makes another one of what their shop always
//! has. They buy what is of a kind that they deal in, say what they would give for it, and list
//! what there is.
//!
//! What something costs a customer is [`asked`], and what it brings them is [`given`], for whoever only
//! wants to know as for whoever sells it. Gold goes from one to the other by [`World::pay`] and nowhere
//! else, before the thing changes hands: whoever cannot pay gets nothing.
//!
//! What a keeper does in a fight is that of any citizen, and not here.

use crate::commands::{CommandNumber, without_space};
use crate::find::{self, Asked, Things, Wanted, first_letters, unseen};
use crate::gold::MOST_IN_HAND;
use crate::random::Random;
use crate::sight::trust;
use crate::speech::{self, Speaking, Tone};
use crate::telling::{Act, Telling, To};
use crate::tells;
use crate::world::code::ItemKind;
use crate::world::flags::ItemFlags;
use crate::world::live::money::{CannotPay, MOST, Outside, Purse};
use crate::world::live::{CharacterId, Item, ItemId, Kind, Place, World};
use crate::world::making::{exact_item, varied_item};
use crate::world::number::ItemNumber;
use crate::world::template::{Message, Shop};

const BUY: u16 = 56;
const SELL: u16 = 57;
const VALUE: u16 = 58;
const LIST: u16 = 59;
/// `kil` and `hi`, which begin no fight: `kill` and `hit` have other numbers.
const THREATS: [u16; 2] = [25, 70];
/// `cast`, `recite` and `use`.
const MAGIC: [u16; 3] = [84, 207, 172];
const PUKE: CommandNumber = CommandNumber(30);

/// `TRUST_DEMIGOD`: from here on somebody buys also without the gold.
const TRUST_DEMIGOD: i32 = 4;
/// Scrolls that everybody makes, which no keeper wants: `IDSCROLL1` and `IDSCROLL2`.
const NOT_WANTED: [ItemNumber; 2] = [ItemNumber(3050), ItemNumber(4102)];

const DRINKS: [&str; 16] = [
    "water",
    "beer",
    "wine",
    "ale",
    "dark ale",
    "whisky",
    "lemonade",
    "firebreather",
    "local speciality",
    "slime mold juice",
    "milk",
    "tea",
    "coffee",
    "blood",
    "salt water",
    "coca cola",
];

/// What a keeper needs besides speech and the world.
pub trait Scene: Speaking {
    /// The hour of the day, from 0 on.
    fn hour(&self) -> u8;
    /// Somebody does what this command stands for, which means nothing to the game:
    /// [`act_out`](crate::socials::act_out).
    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]);
}

/// The shop of a keeper, if they have one.
pub fn kept_by(world: &World, keeper: CharacterId) -> Option<&Shop> {
    let Kind::Monster(kind) = world.character(keeper)?.kind() else {
        return None;
    };
    world.shops().iter().find(|shop| shop.keeper == kind)
}

/// A keeper has come into the world: they have one of each thing that their shop always has, and its
/// gold. `init_shop_keeper`
pub fn opens(world: &mut World, keeper: CharacterId, random: &mut impl Random) {
    let Some(shop) = kept_by(world, keeper) else {
        return;
    };
    let (sells, gold) = (shop.sells, shop.gold.max(0).unsigned_abs());
    for number in sells {
        if let Some(kind) = world.item_kinds().find(number) {
            let one = varied_item(kind, random);
            let comes = world.add_item(one, Place::Carried(keeper));
            comes.expect("they are there, and carry what they like");
        }
    }
    let (hand, new) = (Purse::Hand(keeper), Purse::Outside(Outside::New));
    let has = world.gold_in(hand).unwrap_or_default() as u32;
    let paid = world.pay(hand, new, has);
    let paid = paid.and_then(|()| world.pay(new, hand, gold));
    paid.expect("a purse has room for what a file can say");
}

/// Somebody has typed a command where a keeper is, and this behind it. Whether the keeper takes it:
/// `SPECIAL(shop_keeper)`.
pub fn command(
    scene: &mut impl Scene,
    keeper: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let world = scene.world();
    let Some(shop) = kept_by(world, keeper).cloned() else {
        return false;
    };
    let words = without_space(argument);
    if THREATS.contains(&command.0) {
        let room = world.room_of(who);
        let whom = room.and_then(|room| unseen::person_in(world, room, Wanted::read(words)));
        if whom != Some(keeper) {
            return false;
        }
        match shop.about_attack {
            0 => tells(scene, keeper, who, b"Don't ever try that again!"),
            1 => tells(scene, keeper, who, b"Scram - midget!"),
            _ => {}
        }
        return true;
    }
    if MAGIC.contains(&command.0) {
        let text = "$N tells you 'No magic here - kid!'.";
        scene.act(&Act::new(text, who).towards(keeper), To::Actor);
        return true;
    }
    let room = world.room_of(who).and_then(|room| world.room(room));
    if !matches!(command.0, BUY..=LIST) || room.map(|room| room.number()) != Some(shop.room) {
        return false;
    }
    if let Some(text) = is_closed(&shop, scene.hour()) {
        speech::say(scene, keeper, text.as_bytes(), Tone::Plain);
        return true;
    }
    let mut deal = Deal {
        scene,
        shop,
        keeper,
        who,
    };
    match command.0 {
        BUY => deal.buy(words),
        SELL => deal.sell(words),
        VALUE => deal.value(words),
        _ => deal.list(),
    }
    true
}

/// What the keeper says to whoever comes at this hour, if the shop is not open: `is_ok`.
fn is_closed(shop: &Shop, hour: u8) -> Option<&'static str> {
    let hour = i32::from(hour);
    let [first, second] = shop.open;
    match () {
        () if hour < first.from => Some("Come back later!"),
        () if hour <= first.to => None,
        () if hour < second.from => Some("Sorry, we have closed, but come back later."),
        () if hour > second.to => Some("Sorry, come back tomorrow."),
        () => None,
    }
}

/// They tell it to somebody who is there, whether they see them or not: `keeper_tells`.
fn tells(scene: &mut impl Scene, keeper: CharacterId, who: CharacterId, words: &[u8]) {
    if !words.is_empty() {
        tells::tell_to(scene, keeper, who, words);
    }
}

/// So many coins, without what is less than one. A purse has no room for more than the most of it.
fn in_coins(price: f64) -> u32 {
    price.clamp(0.0, i32::MAX.into()) as u32
}

/// What something costs a customer now, by the list. A keeper with a tenth of their first gold or
/// less asks for more: `shopping_buy_cost`.
fn asked(shop: &Shop, has: i64, cost: i32) -> u32 {
    let cost = f64::from(cost);
    let is_poor = has <= (shop.gold / 10).into();
    let more = if is_poor { cost / 7500.0 } else { 0.0 };
    in_coins(cost * (shop.selling_factor + more))
}

/// What an item costs with the charges, or the armor class, that it has left: `cost_as_it_is`.
fn cost_as_it_is(item: &Item) -> i32 {
    let [first, most, charges, _] = item.values;
    let left = match item.kind.known() {
        Some(ItemKind::Wand | ItemKind::Staff) => charges,
        Some(ItemKind::Armor) => first,
        _ => return item.cost,
    };
    match most {
        0 => 0,
        _ => in_coins(f64::from(item.cost) * (f64::from(left) / f64::from(most))).cast_signed(),
    }
}

/// What the keeper gives for something, and what it costs from then on.
struct Given {
    coins: u32,
    cost: i32,
}

fn given(shop: &Shop, item: &Item) -> Given {
    let cost = cost_as_it_is(item);
    let coins = in_coins(f64::from(cost) * shop.buying_factor);
    Given { coins, cost }
}

/// A customer before a keeper whose shop is open.
struct Deal<'a, S> {
    scene: &'a mut S,
    shop: Shop,
    keeper: CharacterId,
    who: CharacterId,
}

impl<S: Scene> Deal<'_, S> {
    fn tells(&mut self, words: &[u8]) {
        tells(self.scene, self.keeper, self.who, words);
    }

    fn says(&mut self, which: impl Fn(&Shop) -> &Message, coins: u32) {
        let name = unseen::real_names(self.scene.world(), self.who);
        let words = which(&self.shop).said(name, coins);
        self.tells(&words);
    }

    fn has(&self, who: CharacterId) -> i64 {
        let has = self.scene.world().gold_in(Purse::Hand(who));
        has.unwrap_or_default()
    }

    /// `shopping_buy`
    fn buy(&mut self, words: &[u8]) {
        if words.is_empty() {
            return self.tells(b"what do you want to buy??");
        }
        let (count, wanted) = match Asked::read(words) {
            Asked::Some(count, wanted) => (count, wanted),
            _ => (1, Wanted::read(words)),
        };
        let shelf = Things::In(Place::Carried(self.keeper));
        let Some(first) = find::item(self.scene, self.who, wanted, shelf) else {
            return self.says(|shop| &shop.messages.shop_has_no_such_item, 0);
        };
        let world = self.scene.world();
        let most = world.most_things(self.who).unwrap_or_default();
        if world.carried_count(self.who) + usize::from(count) > most {
            return self.cannot_carry(first, "that many items");
        }
        let (mut bought, mut paid) = (0, 0_u32);
        while bought < count {
            let Some(ware) = find::item(self.scene, self.who, wanted, shelf) else {
                self.tells(b"I seem to have run out of those!\n\r");
                break;
            };
            if self.cost_of(ware) <= 0 {
                self.scene.world_mut().remove_item(ware);
                continue;
            }
            match self.buy_one(ware) {
                // Only a keeper who buys from themselves pays more than there is: a god can play one.
                Some(price) => paid = paid.saturating_add(price),
                None => break,
            }
            bought += 1;
        }
        if bought > 0 {
            self.says(|shop| &shop.messages.sold_to_player, paid);
        }
    }

    /// Says what they paid for it, or nothing if they did not get it and have read why.
    fn buy_one(&mut self, ware: ItemId) -> Option<u32> {
        let (keeper, who) = (self.keeper, self.who);
        let (cost, has) = (self.cost_of(ware), self.has(who));
        if has < asked(&self.shop, self.has(keeper), cost).into() && !self.is_a_demigod() {
            self.says(|shop| &shop.messages.player_has_no_money, 0);
            match self.shop.about_poverty {
                0 => {
                    let name = unseen::real_names(self.scene.world(), who).to_vec();
                    self.scene.acts_out(keeper, PUKE, &name);
                }
                1 => speech::emote(self.scene, keeper, b"grins happily"),
                _ => {}
            }
            return None;
        }
        let world = self.scene.world();
        let weight = world.carried_weight(who).saturating_add(world.weight(ware));
        if weight > world.most_weight(who).unwrap_or_default() {
            self.cannot_carry(ware, "that much weight");
            return None;
        }
        // A god has it for what they have.
        let price = in_coins(f64::from(cost) * self.shop.selling_factor).min(has as u32);
        let world = self.scene.world_mut();
        match world.pay(Purse::Hand(who), Purse::Hand(keeper), price) {
            Ok(()) => {}
            Err(CannotPay::TooMuch) => {
                self.tells(b"I have no room for any more gold.");
                return None;
            }
            Err(CannotPay::NoPurse | CannotPay::TooLittle) => return None,
        }
        let bought = self.hands_over(ware);
        for (text, to) in [("$n buys $p.", To::Room), ("You buy $p.", To::Actor)] {
            self.scene.act(&Act::new(text, who).with(bought), to);
        }
        Some(price)
    }

    /// Something is the customer's now: another one, if the shop always has it and it is like new.
    fn hands_over(&mut self, ware: ItemId) -> ItemId {
        let hands = Place::Carried(self.who);
        let world = self.scene.world();
        let number = world.item(ware).map(|ware| ware.number());
        let number = number.filter(|number| self.shop.sells.contains(number));
        let kind = number.and_then(|number| world.item_kinds().find(number));
        let kind = kind.filter(|kind| kind.cost == self.cost_of(ware)).cloned();
        let Some(kind) = kind else {
            let put = self.scene.world_mut().put(ware, hands);
            put.expect("whoever buys it is there");
            return ware;
        };
        let another = exact_item(&kind, self.scene.random());
        let comes = self.scene.world_mut().add_item(another, hands);
        comes.expect("whoever buys it is there")
    }

    /// `shopping_sell`
    fn sell(&mut self, words: &[u8]) {
        if words.is_empty() {
            return self.tells(b"What do you want to sell??");
        }
        let (keeper, who, wanted) = (self.keeper, self.who, Wanted::read(words));
        let Some(item) = find::item(self.scene, who, wanted, Things::Carried) else {
            return self.says(|shop| &shop.messages.player_has_no_such_item, 0);
        };
        let Some(is) = self.scene.world().item(item) else {
            return;
        };
        if is.flags.has(ItemFlags::NODROP) {
            let text = "You can't let go of it, it must be CURSED!\n\r";
            return self.scene.tell(who, text);
        }
        if !deals_in(&self.shop, is) {
            return self.says(|shop| &shop.messages.does_not_buy_this, 0);
        }
        let (given, number, kind) = (given(&self.shop, is), is.number(), is.kind.known());
        let coins = i64::from(given.coins);
        if self.has(keeper) < coins {
            return self.says(|shop| &shop.messages.shop_has_no_money, 0);
        }
        let has = self.has(who);
        // Whoever has just as much as that may still sell, and gets nothing as a gift.
        if has > MOST_IN_HAND || has + coins > MOST.into() {
            let text = "You can not possibly carry any more coins!  Visit the bank.\n\r";
            return self.scene.tell(who, text);
        }
        if NOT_WANTED.contains(&number) {
            return self.tells(b"I do not need any of those!");
        }
        let paid = self
            .scene
            .world_mut()
            .pay(Purse::Hand(keeper), Purse::Hand(who), given.coins);
        if paid.is_err() {
            return;
        }
        if let Some(item) = self.scene.world_mut().item_mut(item) {
            item.cost = given.cost;
        }
        self.scene
            .act(&Act::new("$n sells $p.", who).with(item), To::Room);
        self.says(|shop| &shop.messages.bought_from_player, given.coins);
        let name = self.short(item);
        let text = [b"The shopkeeper now has ", &name[..], b".\n\r"].concat();
        self.scene.tell(who, &text);

        // They keep one of each name, and no trash.
        let shelf = Place::Carried(keeper);
        let world = self.scene.world_mut();
        let has_one = unseen::item_in(world, shelf, wanted).is_some();
        if has_one || kind == Some(ItemKind::Trash) {
            world.remove_item(item);
        } else {
            let put = world.put(item, shelf);
            put.expect("the keeper is there");
        }
    }

    /// `shopping_value`
    fn value(&mut self, words: &[u8]) {
        if words.is_empty() {
            return self.tells(b"What do you want me to valuate??");
        }
        let item = find::item(self.scene, self.who, Wanted::read(words), Things::Carried);
        let Some(is) = item.and_then(|item| self.scene.world().item(item)) else {
            return self.says(|shop| &shop.messages.player_has_no_such_item, 0);
        };
        if !deals_in(&self.shop, is) {
            return self.says(|shop| &shop.messages.does_not_buy_this, 0);
        }
        let coins = given(&self.shop, is).coins;
        let text = format!("I'll give you {coins} gold coins for that!");
        self.tells(text.as_bytes());
    }

    /// `shopping_list`
    fn list(&mut self) {
        self.scene.tell(self.who, "You can buy:\n\r");
        let world = self.scene.world();
        let has = self.has(self.keeper);
        let mut lines = Vec::new();
        for ware in world.items_in(Place::Carried(self.keeper)) {
            let Some(is) = world.item(ware).filter(|is| is.cost > 0) else {
                continue;
            };
            if !crate::sight::can_see_item(self.scene, self.who, ware) {
                continue;
            }
            let mut line = is.short_description.as_bytes().to_vec();
            if is.kind.known() == Some(ItemKind::DrinkContainer) && is.values[1] != 0 {
                let drink = usize::try_from(is.values[2]).ok();
                let drink = drink.and_then(|drink| DRINKS.get(drink));
                line.extend([" of ", drink.unwrap_or(&"UNDEFINED")].concat().bytes());
            }
            let price = asked(&self.shop, has, is.cost);
            line.extend(format!(" for {price} gold coins.\n\r").bytes());
            line[0].make_ascii_uppercase();
            lines.push(line);
        }
        if lines.is_empty() {
            self.scene.tell(self.who, "Nothing!!\n\r");
        }
        for line in lines {
            self.scene.tell(self.who, &line);
        }
    }

    fn cost_of(&self, ware: ItemId) -> i32 {
        self.scene.world().item(ware).map_or(0, |ware| ware.cost)
    }

    fn short(&self, item: ItemId) -> Vec<u8> {
        let is = self.scene.world().item(item);
        is.map_or(Vec::new(), |is| is.short_description.as_bytes().to_vec())
    }

    fn is_a_demigod(&self) -> bool {
        let is = self.scene.world().character(self.who);
        is.is_some_and(|is| trust(is, &self.scene.world().rank(self.who)) >= TRUST_DEMIGOD)
    }

    /// `lamp : You can't carry that much weight.`
    fn cannot_carry(&mut self, ware: ItemId, what: &str) {
        let is = self.scene.world().item(ware);
        let name = is.map_or(&b""[..], |is| first_letters(is.name.as_bytes()));
        let text = format!(" : You can't carry {what}.\n\r");
        let text = [name, text.as_bytes()].concat();
        self.scene.tell(self.who, &text);
    }
}

/// `trade_with`
fn deals_in(shop: &Shop, item: &Item) -> bool {
    item.cost >= 1 && shop.buys.contains(&item.kind)
}
