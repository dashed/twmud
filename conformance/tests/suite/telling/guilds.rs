//! The guilds, which the server's own guilds.c keeps in two tables and in two files.

use std::fs;

use conformance::bank::Visit;
use conformance::guilds::FILES;
use conformance::land::Own;
use conformance::scratch_for_process;

use super::looking::{careful, does, in_one};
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
        for (name, file) in FILES.into_iter().zip([foo.clone() + more, log]) {
            fs::write(dir.join(name), file + end).unwrap();
        }
        server.lay_out(&scene);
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
