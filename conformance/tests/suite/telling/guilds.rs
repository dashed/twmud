//! The guilds, which the server's own guilds.c keeps in two tables and in two files, and `game::guilds` in
//! the same files.

use std::fs;

use conformance::bank::Visit;
use conformance::guilds::{FILES, all_of};
use conformance::land::Own;
use conformance::scratch_for_process;

use game::guilds::{file, log};
use game::world::live::Guild;
use game::world::live::guilds::log::Deed;

use super::looking::{careful, does, in_one};
use super::socials::server;
use super::*;

const DEPOSIT: u16 = 219;

const ANN: usize = 0;
const MASTER: i32 = 1;

/// What patch 0314 mends: more gold and experience than 32 bits hold, 499 entries in the log and two more,
/// 501 in the file, and a guild with a number that none can have. AddressSanitizer stops the server when
/// it writes behind a table. Without their last line both files end where they end: what stands there last
/// is not read again as another guild 1, nor as another entry.
#[test]
fn the_guilds_stay_in_their_tables() {
    const GOLD: i64 = 3_000_000_000;
    const EXPERIENCE: i64 = 5_000_000_000;
    let mut server = careful();
    let dir = scratch_for_process("guilds-in-tables");
    let ann = Character {
        words: "Ann".into(),
        guild: 1,
        own: Some(Own {
            gold: [10_000, 0],
            ..Own::default()
        }),
        ..somebody("Ann")
    };
    let scene = scene(vec![ann]);
    let deposit = Visit {
        who: ANN,
        command: DEPOSIT,
        argument: " gold 7".to_owned(),
    };
    let foo = format!("1\n2\nFOO\n\n{GOLD}\n{EXPERIENCE}\n1\n0\n");
    let past = "26\n2\nPAST\n\n5\n0\n1\n0\n";
    let last = "2\n2\nLAST\n\n5\n0\n0\n1\n";
    for (entries, more, end) in [(500, "", "69\n"), (501, past, "69\n"), (3, last, "")] {
        let log = "Somebody\n2\n5\n1\n".repeat(entries);
        for ((_, name), file) in FILES.into_iter().zip([foo.clone() + more, log]) {
            fs::write(dir.join(name), file + end).unwrap();
        }
        server.lay_out(&scene);
        server.has_a_disk(true);
        server.opens_guilds(&dir, &[(ANN, MASTER)]);
        for _ in 0..2 {
            let (_, took) = server.visits_vault(&deposit);
            assert!(took);
        }
        let read = in_one(server.say(&does(ANN, "guild", " last 3")));
        let text = format!("{read:?}");
        for (who, times) in [
            ("Ann deposited 7 Gold", 2),
            ("Somebody deposited 5 Gold", 1),
        ] {
            assert_eq!(text.matches(who).count(), times, "{text}");
        }
        let (guilds, _) = server.state_of_guilds();
        let has = (guilds[0].3, guilds[0].4, guilds.len());
        assert_eq!(has, (GOLD + 14, EXPERIENCE, 25));
    }
}

const NAMES: [&str; 5] = ["IMMORTAL", "FOO", "BARS", "G", "OLDEST"];
/// Of the guilds that may be in a file.
const NUMBERS: [i64; 5] = [1, 2, 3, 24, 25];

/// `guilds.dat` and `guilds.log`, and what is in them.
fn some_files(g: &mut Source) -> ([String; 2], Vec<&'static str>) {
    let mut guilds = String::new();
    let mut has = Vec::new();
    let mut see = |is_so: bool, what| has.extend(is_so.then_some(what));
    for (number, name) in NUMBERS.into_iter().zip(NAMES) {
        if !g.bool_with(0.6) {
            continue;
        }
        let state = *g.pick(&[2, 2, 2, 2, 4]);
        let gold = *g.pick(&[0, 4_999_999, -10_000_000, 3_000_000_000_i64]);
        let experience = *g.pick(&[0, 0, 12_345, 5_000_000_000_i64]);
        let more = *g.pick(&["", "", "", "AND LONGER THAN THAT"]);
        let about = *g.pick(&[
            "",
            "  ",
            "the best",
            "a text of more than thirty letters is cut",
        ]);
        guilds +=
            &format!("{number}\n{state}\n{name}{more}\n{about}\n{gold}\n{experience}\n1\n7\n");
        see(state == 4, "a closed guild");
        see(gold < 0, "debts");
        see(gold > i32::MAX.into(), "more than 32 bits hold");
        see(!more.is_empty(), "a long name");
        see(about.len() > 30, "a long description");
    }
    let mut log = String::new();
    let entries = *g.pick(&[0, 1, 3, 499, 500, 501]);
    for n in 0..entries {
        let (deed, guild) = (g.int(0..=4), *g.pick(&[1, 1, 2, 26]));
        log += &format!("Somebody\n{deed}\n{n}\n{guild}\n");
    }
    see(entries == 0, "an empty log");
    see(entries > 500, "the older half goes");
    ([guilds, log].map(|file| file + "69\n"), has)
}

const OUTCOMES: [&str; 7] = [
    "a closed guild",
    "a long description",
    "a long name",
    "an empty log",
    "debts",
    "more than 32 bits hold",
    "the older half goes",
];

/// What the server has read is what we have, and each writes the same again. A file of guilds that breaks
/// off anywhere is refused: the server would go on without those behind that place, and write the others.
#[test]
fn both_files_are_kept_as_the_server_keeps_them() {
    let mut server = server();
    let dir = scratch_for_process("guilds");
    let scene = scene(vec![somebody("Ann")]);
    let some_case = |g: &mut Source| {
        let deed = *g.pick(&[Deed::BringsExperience, Deed::BringsGold, Deed::TakesGold]);
        (some_files(g), deed, g.int(1..=u32::MAX), *g.pick(&NUMBERS))
    };
    reaches(
        &OUTCOMES,
        1_000,
        some_case,
        |((files, has), deed, amount, guild)| {
            for what in OUTCOMES {
                cover(has.contains(&what), what);
            }
            for ((_, name), file) in FILES.into_iter().zip(&files) {
                fs::write(dir.join(name), file).unwrap();
            }
            server.lay_out(&scene);
            server.opens_guilds(&dir, &[]);
            let [guilds, entries] = files.each_ref().map(String::as_bytes);
            let mut ours = Ours::new(&scene);
            let world = &mut ours.land.world;
            let records = file::read(guilds).unwrap();
            world.open_guilds(records, log::read(entries)).unwrap();
            assert_eq!(all_of(world), server.state_of_guilds().0);

            server.writes_guilds("Ann", deed as i32, amount, guild as i32);
            let mut all = world.log_of_guilds().clone();
            let guild = Guild::from_number(guild as i32).unwrap();
            all.add(b"Ann", deed, amount, guild);
            for ((_, name), ours) in FILES
                .into_iter()
                .zip([file::write(world), log::write(&all)])
            {
                let theirs = fs::read(dir.join(name)).unwrap();
                let [ours, theirs] = [ours, theirs].map(|is| String::from_utf8(is).unwrap());
                assert_eq!(ours, theirs, "{name}");
            }
            for end in 0..guilds.len() - 1 {
                assert!(
                    file::read(&guilds[..end]).is_err(),
                    "it breaks off at {end}"
                );
            }
        },
    );
}
