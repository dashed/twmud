//! What Kani proves for every value: `conformance/prove.sh`.

use super::Wanted;

/// `2.sword` is one that counts, after one other that counts, wherever the others are. Whoever finds
/// nothing had fewer to choose from.
#[kani::proof]
#[kani::unwind(6)]
fn the_nth_is_the_nth() {
    let counts: [bool; 4] = kani::any();
    let digit: u8 = kani::any_where(|digit| (1..=5).contains(digit));
    let typed = [b'0' + digit, b'.', b'x'];
    let before = |end: usize| counts[..end].iter().filter(|counts| **counts).count();
    match Wanted::read(&typed).among(0..counts.len(), |place| counts[place]) {
        Some(place) => {
            assert!(counts[place]);
            assert_eq!(before(place), usize::from(digit) - 1);
        }
        None => assert!(before(counts.len()) < usize::from(digit)),
    }
    kani::cover!(digit == 1 && counts[0]);
    kani::cover!(digit == 4 && before(4) == 4);
    kani::cover!(before(4) == 0);
}

/// A word is read to its end and not past it, whatever is in it.
#[kani::proof]
#[kani::unwind(7)]
fn any_word_can_be_read() {
    let word: [u8; 5] = kani::any();
    let length: usize = kani::any_where(|length| *length <= word.len());
    let word = &word[..length];
    let wanted = Wanted::read(word);
    assert_eq!(wanted.typed(), word);
    assert!(word.ends_with(wanted.name()));
    kani::cover!(wanted.name().len() < length);
    kani::cover!(wanted.name().len() == length);
}
