//! Shops: `boot_the_shops` in shop.c.

use super::super::code::{Coded, ItemKind};
use super::super::number::{ItemNumber, MonsterNumber, RoomNumber};
use super::Files;
use super::reader::{Findings, Reader, without_space};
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

/// What the keeper says. Only the last two have a price.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Messages {
    pub shop_has_no_such_item: Message,
    pub player_has_no_such_item: Message,
    pub does_not_buy_this: Message,
    pub shop_has_no_money: Message,
    pub player_has_no_money: Message,
    pub sold_to_player: Message,
    pub bought_from_player: Message,
}

/// Something that a keeper says to a customer: text with a place for their name, `%s` in the file,
/// and one behind that for a price, `%d`. Either may be missing.
///
/// The C++ server hands what is in the file to `sprintf`, so that any other place would read what
/// nobody has put there. Here a file with one is refused: there is no way to make such a message.
///
/// ```
/// use game::world::template::Message;
///
/// let sold = Message::read(b"%s That'll be %d coins.", true).unwrap();
/// assert_eq!(sold.said(b"Ann", 7), b"That'll be 7 coins.");
/// let broke = Message::read(b"100%% sorry, %s!", false).unwrap();
/// assert_eq!(broke.said(b"Ann", 7), b"100% sorry, Ann!");
/// assert_eq!(broke.written(), b"100%% sorry, %s!");
///
/// // A price is behind the name, and only where there is one.
/// assert_eq!(Message::read(b"%s %d", false), None);
/// for wrong in ["%d", "%d %s", "%s %s", "%s %d %d", "%5s", "%n", "%s %", "%S"] {
///     assert_eq!(Message::read(wrong.as_bytes(), true), None, "{wrong}");
/// }
/// ```
///
/// ```compile_fail,E0451
/// use game::world::template::Message;
/// let message = Message { parts: Vec::new() };
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    parts: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Words(Vec<u8>),
    Customer,
    Price,
}

impl Message {
    /// The only way to one. None if there is a place in it that a message cannot have.
    pub fn read(written: &[u8], has_price: bool) -> Option<Message> {
        // What `sprintf` gets, in this order.
        let mut places = [(b's', Part::Customer, true), (b'd', Part::Price, has_price)].into_iter();
        let (mut parts, mut words) = (Vec::new(), Vec::new());
        let mut bytes = written.iter();
        while let Some(byte) = bytes.next() {
            if *byte != b'%' {
                words.push(*byte);
                continue;
            }
            let letter = *bytes.next()?;
            if letter == b'%' {
                words.push(letter);
                continue;
            }
            let (_, place, _) = places.next().filter(|(is, _, may)| *is == letter && *may)?;
            parts.extend([Part::Words(std::mem::take(&mut words)), place]);
        }
        parts.push(Part::Words(words));
        Some(Message { parts })
    }

    /// As it is in the file.
    pub fn written(&self) -> Vec<u8> {
        let mut written = Vec::new();
        for part in &self.parts {
            match part {
                Part::Words(words) => {
                    for byte in words {
                        written.extend(std::iter::repeat_n(byte, 1 + usize::from(*byte == b'%')));
                    }
                }
                Part::Customer => written.extend(b"%s"),
                Part::Price => written.extend(b"%d"),
            }
        }
        written
    }

    /// What the customer of this name reads. Nobody is told their own name first, so a message that
    /// begins with it goes on behind it.
    pub fn said(&self, customer: &[u8], price: u32) -> Vec<u8> {
        let parts = match &self.parts[..] {
            [Part::Words(first), Part::Customer, rest @ ..]
                if first.is_empty()
                    && matches!(rest, [Part::Words(next), ..] if next.starts_with(b" ")) =>
            {
                rest
            }
            all => all,
        };
        let mut said = Vec::new();
        for part in parts {
            match part {
                Part::Words(words) => said.extend(words),
                Part::Customer => said.extend(customer),
                Part::Price => said.extend(price.to_string().into_bytes()),
            }
        }
        without_space(&said).to_vec()
    }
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
            text => file.skipped(text),
        }
    }
}

fn message(file: &mut Reader, has_price: bool) -> Result<Message, LoadError> {
    let written = file.text()?;
    let message = Message::read(written.as_bytes(), has_price);
    message.ok_or_else(|| file.error(Problem::NoSuchPlace))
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
        shop_has_no_such_item: message(file, false)?,
        player_has_no_such_item: message(file, false)?,
        does_not_buy_this: message(file, false)?,
        shop_has_no_money: message(file, false)?,
        player_has_no_money: message(file, false)?,
        sold_to_player: message(file, true)?,
        bought_from_player: message(file, true)?,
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
