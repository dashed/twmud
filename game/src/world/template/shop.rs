//! Shops: `boot_the_shops` in shop.c.

use super::super::code::{Coded, ItemKind};
use super::super::number::{ItemNumber, MonsterNumber, RoomNumber};
use super::super::text::Text;
use super::Files;
use super::reader::{Findings, Reader};
use super::report::{LoadError, Oddity, Problem, Record, Reference, Target};

/// A monster that trades in a room.
#[derive(Clone, Debug, PartialEq)]
pub struct Shop {
    /// `producing`. A number below 0 is nothing.
    pub sells: [ItemNumber; 5],
    /// `profit_buy`: for what a player buys.
    pub selling_factor: f64,
    /// `profit_sell`: for what a player sells.
    pub buying_factor: f64,
    /// The kinds of items that it takes.
    pub buys: [Coded<ItemKind>; 5],
    pub messages: Messages,
    /// `temper1`: about a player without money.
    pub about_poverty: i32,
    /// `temper2`: about an attack.
    pub about_attack: i32,
    /// See [`Definitions::keeper`](super::Definitions::keeper).
    pub keeper: MonsterNumber,
    /// `with_who`
    pub trades_with: i32,
    pub room: RoomNumber,
    pub open: [Hours; 2],
    pub gold: i32,
}

/// What the keeper says, with a `%s` for a name and a `%d` for a price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Messages {
    pub shop_has_no_such_item: Text,
    pub player_has_no_such_item: Text,
    pub does_not_buy_this: Text,
    pub shop_has_no_money: Text,
    pub player_has_no_money: Text,
    pub sold_to_player: Text,
    pub bought_from_player: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hours {
    pub from: i32,
    pub to: i32,
}

pub(super) fn load<'a>(
    files: &'a Files,
    name: &str,
    findings: &mut Findings<'a>,
) -> Result<Vec<Shop>, LoadError> {
    let mut file = Reader::open(files, name, findings)?;
    let mut shops = Vec::new();
    loop {
        let text = file.text()?;
        match text.as_bytes() {
            [b'#', ..] => {
                file.record = Some(Record::Shop(shops.len()));
                shops.push(shop(&mut file)?);
                file.record = None;
            }
            [b'$', ..] => return Ok(shops),
            // The server reads from address 0.
            [] => return Err(file.error(Problem::Expected("a shop"))),
            text => file.skipped(text),
        }
    }
}

fn shop(file: &mut Reader) -> Result<Shop, LoadError> {
    let mut sells = [ItemNumber::NONE; 5];
    for item in &mut sells {
        *item = ItemNumber(file.scan("what a shop sells")?);
        if item.0 >= 0 {
            file.want(Reference::ShopSells, Target::Item(*item));
        }
    }
    let selling_factor = file.scan_decimal("the factor for selling")?;
    let buying_factor = file.scan_decimal("the factor for buying")?;
    let mut buys = [Coded::from_number(0); 5];
    for kind in &mut buys {
        *kind = Coded::from_number(file.scan("the kinds that a shop buys")?);
    }
    let messages = Messages {
        shop_has_no_such_item: file.text()?,
        player_has_no_such_item: file.text()?,
        does_not_buy_this: file.text()?,
        shop_has_no_money: file.text()?,
        player_has_no_money: file.text()?,
        sold_to_player: file.text()?,
        bought_from_player: file.text()?,
    };
    let about_poverty = file.scan("what the keeper does")?;
    let about_attack = file.scan("what the keeper does")?;
    let keeper = MonsterNumber(file.scan("the keeper of a shop")?);
    file.want(Reference::ShopKeeper, Target::Monster(keeper));
    let trades_with = file.scan("whom a shop trades with")?;
    let room = RoomNumber(file.scan("the room of a shop")?);
    file.want(Reference::ShopRoom, Target::Room(room));
    let mut hours = || -> Result<Hours, LoadError> {
        Ok(Hours {
            from: file.scan("the hours of a shop")?,
            to: file.scan("the hours of a shop")?,
        })
    };
    let open = [hours()?, hours()?];
    // The first shop of the shipped world has no line for it. The server keeps the 0 that is in
    // its memory, or whatever is there if it is not the first.
    let gold = if file.scan_is(b'#') {
        file.note(Oddity::NoGold);
        0
    } else {
        file.scan("the gold of a shop")?
    };
    Ok(Shop {
        sells,
        selling_factor,
        buying_factor,
        buys,
        messages,
        about_poverty,
        about_attack,
        keeper,
        trades_with,
        room,
        open,
        gold,
    })
}
