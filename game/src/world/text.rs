//! Text as the files and the players send it: bytes, of any encoding.

use std::fmt;
use std::sync::Arc;

/// A text that is not changed any more. A copy of it is cheap: thousands of monsters share the
/// texts of their template.
///
/// The C++ server has a null pointer for some texts that are empty. Here they are empty.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Text(Arc<[u8]>);

impl Text {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// The same text by identity, not merely the same words. An editor holds a
    /// copy of a keyword until it is done with that field.
    pub(crate) fn same_allocation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How many bytes are not part of a character in UTF-8. Plain ASCII has none.
    pub fn bytes_not_utf8(&self) -> usize {
        let chunks = self.0.utf8_chunks();
        chunks.map(|chunk| chunk.invalid().len()).sum()
    }
}

impl From<&[u8]> for Text {
    fn from(bytes: &[u8]) -> Text {
        Text(bytes.into())
    }
}

impl From<Vec<u8>> for Text {
    fn from(bytes: Vec<u8>) -> Text {
        Text(bytes.into())
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Text {
        text.as_bytes().into()
    }
}

/// ASCII as it is, and the rest as escapes.
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.escape_ascii().fmt(f)
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{self}\"")
    }
}
