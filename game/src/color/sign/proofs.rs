//! What must be true of [`sign`], whatever the bytes are. Only Kani compiles this: see
//! conformance/prove.sh. `sign` looks at three bytes at most, so that texts of five show all that it
//! does; that a whole text of any length is read to its end follows from the first of these.

use super::*;

const MOST: usize = 5;

/// Some text and a place in it.
fn any_place(bytes: &[u8; MOST]) -> (&[u8], usize) {
    let length: usize = kani::any();
    kani::assume(length <= MOST);
    let at: usize = kani::any();
    kani::assume(at < length);
    (&bytes[..length], at)
}

/// Whoever reads one sign after the other comes to the end, and not past it.
#[kani::proof]
fn a_sign_goes_on_and_stays_inside() {
    let bytes = kani::any();
    let (text, at) = any_place(&bytes);
    let (sign, next) = sign(text, at);
    assert!(at < next && next <= text.len());
    kani::cover!(next == at + 3, "a color");
    kani::cover!(sign == Sign::CutOff, "it ends within a color");
    kani::cover!(next == text.len(), "the last one");
}

/// Only a `$` begins anything but the byte that is there, and none is lost.
#[kani::proof]
fn only_a_dollar_means_something() {
    let bytes = kani::any();
    let (text, at) = any_place(&bytes);
    let (sign, next) = sign(text, at);
    if text[at] != b'$' {
        assert!(sign == Sign::Byte(text[at]) && next == at + 1);
    }
    if let Sign::Byte(byte) = sign {
        assert!(byte == text[at]);
    }
    kani::cover!(matches!(sign, Sign::Byte(b'$')), "a dollar itself");
    kani::cover!(matches!(sign, Sign::Code(_)), "a code");
}

/// A wrong rule, which shows that the proofs can fail: one at the end is not two bytes long.
#[kani::proof]
#[kani::should_panic]
fn a_dollar_takes_two_bytes() {
    let bytes = kani::any();
    let (text, at) = any_place(&bytes);
    let (_, next) = sign(text, at);
    kani::cover!(text[at] == b'$', "a dollar");
    assert!(text[at] != b'$' || next >= at + 2);
}
