//! Reading the codes of a text: the one place that says what a `$` means.
//!
//! It is written for a proof: plain loops over bytes, nothing of the world, and [`sign`] always goes
//! at least one byte further.

#[cfg(kani)]
mod proofs;

/// What stands at one place of a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    /// This byte itself. `$$` is one `$`, and so is one at the end of the text.
    Byte(u8),
    /// `$` and this letter.
    Code(u8),
    /// `$C` or `$c`, and the letter of the color.
    Color(u8, u8),
    /// `$C` or `$c` at the end of the text, without a color.
    CutOff,
}

/// Whether this byte is there twice when it means itself, whatever comes behind it.
pub fn is_twice(byte: u8) -> bool {
    byte == b'$'
}

/// What stands at `at`, which is inside the text, and where the next one begins.
pub fn sign(text: &[u8], at: usize) -> (Sign, usize) {
    let byte = text[at];
    if byte != b'$' || text.len() - at < 2 {
        return (Sign::Byte(byte), at + 1);
    }
    let letter = text[at + 1];
    if letter == b'$' {
        (Sign::Byte(b'$'), at + 2)
    } else if letter != b'C' && letter != b'c' {
        (Sign::Code(letter), at + 2)
    } else if text.len() - at < 3 {
        (Sign::CutOff, at + 2)
    } else {
        (Sign::Color(letter, text[at + 2]), at + 3)
    }
}
