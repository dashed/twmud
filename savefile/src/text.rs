//! Texts as a save can hold them.

use std::fmt;

/// A text that fits into a save: at most `MOST` bytes, of any encoding, and none of them 0, with
/// which the C++ server ends a text. So nothing is lost when it is written.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bounded<const MOST: usize>(Vec<u8>);

/// `putstring` in db.player.c: one byte says how long it is.
pub type ShortText = Bounded<255>;
/// `putsstring`: one byte, or a byte 255 and then two. The format could hold 65,535 bytes, but the
/// C++ server has room for 4,095 in its memory (`MAX_STRING_LENGTH`).
pub type LongText = Bounded<4095>;

/// Why a text does not fit into a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    TooLong,
    /// There is a byte 0 at this place.
    Zero(usize),
}

impl<const MOST: usize> Bounded<MOST> {
    pub const MOST: usize = MOST;

    pub fn new(bytes: impl Into<Vec<u8>>) -> Result<Self, Unfit> {
        let bytes = bytes.into();
        match fitting(&bytes, MOST) {
            all if all == bytes.len() => Ok(Bounded(bytes)),
            most if most == MOST => Err(Unfit::TooLong),
            zero => Err(Unfit::Zero(zero)),
        }
    }

    /// What fits of a text, from its beginning, and how many bytes do not.
    pub fn cut(bytes: impl Into<Vec<u8>>) -> (Self, usize) {
        let mut bytes = bytes.into();
        let kept = fitting(&bytes, MOST);
        let lost = bytes.len() - kept;
        bytes.truncate(kept);
        (Bounded(bytes), lost)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// How many bytes from the beginning have no 0 among them, up to `most`.
pub(super) fn fitting(bytes: &[u8], most: usize) -> usize {
    let within = &bytes[..bytes.len().min(most)];
    within.iter().position(|b| *b == 0).unwrap_or(within.len())
}

/// ASCII as it is, and the rest as escapes.
impl<const MOST: usize> fmt::Debug for Bounded<MOST> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\"", self.0.escape_ascii())
    }
}

/// What nobody should read in a log or in the output of a test: the password, and where somebody
/// plays from.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Private(pub ShortText);

impl fmt::Debug for Private {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({} bytes)", self.0.as_bytes().len())
    }
}
