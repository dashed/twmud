//! What the shipped files are read as.

use std::collections::{BTreeMap, BTreeSet};

use conformance::programs::both::both;
use game::program::{Literal, Script};

/// All that is wrong in the shipped files. Nobody has mended them: a line that means nothing was
/// passed over by the C++ server too, and what comes of the others is compared by playing them.
///
/// The include file is for the two teams, and each defines those functions. The program of the zone
/// includes it alone, and calls neither of the two that need them.
const WRONG: [&str; 16] = [
    "mobprogs/straton.prg:22: endif without an if",
    "progs/include/capture_flag/general.prg:39: a value is missing",
    "progs/include/capture_flag/general.prg:39: nothing is called EnemyState",
    "progs/include/capture_flag/general.prg:39: there is no operator \"\"",
    "progs/include/capture_flag/general.prg:42: a value is missing",
    "progs/include/capture_flag/general.prg:42: nothing is called TeamState",
    "progs/include/capture_flag/general.prg:42: there is no operator \"\"",
    "progs/include/capture_flag/general.prg:4: a value is missing",
    "progs/include/capture_flag/general.prg:4: nothing is called TeamColor",
    "progs/include/capture_flag/general.prg:4: there is no operator \"\"",
    "progs/mobprogs/capture_flag/flag_general.prg:35: there is no variable n",
    "progs/mobprogs/capture_flag/flag_general.prg:70: there is no variable n",
    "progs/mobprogs/celest/gabriel.prg:29: there is no variable n",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:95: there is no operator \"\"",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:95: this cannot be read: ",
    "progs/mobprogs/quests/realmquest/inquisitor_one.prg:99: this means nothing: \
     tempChar = GetCharInRoom(GetVar(aggMob, \"currentMob\"),room)",
];

#[test]
fn what_is_wrong_in_the_shipped_programs_is_known() {
    let both = both();
    let new = both.problems.new.iter().map(ToString::to_string);
    let old = both.problems.old.iter().map(ToString::to_string);
    let found: BTreeSet<String> = new.chain(old).collect();
    assert_eq!(found, WRONG.map(String::from).into());
}

/// Each `#define` of each script, whether it is written as a number or calculated.
#[test]
fn every_constant_is_what_the_server_has() {
    let both = both();
    let mut of_server: BTreeMap<(&str, i64), BTreeMap<&str, i64>> = BTreeMap::new();
    for line in &both.original.tables {
        let words: Vec<&str> = line.split('\t').collect();
        if let ["constant", owner, number, name, value] = words[..] {
            let script = of_server.entry((owner, number.parse().unwrap()));
            let value = value.parse().expect("a number");
            assert_eq!(script.or_default().insert(name, value), None, "{line}");
        }
    }
    let shipped = &both.shipped;
    let read = |(owner, number, script): (&'static str, i64, &Script)| {
        let constants = script.constants().iter().map(|(name, value)| {
            let Literal::Number(value) = value else {
                panic!("{value:?} is no number");
            };
            (String::from_utf8(name.clone()).unwrap(), *value)
        });
        ((owner, number), constants.collect::<BTreeMap<_, _>>())
    };
    let ours: BTreeMap<_, _> = shipped.scripts().map(read).collect();
    let ours = ours.into_iter().filter(|(_, all)| !all.is_empty());
    let theirs = of_server.into_iter().map(|(script, all)| {
        let all = all.into_iter().map(|(name, value)| (name.into(), value));
        (script, all.collect())
    });
    let (ours, theirs): (BTreeMap<_, BTreeMap<String, i64>>, BTreeMap<_, _>) =
        (ours.collect(), theirs.collect());
    let count: usize = theirs.values().map(BTreeMap::len).sum();
    assert!(count > 300, "the server has only {count}");
    assert_eq!(ours, theirs);
}
