//! Both timers are free. Compare what is armed, in what order and which
//! pulse of the hour the heart then gives each. The walks in
//! spec/room_timers.spock also reach rooms already waiting.
use game::calendar::EPOCH;
use game::pulse::{Heart, PULSES_IN_AN_HOUR, Tick, timers::Due};
use game::world::flags::TeleportFlags;
use game::world::live::room_clocks;
use game::world::number::RoomNumber;
use game::world::template::{River, Teleport};

#[repr(C)]
#[derive(Default, Debug, PartialEq, Eq)]
struct Clocks {
    calls: i32,
    teleport: i32,
    river: i32,
    water_first: bool,
}

unsafe extern "C" {
    fn cpp_room_clocks(
        now: i32,
        monster: bool,
        shape: bool,
        sector: i8,
        speed: i8,
        time: i8,
        count: i8,
        mask: i8,
        answer: &mut Clocks,
    );
}

// Ask the production heart for the delay and shift its origin within the hour.
fn due(now: u16, pulses: i8) -> i32 {
    let mut heart = Heart::start(EPOCH);
    let timer = heart.in_pulses(i32::from(pulses), ());
    let delay = match timer.due() {
        Due::Pulse(Tick(n)) => n,
        Due::Time(_) => 0,
    };
    assert!(heart.tick() == Tick(0));
    assert!(delay > 0 && delay < u64::from(PULSES_IN_AN_HOUR));
    i32::from(Tick(u64::from(now) + delay).of_the_hour().number())
}

fn compare(last_first: bool) {
    let now = kani::any_where(|p: &u16| *p < PULSES_IN_AN_HOUR);
    let monster: bool = kani::any();
    let shape: bool = kani::any();
    let sector: i8 = kani::any();
    let speed: i8 = kani::any();
    let time: i8 = kani::any();
    let count: i8 = kani::any();
    let mask: i8 = kani::any();
    let mut there = Clocks::default();
    unsafe {
        cpp_room_clocks(
            now.into(),
            monster,
            shape,
            sector,
            speed,
            time,
            count,
            mask,
            &mut there,
        )
    }
    let tele = Teleport {
        time,
        to: RoomNumber(kani::any()),
        flags: TeleportFlags(mask),
        count,
    };
    let river = River {
        speed,
        direction: kani::any(),
    };
    let mut requests = room_clocks(!monster || shape, Some(tele), sector, river);
    let both = requests[0].1.is_some() && requests[1].1.is_some();
    kani::cover!(both && requests[0].1 == requests[1].1, "both due together");
    kani::cover!(
        both && monster && shape && sector == 9,
        "a shape underwater"
    );
    kani::cover!(
        monster && !shape && sector == 7 && speed > 0,
        "a monster in a river"
    );
    kani::cover!(requests[0].1 == Some(0) && count == 0, "the zero count");
    kani::cover!(requests[1].1 == Some(i8::MIN), "the least speed");
    if last_first {
        requests.swap(0, 1);
    }
    let mut here = Clocks {
        calls: 0,
        teleport: -1,
        river: -1,
        water_first: false,
    };
    for (water, pulses) in requests {
        let Some(pulses) = pulses else { continue };
        if here.calls == 0 {
            here.water_first = water;
        }
        here.calls += 1;
        if water {
            here.river = due(now, pulses);
        } else {
            here.teleport = due(now, pulses);
        }
    }
    assert!(here == there);
}

// Coded::known visits all twelve sectors for an unknown number.
#[kani::proof]
#[kani::unwind(13)]
fn both_clocks_begin_in_order_and_are_due_at_the_same_pulses() {
    compare(false);
}

#[kani::proof]
#[kani::should_panic]
#[kani::unwind(13)]
fn starting_the_river_first_is_noticed() {
    compare(true);
}
