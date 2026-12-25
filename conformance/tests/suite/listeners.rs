//! Who listens to whom with `snoop`. `spec/snoop.spock` proves the rules for any number of players. Here
//! the code does each of its steps from each state that four of them can come to, and it is the step of
//! the model. That a server in Rust passes on what the C++ server does is in the story of the gods.

use std::collections::BTreeSet;

use game::world::live::{CannotListen, Listeners};

const ALL: [usize; 4] = [0, 1, 2, 3];

/// Who listens to each of them.
type Heard = [Option<usize>; 4];

fn heard(all: &Listeners<usize>) -> Heard {
    ALL.map(|of| all.listener(of))
}

/// Those who read what this one reads, and this one.
fn readers(heard: Heard, one: usize) -> BTreeSet<usize> {
    let all = std::iter::successors(Some(one), |reader| heard[*reader]);
    all.take(ALL.len()).collect()
}

/// This one listens to nobody any more.
fn stopped(heard: Heard, one: usize) -> Heard {
    heard.map(|by| by.filter(|by| *by != one))
}

#[test]
fn four_never_listen_in_a_circle() {
    let mut seen = BTreeSet::new();
    let mut open = vec![Listeners::default()];
    while let Some(all) = open.pop() {
        let before = heard(&all);
        if !seen.insert(before) {
            continue;
        }
        for one in ALL {
            let to = ALL.iter().filter(|of| before[**of] == Some(one));
            assert!(to.count() <= 1, "{one} listens to two in {before:?}");
            let by = before[one];
            assert!(
                by.is_none_or(|by| !readers(before, by).contains(&one)),
                "a circle in {before:?}"
            );
            for to in ALL {
                let mut after = all.clone();
                let begun = after.begin(one, to);
                // It is refused for one of the two reasons, and for nothing else.
                let expected = if before[to].is_some() {
                    Err(CannotListen::Busy)
                } else if readers(before, one).contains(&to) {
                    Err(CannotListen::Circle)
                } else {
                    Ok(())
                };
                assert_eq!(begun, expected, "{one} to {to} in {before:?}");
                let mut becomes = before;
                if begun.is_ok() {
                    becomes = stopped(before, one);
                    becomes[to] = Some(one);
                }
                assert_eq!(heard(&after), becomes, "{one} to {to} in {before:?}");
                open.push(after);
            }
            let mut after = all.clone();
            after.stop(one);
            assert_eq!(heard(&after), stopped(before, one));
            open.push(after);
            let mut after = all.clone();
            assert_eq!(after.leaves(one), before[one]);
            let mut becomes = stopped(before, one);
            becomes[one] = None;
            assert_eq!(heard(&after), becomes);
            open.push(after);
        }
    }
    // Each way to put four into rows: the sum of 4! / k! * (3 choose k - 1) over k rows.
    assert_eq!(seen.len(), 73);
}
