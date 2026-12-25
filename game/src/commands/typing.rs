//! How the bytes that a player sends become lines: `process_input` in `comm.c`, after the
//! telnet commands have been taken out of them.

/// The most bytes of a line that count.
pub const LONGEST_LINE: usize = 254;
/// The most bytes that wait for the end of their line.
const LONGEST_WAIT: usize = 4095;

/// What a player has typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Line(Vec<u8>),
    /// A line that was too long, as far as it counts. The player is told so at once, before
    /// anything that waits to be sent: [`Typed::notice`].
    Cut(Vec<u8>),
    /// `^old^new`, but the last line has no `old`, or there is no second `^`. There is no line
    /// then, only [`Typed::notice`], which waits its turn.
    NothingToReplace,
}

impl Typed {
    /// What the player is told.
    pub fn notice(&self) -> Option<Vec<u8>> {
        match self {
            Typed::Line(_) => None,
            Typed::Cut(line) => {
                Some([b"Line too long. Truncated to:\n\r", &line[..], b"\n\r"].concat())
            }
            Typed::NothingToReplace => Some(b"Invalid substitution.\n\r".to_vec()),
        }
    }
}

/// What one connection has typed that is no line yet, and its last line.
#[derive(Clone, Debug, Default)]
pub struct Typing {
    waiting: Vec<u8>,
    last: Vec<u8>,
}

impl Typing {
    /// How many bytes can be received, always one or more. The C++ server does not read more at
    /// once, and what somebody sent besides waits for the next time.
    pub fn room(&self) -> usize {
        LONGEST_WAIT - self.waiting.len()
    }

    /// The lines that are whole once these bytes have come, in one read and no more than
    /// [`Typing::room`].
    ///
    /// A line is only taken when its end is there, so it makes no difference how a client's bytes
    /// are split into reads, but for one thing: line ends that follow each other in one read are
    /// one. When a read ends between them, the next begins with an empty line.
    pub fn receive(&mut self, bytes: &[u8]) -> Vec<Typed> {
        let bytes = &bytes[..bytes.len().min(self.room())];
        // A byte 0 says nothing: telnet sends a return alone as CR and 0.
        self.waiting.extend(bytes.iter().filter(|byte| **byte != 0));
        let mut typed = Vec::new();
        while let Some(next) = self.next() {
            typed.push(next);
        }
        if self.room() == 0 {
            // Keep only what counts of a line without an end.
            let (mut line, more) = typed_out(&self.waiting);
            line.extend(more);
            self.waiting = line;
        }
        typed
    }

    /// Take the first line that waits, if its end is there.
    fn next(&mut self) -> Option<Typed> {
        let end = self.waiting.iter().position(|byte| is_line_end(*byte))?;
        let (line, more) = typed_out(&self.waiting[..end]);
        let ends = self.waiting[end..]
            .iter()
            .take_while(|byte| is_line_end(**byte));
        let used = end + ends.count();
        self.waiting.drain(..used);
        let Some(line) = self.meant(line) else {
            return Some(Typed::NothingToReplace);
        };
        self.last.clone_from(&line);
        Some(match more {
            Some(_) => Typed::Cut(line),
            None => Typed::Line(line),
        })
    }

    /// `!` is the last line again, and `^old^new` the last line with the first `old` changed.
    fn meant(&self, line: Vec<u8>) -> Option<Vec<u8>> {
        if line == b"!" {
            return Some(self.last.clone());
        }
        let Some(change) = line.strip_prefix(b"^") else {
            return Some(line);
        };
        let end = change.iter().position(|b| *b == b'^')?;
        let (old, new) = (&change[..end], &change[end + 1..]);
        let at = (0..=self.last.len()).find(|at| self.last[*at..].starts_with(old))?;
        let mut changed = [&self.last[..at], new, &self.last[at + old.len()..]].concat();
        changed.truncate(LONGEST_LINE);
        Some(changed)
    }
}

/// The line that these bytes type, as far as it counts, and the first byte that is too many.
fn typed_out(bytes: &[u8]) -> (Vec<u8>, Option<u8>) {
    let mut line = Vec::new();
    for byte in bytes {
        match byte {
            _ if line.len() >= LONGEST_LINE => return (line, Some(*byte)),
            b'\x08' => {
                line.pop();
            }
            b' '..=b'~' => line.push(*byte),
            _ => {}
        }
    }
    (line, None)
}

/// Either byte ends a line.
pub(crate) fn is_line_end(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}
