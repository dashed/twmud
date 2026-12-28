//! The program packed with a recording owns its replay. The first seven
//! bytes decide which protocol the launcher must speak to that program.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Original {
    /// A failed or short write applies to whichever write comes next.
    One,
    /// The connection and the write are both identified.
    Two,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Original(Original),
    HostV1,
}

impl Format {
    pub const fn magic(self) -> &'static [u8; 7] {
        match self {
            Self::Original(Original::One) => b"TWREC1\n",
            Self::Original(Original::Two) => b"TWREC2\n",
            Self::HostV1 => b"TWHST1\n",
        }
    }

    pub fn split(bytes: &[u8]) -> Option<(Self, &[u8])> {
        [
            Self::Original(Original::Two),
            Self::Original(Original::One),
            Self::HostV1,
        ]
        .into_iter()
        .find_map(|which| bytes.strip_prefix(which.magic()).map(|rest| (which, rest)))
    }
}

/// FNV-1a, stable across machines. Detects accidental changes to builds
/// or to a game's output. Never substitutes for comparing file contents.
pub fn fingerprint(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}
