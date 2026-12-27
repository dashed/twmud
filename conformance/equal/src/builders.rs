//! What a builder asks for, after reading the numbers. The old server
//! still walks whole ranges. Keep those short and try every number in them.
use game::gods::building::asked;
use game::world::number::{RoomNumber, ZoneNumber};
use game::world::template::LAST_ROOM;
use game::zones;

unsafe extern "C" {
    fn cpp_create(first: i64, last: i64) -> i32;
    fn cpp_exit(previous: bool, before: i64, last: i64, pick: i64, seen: &mut i32);
    fn cpp_resets(z: i64, last: i32, seen: &mut i32, answer: &mut bool);
    fn cpp_sweep(can: bool, asleep: bool, empty: bool, mode: i32, has_void: bool) -> bool;
    fn cpp_swept_room(number: i64, here: i32, zone: i32, last: i64) -> bool;
}

#[kani::proof]
fn room_creation_checks_both_ends() {
    let first: i64 = kani::any();
    let last: i64 = kani::any();
    let right = asked::range(first, last);
    kani::cover!(right == 0 && last - first == 13_499, "the most");
    kani::cover!(right == 1, "backwards");
    kani::cover!(
        right == 2 && first == i64::MIN && last == i64::MAX,
        "outside"
    );
    kani::cover!(right == 3 && last == 13_500 && first == 0, "one too many");
    assert!(unsafe { cpp_create(first, last) } == right);
}

#[kani::proof]
#[kani::unwind(6)]
fn a_zone_includes_its_last_room() {
    let before: Option<i64> = kani::any();
    let last: i64 = kani::any();
    let room: i64 = kani::any();
    // At most four trips around the C++ loop after both clamps.
    let beginning = i128::from(before.unwrap_or(-1).max(-1));
    let end = i128::from(last.min(LAST_ROOM.0));
    kani::assume(end - beginning <= 4);
    let include = asked::exit(before, last, room);
    kani::cover!(before.is_none() && include && room == 0, "the void");
    kani::cover!(
        before == Some(398) && last == 399 && room == last,
        "a zone of one room"
    );
    kani::cover!(
        last == i64::MAX && include && room == LAST_ROOM.0,
        "behind the world"
    );
    kani::cover!(
        before == Some(i64::MAX) && !include,
        "the previous zone has it all"
    );
    let mut seen = 0;
    unsafe { cpp_exit(before.is_some(), before.unwrap_or(0), last, room, &mut seen) };
    assert!(seen == i32::from(include));
}

fn resets(wrong: bool) {
    // All orders in a world of one through five zones.
    let last = kani::any_where(|index: &u16| *index < 5);
    let typed: i64 = kani::any();
    let mut there = 0;
    let mut success = false;
    unsafe { cpp_resets(typed, last.into(), &mut there, &mut success) };
    kani::cover!(typed == -1 && last == 4, "all five");
    kani::cover!(typed == i64::from(last) && last > 0, "the last zone");
    kani::cover!(typed == i64::from(u32::MAX), "a large positive number");
    let n = if wrong {
        i64::from(typed as i32)
    } else {
        typed
    };
    let requested = asked::resets_of(last, n);
    assert!(success == requested.is_some());
    let mut here = 0;
    if let Some(range) = requested {
        for zone in range {
            here = here * 10 + i32::from(zone) + 1;
        }
    }
    assert!(here == there);
}

#[kani::proof]
#[kani::unwind(8)]
fn resets_go_in_order() {
    resets(false);
}

#[kani::proof]
#[kani::should_panic]
#[kani::unwind(8)]
fn a_number_which_resets_the_wrong_zone_is_noticed() {
    resets(true);
}

#[kani::proof]
fn only_an_open_empty_zone_can_be_swept() {
    let mode: i32 = kani::any();
    let can = kani::any();
    let asleep = kani::any();
    let empty = kani::any();
    let has_void = kani::any();
    let here = zones::may_sweep(mode, can, asleep, empty, has_void);
    kani::cover!(mode == 0 && here, "a sweep by hand alone");
    kani::cover!(mode == 2 && !empty && !here, "someone is playing");
    kani::cover!(can && empty && asleep && !here, "already swept");
    kani::cover!(can && empty && !asleep && !has_void && !here, "no void");
    assert!(here == unsafe { cpp_sweep(can, asleep, empty, mode, has_void) });
}

fn rooms(include_void: bool) {
    let number = RoomNumber(kani::any());
    let here = ZoneNumber(kani::any());
    let zone = ZoneNumber(kani::any());
    let last = RoomNumber(kani::any());
    let there = unsafe { cpp_swept_room(number.0, here.0.into(), zone.0.into(), last.0) };
    let takes = zones::sweep::clears(number, here, zone, last);
    kani::cover!(
        here == zone && number.0 == 30 && last.0 == 29 && !takes,
        "past the last room"
    );
    kani::cover!(
        here == zone && number == RoomNumber::VOID && !takes,
        "the Void"
    );
    kani::cover!(
        here == zone && number == LAST_ROOM && takes,
        "the last room"
    );
    kani::cover!(here != zone && number.0 == 1 && !takes, "another zone");
    let wrong = include_void && here == zone && number == RoomNumber::VOID;
    assert!((takes || wrong) == there);
}

#[kani::proof]
fn a_sweep_takes_only_its_rooms() {
    rooms(false);
}

#[kani::proof]
#[kani::should_panic]
fn clearing_the_void_is_noticed() {
    rooms(true);
}
