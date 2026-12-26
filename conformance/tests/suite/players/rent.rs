//! What the time away has cost, in the C++ server (`ChargeRent`) and in `game::presence::rent`.

use ephyra::GenExt;
use game::calendar::UnixTime;
use game::presence::rent::charge;
use game::session::Room;

use super::*;

const HOUR: i64 = 3600;
const HOUSED: i16 = 4;
const TOWN: Room = Room(3001);

/// Where somebody can have been. At the menu they are nowhere.
const PLACES: [Room; 3] = [Room::AUTO_SAVED, Room::NOWHERE, TOWN];

/// Somebody with so much gold is back after so many seconds.
#[derive(Clone, Copy, Debug)]
struct Stay {
    gold: i32,
    bank: i32,
    rent: i32,
    away: i64,
    from: Room,
    /// That of the save, which says nothing.
    room: Room,
    is_housed: bool,
}

fn gold(g: &mut Source) -> i32 {
    match g.int(0..=4) {
        0 => g.int(0..=1_000),
        1 => g.int(-10..=0),
        2 => g.int(1_000_000..=20_000_000),
        3 => g.int(i32::MAX - 1_000..=i32::MAX),
        _ => g.int(0..=i32::MAX),
    }
}

fn stay(g: &mut Source) -> Stay {
    let rent = match g.int(0..=3) {
        0 => 0,
        1 => g.int(0..=i32::MAX),
        _ => g.int(0..=20_000),
    };
    let away = match g.int(0..=3) {
        // A clock that was put back.
        0 => g.int(-2 * HOUR..=2 * HOUR),
        1 => g.int(0..=3 * 365 * 24 * HOUR),
        _ => g.int(0..=60 * HOUR),
    };
    Stay {
        gold: gold(g),
        bank: gold(g),
        rent,
        away,
        from: *g.pick(&PLACES),
        room: *g.pick(&PLACES),
        is_housed: g.int(0..=4) == 0,
    }
}

#[test]
fn the_time_away_costs_the_same() {
    let mut both = Both::start();
    let outcomes = [
        "from the hand",
        "from the bank",
        "broke",
        "nothing to pay",
        "more than a purse holds, and nothing to pay",
        "more than a purse holds, and pays from the bank",
        "a debt",
        "saved in the game, and back from the menu",
    ];
    reaches(&outcomes, 2_000, stay.boxed(), |stay| {
        let mut save = plain_character(NAME);
        (save.points.gold, save.points.bank) = (stay.gold, stay.bank);
        (save.rent_cost, save.in_room) = (stay.rent, stay.room.0 as i32);
        save.delete_flag = if stay.is_housed { HOUSED } else { 0 };
        save.objects = vec![item(1, -1)];
        let now = i64::from(save.logon) + stay.away;

        fs::write(both.files.save_path(NAME), save.encode()).unwrap();
        both.server.login(NAME).unwrap();
        let there = both.server.rent(stay.from, now).unwrap();
        both.server.leave(LEFT.0, LEFT.1).unwrap();

        let (mut file, _) = game::save::read(&save.encode()).unwrap().accept_losses();
        let bill = charge(&mut file, stay.from, UnixTime(now));
        let is_broke = file.save().items.is_empty();
        let points = &file.save().character.points;
        let mut here = vec![
            if is_broke { "broke" } else { "paid" }.to_owned(),
            format!("gold\t{}", points.gold),
            format!("bank\t{}", points.bank),
        ];
        let text = String::from_utf8(bill.text).unwrap();
        let read = text.split_inclusive("\n\r");
        here.extend(read.map(|line| format!("read\t{}\\x0a\\x0d", line.trim_end())));
        here.extend(bill.log.iter().map(|(_, line)| format!("log\t{line}")));
        assert_eq!(there, here, "{stay:?}");

        let all = i64::from(stay.gold) + i64::from(stay.bank);
        let is_too_much = all > i32::MAX.into();
        let says = |what| here.iter().any(|line| line.contains(what));
        let from_the_bank = says("has been emptied");
        let is_free = says("reconnect");
        cover(!is_broke && !from_the_bank && !is_free, "from the hand");
        cover(from_the_bank, "from the bank");
        cover(is_broke, "broke");
        cover(is_free, "nothing to pay");
        cover(
            is_too_much && is_free,
            "more than a purse holds, and nothing to pay",
        );
        cover(
            is_too_much && from_the_bank,
            "more than a purse holds, and pays from the bank",
        );
        cover(stay.gold < 0 || stay.bank < 0, "a debt");
        let is_at_the_menu = stay.from == Room::NOWHERE && stay.away < HOUR;
        cover(
            is_at_the_menu && stay.room == Room::AUTO_SAVED && !stay.is_housed,
            "saved in the game, and back from the menu",
        );
    });
    both.stop();
}
