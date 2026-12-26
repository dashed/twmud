//! `do_world` in act.info.c. Each answer comes from the one who keeps it.

use crate::calendar::hour::Calendar;
use crate::session::Sessions;
use crate::world::live::{CharacterId, Duels, World};
use crate::world::number::ZoneNumber;
use crate::world::trust::{LORD, Trust};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Details {
    Everyone,
    God,
    AboveLord,
}

fn details(trust: Trust) -> Details {
    if trust > LORD {
        Details::AboveLord
    } else if trust.is_god() {
        Details::God
    } else {
        Details::Everyone
    }
}

/// The two dates are in the local time of the server, each with its own time zone.
pub fn world(
    world: &World,
    who: CharacterId,
    calendar: &Calendar,
    sessions: &Sessions,
    start: &[u8],
    now: &[u8],
) -> Vec<u8> {
    let arena = match world.duels() {
        Duels::Off => "\n\rPKill Arena is turned OFF, PKill Clan is turned OFF\n\r",
        Duels::Guilds => "\n\rPKill Arena is turned OFF, PKill Clan is turned ON! Go Clan!\n\r",
        Duels::Everybody => "\n\rPkill Arena is turned ON, Pkill Clan is turned OFF.\n\r",
    };
    let mut text = [
        arena.as_bytes(),
        b"Start time was: ",
        start,
        b"\n\rCurrent time is: ",
        now,
        b"\n\r",
    ]
    .concat();
    let zones = world.zones().len();
    let mut line = |heading: &str, value: &dyn std::fmt::Display| {
        text.extend(format!("{heading}: {value}\n\r").bytes());
    };
    line("Total number of rooms in world", &world.total_rooms());
    line(
        "Total number of zones in world",
        &format_args!("{zones}\n\r"),
    );
    line(
        "Total number of registered players",
        &world.known().all().count(),
    );
    line("Total number of monsters in game", &world.total_monsters());
    line("Total number of objects in game", &world.total_items());
    line("Total number of randoms loaded", &world.total_properties());

    let shown = details(world.rank(who).trust);
    if shown != Details::Everyone {
        let asleep = (0..zones)
            .filter(|number| world.is_asleep(ZoneNumber(*number as u16)))
            .count();
        let awake = zones - asleep;
        line(
            "Swapped Zones",
            &format_args!("{asleep},  Loaded Zones: {awake}"),
        );
        line(
            "Total number of distinct mobiles in world",
            &world.monster_kinds().len(),
        );
        line(
            "Total number of distinct objects in world",
            &format_args!("{}\n\r", world.item_kinds().len()),
        );
        let (peak, current) = sessions.attendance();
        line(
            "Max Connected",
            &format_args!("{peak},  Current Connected: {current}"),
        );
        line(
            "Current amount of gold in Casino Bank",
            &world.casino_gold(),
        );
        line(
            "Amount of gold earned at the Pawn Shop",
            &world.pawnshop_paid(),
        );
        let on = |yes| if yes { "ON" } else { "OFF" };
        line("Group Limiter", &on(!world.are_groups_open()));
        line(
            "Area FX",
            &if world.are_areas_deadly() {
                "Deadly"
            } else {
                "Safe"
            },
        );
        line("Chaos variables", &on(world.is_chaos_night()));
        line("Maximum exp command limit", &world.most_granted());
    }
    if shown == Details::AboveLord {
        line(
            "Perform pirate quest",
            &format_args!(
                "{}  How many executed: {}",
                calendar.pirates_ordered,
                calendar.pirate_visits()
            ),
        );
        line(
            "Perform disaster",
            &format_args!(
                "{}  How many executed: {}",
                calendar.disaster_ordered,
                calendar.disasters()
            ),
        );
        line("Amount of gold given at fountains", &world.alms().gold);
        line("Amount of levels given at fountains", &world.alms().level);
    }
    text
}

#[cfg(kani)]
mod proofs {
    use super::{Details, Trust, details};

    #[kani::proof]
    fn who_reads_the_accounts_and_orders() {
        let rank: i8 = kani::any();
        let shown = details(Trust::from_number(rank));
        let accounts = shown != Details::Everyone;
        let orders = shown == Details::AboveLord;
        kani::cover!(rank == 0 && !accounts);
        kani::cover!(rank == 8 && accounts && !orders);
        kani::cover!(rank == 9 && orders);
        assert_eq!(accounts, rank != 0);
        assert_eq!(orders, rank > 8);
    }
}
