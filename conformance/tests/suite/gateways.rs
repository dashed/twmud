//! What `game::gateways` has as a table. How it is to go through one is a story: `ways_to_other_rooms`.

use std::fs;

use conformance::compile::{Build, sources};
use game::gateways::EXITS;

/// The server keeps its table inside a function, so this reads it from the patched source.
#[test]
fn every_pool_leads_where_it_does_in_the_server() {
    let source = fs::read(sources(Build::Normal).join("spec_astral.c")).unwrap();
    let source = String::from_utf8_lossy(&source);
    let (_, table) = source
        .split_once("static int pool_exits")
        .expect("its table");
    let (table, _) = table.split_once("};").expect("its end");
    let theirs: Vec<Vec<i64>> = table
        .lines()
        .filter_map(|line| line.trim().strip_prefix('{')?.split_once('}'))
        .map(|(exits, _)| {
            exits
                .split(',')
                .map(|exit| exit.trim().parse().unwrap())
                .collect()
        })
        .collect();
    // A 0 ends each of theirs.
    let ours: Vec<Vec<i64>> = EXITS
        .iter()
        .map(|exits| [exits.as_slice(), &[0]].concat())
        .collect();
    assert_eq!(ours, theirs);
}
