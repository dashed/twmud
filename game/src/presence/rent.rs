//! What the time away has cost: `ChargeRent` in recept.c.

use crate::calendar::UnixTime;
use crate::channels::log::Subject;
use crate::save::Writable;
use crate::session::Room;
use crate::world::live::player::HOUSED;

const AN_HOUR: f64 = 3600.0;
/// More coins than this are worth a line in the log.
const RICH: i64 = 10_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    /// What they read.
    pub text: Vec<u8>,
    /// What the log says of it.
    pub log: Vec<(Subject, String)>,
}

/// Takes it from their gold, and then from the bank. Whoever cannot pay loses all of both, and all
/// that the inn has kept for them. They were in this room until now, which need not be that of the save.
pub fn charge(save: &mut Writable, from: Room, now: UnixTime) -> Bill {
    let is = &save.save().character;
    let hours = (now.0 - i64::from(is.times.logon)) as f64 / AN_HOUR;
    let bank = is.points.bank;
    // Both together can be more than a purse holds.
    let gold = i64::from(is.points.gold);
    let has = gold + i64::from(bank);
    let (rent, first) = if is.deletion & HOUSED != 0 {
        (0, "Char reconnected from check-in".to_owned())
    } else if hours < 1.0 && from == Room::AUTO_SAVED {
        (0, "Char reconnecting after auto-rent".to_owned())
    } else {
        let rent = (f64::from(is.rent) * (hours / 24.0)) as i64;
        (rent, format!("Rent {rent} for {hours:.1} hours"))
    };
    let mut text = format!("{first}\n\r");
    let mut log = vec![(Subject::Connections, first)];
    if has > RICH {
        let line = format!("Char has more than 10 mil coins ({has})");
        log.push((Subject::Players, line));
    }
    if rent > has {
        text += "You dead beat!  You stiffed me on my rent!\n\r";
        log.push((Subject::Players, "Char ran out of money in rent".to_owned()));
        let _sold = save.take_items();
        save.has_money(0, 0);
    } else if rent > gold {
        text += "Your bank account has been emptied to pay your rent\n\r";
        // The rent is more than the hand, so this is less than the bank, and fits.
        save.has_money((has - rent) as i32, 0);
    } else {
        save.has_money((gold - rent) as i32, bank);
    }
    let text = text.into_bytes();
    Bill { text, log }
}
