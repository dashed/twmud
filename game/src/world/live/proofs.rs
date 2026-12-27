//! One step of the zone scan on three arbitrary entries, even out of order or repeated.
use super::{Count, Kinds, Numbered, Table};

struct Entry(i32);

impl Numbered for Entry {
    type Number = i32;

    fn number(&self) -> i32 {
        self.0
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn only_the_entry_found_gets_the_larger_limit() {
    let [a, b, c]: [i32; 3] = kani::any();
    let wanted: i32 = kani::any();
    let limit: i32 = kani::any();
    let table = Table::for_proof(vec![Entry(a), Entry(b), Entry(c)]);
    let mut kinds = Kinds::new(table);

    // Search visits the middle entry first, then at most one neighbour.
    let which = if wanted == b {
        Some(1)
    } else if wanted < b && wanted == a {
        Some(0)
    } else if wanted > b && wanted == c {
        Some(2)
    } else {
        None
    };
    let initial = Count {
        limit: -1,
        ..Count::default()
    };
    assert!(kinds.counts.len() == 3);
    for count in &mut kinds.counts {
        assert!(*count == initial);
        count.limit = kani::any();
    }
    let before = [kinds.counts[0], kinds.counts[1], kinds.counts[2]];
    kinds.allows(wanted, limit);
    for (index, mut expected) in before.into_iter().enumerate() {
        if Some(index) == which && limit > expected.limit {
            expected.limit = limit;
        }
        assert!(kinds.counts[index] == expected);
    }
    kani::cover!(which == Some(1) && a == b && limit > before[1].limit);
    kani::cover!(which == Some(0) && limit < before[0].limit);
    kani::cover!(which == Some(2) && limit == i32::MAX);
    kani::cover!(which.is_none() && wanted == a);
}
