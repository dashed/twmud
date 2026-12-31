//! Reading the codes of a text: the one place that says what a `$` means.
//!
//! The byte scanner lives in [`rules::phrase`], where Lean proves that `Source::Typed` text is
//! emitted verbatim for any length and `Source::Coded` text always advances.

#[cfg(kani)]
mod proofs;

pub use rules::phrase::{Sign, Source, next_sign, tokenize};

/// Whether this byte is there twice when it means itself, whatever comes behind it.
pub fn is_twice(byte: u8) -> bool {
    byte == b'$'
}

/// What stands at `at`, which is inside the text, and where the next one begins.
pub fn sign(text: &[u8], at: usize) -> (Sign, usize) {
    match next_sign(Source::Coded, text, at) {
        Some(found) => found,
        None => (Sign::Byte(0), at),
    }
}
