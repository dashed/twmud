//! One step of the zone scan on three arbitrary entries, even out of order or repeated.
use super::{Count, ItemNumber, KindRef, Kinds, Numbered, Table, making};

struct Entry(i32);

impl Numbered for Entry {
    type Number = i32;

    fn number(&self) -> i32 {
        self.0
    }
}

fn by_number([a, b, c]: [i32; 3], wanted: i32) -> Option<usize> {
    // Search visits the middle entry first, then at most one neighbour.
    if wanted == b {
        Some(1)
    } else if wanted < b && wanted == a {
        Some(0)
    } else if wanted > b && wanted == c {
        Some(2)
    } else {
        None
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

    let which = by_number([a, b, c], wanted);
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

// A name has selected one file entry. It may have the same number as
// another or sit out of order. An entry from a different table need
// not exist here, or may have a different number at the same place.
fn a_copy_comes_and_goes(look_again: bool) {
    let numbers: [i32; 3] = kani::any();
    let [a, b, c] = numbers;
    let mut kinds = Kinds::new(Table::for_proof(vec![Entry(a), Entry(b), Entry(c)]));
    for count in &mut kinds.counts {
        count.in_game = kani::any_where(|before: &u32| *before < u32::MAX);
        count.in_files = kani::any_where(|before: &u32| *before < u32::MAX);
    }
    let before = [kinds.counts[0], kinds.counts[1], kinds.counts[2]];
    let at: u16 = kani::any();
    let number: i32 = kani::any();
    let slot = usize::from(at);
    let valid = numbers.get(slot) == Some(&number);
    kani::cover!(valid && at == 0 && a == b, "a repeated number");
    kani::cover!(valid && at == 2 && c < b, "out of order");
    kani::cover!(at == 3 && number == a, "no such place");
    kani::cover!(at == 1 && number != b, "another number at this place");
    // A number alone never acquires an entry, even when it matches one.
    assert!(!KindRef::from(number).has_place());
    assert!(KindRef::at(number, at).has_place());
    let item = ItemNumber(number);
    let from_file = KindRef::at(item, at);
    assert!(making::copied_kind(from_file) == from_file);
    assert!(making::copied_kind(item.into()) == ItemNumber::NONE.into());
    let entry = if look_again {
        KindRef::from(number)
    } else {
        KindRef::at(number, at)
    };
    let owns = valid && by_number(numbers, number) == Some(slot);
    assert!(kinds.table.indexed_number(entry) == owns.then_some(number));
    let gained = kinds.gains(entry).is_some();
    assert!(gained == valid);
    for (i, old) in before.iter().enumerate() {
        let mut expected = *old;
        expected.in_game += u32::from(valid && i == slot);
        assert!(kinds.counts[i] == expected);
    }
    if gained {
        kinds.drops(entry);
        kinds.file_counts(entry, true);
        for (i, old) in before.iter().enumerate() {
            let mut expected = *old;
            expected.in_files += u32::from(i == slot);
            assert!(kinds.counts[i] == expected);
        }
        kinds.file_counts(entry, false);
    }
    assert!(kinds.counts.as_slice() == before);
}

#[kani::proof]
#[kani::unwind(6)]
fn only_the_entry_chosen_gains_and_loses_the_copy() {
    a_copy_comes_and_goes(false);
}

#[kani::proof]
#[kani::unwind(6)]
#[kani::should_panic]
fn looking_up_the_number_again_is_noticed() {
    a_copy_comes_and_goes(true);
}
