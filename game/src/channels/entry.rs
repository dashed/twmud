//! What the log can say, and of what a god wants to read there: `log_flags`. Who says it asks
//! [`logs`](super::log::logs).

/// What an entry of the log is about: `LOG_*` in structs.h.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Programs,
    Players,
    Gods,
    Errors,
    /// Nothing is about this any more.
    Quilan,
    Connections,
}

impl Subject {
    pub const ALL: [Subject; 6] = [
        Subject::Programs,
        Subject::Players,
        Subject::Gods,
        Subject::Errors,
        Subject::Quilan,
        Subject::Connections,
    ];

    const fn bit(self) -> i64 {
        1 << self as u8
    }
}

/// The subjects of which somebody wants to read. A save has them, and what it has in other bits stays until
/// all are turned on or off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wanted(i64);

impl Wanted {
    pub(super) const NONE: Wanted = Wanted(0);
    /// `LOG_ALL`
    pub(super) const ALL: Wanted = Wanted((1 << Subject::ALL.len()) - 1);

    /// As a save has it.
    pub const fn from_bits(bits: i64) -> Wanted {
        Wanted(bits)
    }

    pub const fn bits(self) -> i64 {
        self.0
    }

    pub(super) const fn has(self, subject: Subject) -> bool {
        self.0 & subject.bit() != 0
    }

    /// The other way round for this subject.
    pub(super) const fn switched(self, subject: Subject) -> Wanted {
        Wanted(self.0 ^ subject.bit())
    }
}

/// Which gods may read of it, if they want to.
#[derive(Clone, Copy, Debug)]
pub enum Gods {
    All,
    /// Those who are trusted with this, or more.
    From(i32),
}

/// Something to say, and for whom. Whoever makes one says which gods may read it, as one who is not seen may do
/// something without the knowledge of those below:
///
/// ```compile_fail,E0061
/// use game::channels::log::{Entry, Subject};
/// let line = Entry::new(Subject::Players, "Shutdown by somebody whom you do not see.");
/// ```
///
/// ```
/// use game::channels::log::{Entry, Gods, Subject};
/// let line = Entry::new(Subject::Players, Gods::From(50), "Shutdown by somebody whom you do not see.");
/// ```
#[derive(Clone, Copy, Debug)]
#[must_use = "nobody reads it before `logs` has it"]
pub struct Entry<'a> {
    text: &'a [u8],
    is_for: For,
}

#[derive(Clone, Copy, Debug)]
enum For {
    TheFile,
    /// The gods who want to read of this, but for those who are trusted with less.
    Gods {
        subject: Subject,
        least: i32,
        /// And for the file.
        is_kept: bool,
    },
}

impl<'a> Entry<'a> {
    /// For the file, and for these gods if they want to read of this: `log_msg`.
    pub fn new(subject: Subject, gods: Gods, text: &'a (impl AsRef<[u8]> + ?Sized)) -> Entry<'a> {
        let least = match gods {
            Gods::All => 0,
            Gods::From(trust) => trust,
        };
        Entry {
            text: text.as_ref(),
            is_for: For::Gods {
                subject,
                least,
                is_kept: true,
            },
        }
    }

    /// For the file alone: `slog`.
    pub fn of_the_file(text: &'a (impl AsRef<[u8]> + ?Sized)) -> Entry<'a> {
        Entry {
            text: text.as_ref(),
            is_for: For::TheFile,
        }
    }

    /// Not for the file: `WriteToImmort`.
    pub fn unwritten(mut self) -> Entry<'a> {
        if let For::Gods { is_kept, .. } = &mut self.is_for {
            *is_kept = false;
        }
        self
    }

    pub(super) fn kept(self) -> Option<LogLine<'a>> {
        match self.is_for {
            For::TheFile | For::Gods { is_kept: true, .. } => Some(LogLine(self.text)),
            For::Gods { is_kept: false, .. } => None,
        }
    }

    pub(super) fn for_gods(self) -> Option<(Subject, i32, &'a [u8])> {
        match self.is_for {
            For::TheFile => None,
            For::Gods { subject, least, .. } => Some((subject, least, self.text)),
        }
    }
}

/// A copy for the file alone. Also used by an act that has already gone to its audience.
pub(crate) fn file_only(text: &[u8], keep: impl FnOnce(LogLine<'_>)) {
    if let Some(line) = Entry::of_the_file(text).kept() {
        keep(line);
    }
}

/// Only an [`Entry`] for the file can give [`logs`](super::log::logs) a line to keep.
///
/// ```compile_fail,E0423
/// let line = game::channels::log::LogLine(b"Everybody is a god from now on.");
/// ```
#[derive(Clone, Copy, Debug)]
pub struct LogLine<'a>(&'a [u8]);

impl<'a> LogLine<'a> {
    pub fn text(self) -> &'a [u8] {
        self.0
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A switch changes the subject that it is for, and no other bit.
    #[kani::proof]
    fn a_switch_is_for_one_subject() {
        let before = Wanted::from_bits(kani::any());
        let (n, m): (usize, usize) = (kani::any(), kani::any());
        kani::assume(n < Subject::ALL.len() && m < Subject::ALL.len());
        let (one, other) = (Subject::ALL[n], Subject::ALL[m]);
        let after = before.switched(one);
        kani::cover!(n != m && after.has(other));
        kani::cover!(n == m && after.has(other));
        assert!(after.has(other) == (before.has(other) != (n == m)));
        assert!(after.bits() & !Wanted::ALL.bits() == before.bits() & !Wanted::ALL.bits());
        assert!(Wanted::ALL.has(one) && !Wanted::NONE.has(one));
    }
}
