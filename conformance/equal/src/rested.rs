//! What somebody has when they come back to the game from an inn: the rest that `enter_game` in
//! interpreter.c gives them, with `come_back` in limits.c, which each hour of the game uses too.
//!
//! What an hour gives back, and the most that they can have, are any numbers here: that both servers
//! have the same is for `recovery`. To multiply two unknown numbers is dear, so there are two proofs:
//! `come_back` for any gain and any hours, and the whole rest for any time and a gain of up to 3.

use game::calendar::{GameHours, UnixTime};
use game::recovery::amounts::{AnHour, asleep};
use game::session::Room;
use rules::life::restored;

/// `struct rest` in rested.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Rest {
    /// In seconds.
    away: i32,
    room: i32,
    hit: i32,
    most_hit: i32,
    hit_an_hour: i32,
    mana_an_hour: i32,
    movement_an_hour: i32,
    mana: i16,
    most_mana: i16,
    movement: i16,
    most_movement: i16,
    room_exists: bool,
    told: u8,
    awake: u8,
    home: u8,
}

unsafe extern "C" {
    fn cpp_rests(who: &mut Rest);
    fn cpp_come_back(has: i32, gain: i32, hours: i32, most: i32) -> i32;
}

type Three = (i32, i32, i32);

fn everybody_has_as_much(sleep: impl Fn(GameHours) -> Option<u32>) {
    let who = Rest {
        told: 0,
        awake: 0,
        home: 0,
        ..kani::any()
    };
    let gains = [who.hit_an_hour, who.mana_an_hour, who.movement_an_hour];
    kani::assume(gains.iter().all(|gain| (0..=3).contains(gain)));
    let mut there = who;
    unsafe { cpp_rests(&mut there) };

    let an_hour = AnHour {
        hit_points: who.hit_an_hour as u32,
        mana: who.mana_an_hour as u32,
        movement: who.movement_an_hour as u32,
        feels_at_home: false,
    };
    let away = GameHours::between(UnixTime(0), UnixTime(who.away.into()));
    let could = Room(who.room.into()).is_one() && who.room_exists;
    let hours = sleep(away).filter(|_| could);
    let before: Three = (who.hit, who.mana.into(), who.movement.into());
    let most: Three = (who.most_hit, who.most_mana.into(), who.most_movement.into());
    let after = hours.map_or(before, |hours| {
        let back = an_hour.times(hours);
        (
            restored(before.0, back.hit_points, most.0),
            restored(before.1, back.mana, most.1),
            restored(before.2, back.movement, most.2),
        )
    });
    assert!(after == (there.hit, there.mana.into(), there.movement.into()));
    assert!(there.home == u8::from(hours.is_some()));
    let reads = hours.is_some() && before != most;
    assert!(there.told == u8::from(reads) && there.awake == 0);
    kani::cover!(who.away == 74 && could, "not for an hour");
    kani::cover!(
        who.away == 75 && after != before && after != most,
        "for one"
    );
    kani::cover!(
        after == most && !reads && could && hours.is_some(),
        "well before"
    );
    kani::cover!(who.away > 1 << 30 && after == most && reads, "for years");
}

#[kani::proof]
fn any_time_gives_back_as_much() {
    let (has, most) = (kani::any(), kani::any());
    // No gain is less than nothing: `recovery`. And nobody comes back before they left.
    let (gain, hours) = (kani::any_where(is_not_less), kani::any_where(is_not_less));
    let there = unsafe { cpp_come_back(has, gain, hours, most) };
    let an_hour = AnHour {
        hit_points: gain as u32,
        mana: 0,
        movement: 0,
        feels_at_home: false,
    };
    let back = an_hour.times(hours as u32).hit_points;
    assert!(restored(has, back, most) == there);
    kani::cover!(back > 1 << 40 && there < 0, "to less than nothing");
    kani::cover!(back > 1 << 20 && there < most, "not all of it");
}

fn is_not_less(than_nothing: &i32) -> bool {
    *than_nothing >= 0
}

#[kani::proof]
fn everybody_has_rested_as_much() {
    everybody_has_as_much(asleep);
}

/// It counts the hours as those in the game.
#[kani::proof]
#[kani::should_panic]
fn an_hour_that_counts_once_here_is_noticed() {
    everybody_has_as_much(|away| asleep(away).map(|hours| hours / 2));
}
