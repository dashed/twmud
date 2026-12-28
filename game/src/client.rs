//! What the game keeps for the connection of a player: the lines that were typed and are not
//! carried out yet, the text that the player is to read, and how much of it their client has not
//! taken yet.
//!
//! The connection itself belongs to the program around the game. It hands in what was typed as
//! long as there is room, writes what waits without ever blocking, and says how much was taken.
//!
//! What the game promises is in `spec/pulse/Pulse.tla`:
//!
//! - **Nobody waits for the client of somebody else.** Whoever reads what they are sent has a turn
//!   in every pulse, unless a command makes them wait.
//! - **A client that does not read has no turn** until it has taken all that waits for it. Its
//!   player does not act without seeing what comes of it, and makes no more text.
//! - **Text arrives whole and in order**, or the connection ends. It ends when the client has been
//!   behind for [`Client::PATIENCE`] pulses in a row, or when too much waits for it.
//! - **What is kept is bounded**, for each player and in both directions.

pub mod panels;

use std::collections::VecDeque;
use std::num::NonZeroUsize;
use std::ops::Range;

use crate::commands::TypedLine;
use crate::session::gmcp::{MAX_QUEUED, OFFER, Terminal};
use crate::session::{Sent, Waiting};

/// A frame that never started stays with its game. For a frame
/// started on this line the writer must finish the same bytes,
/// even while the game is parked. The next write in that game
/// acknowledges those bytes without sending a second copy.
#[derive(Clone, Copy, Default)]
pub struct PartialWrite(Option<NonZeroUsize>);

impl PartialWrite {
    /// After publication, hand over only the unfinished message.
    /// Until the game counts those bytes, another switch owes nothing.
    #[must_use]
    pub fn hand_over(&mut self, source: &Client, host: &mut Client) -> bool {
        if self.0.is_some() || source.partial == 0 {
            return true;
        }
        let Some(rest) = source.unread().get(..source.partial) else {
            return false;
        };
        if host.is_behind() {
            return false;
        }
        host.show(rest);
        *self = source.count_on_return();
        true
    }

    /// The caller records what the game should count. No part of a
    /// later frame may get ahead of what the host still owes.
    pub fn offer(
        &mut self,
        host: &Client,
        bytes: &[u8],
        send: impl FnOnce(&[u8]) -> std::io::Result<usize>,
    ) -> std::io::Result<usize> {
        if host.is_behind() {
            return Ok(0);
        }
        if let Some(n) = self.0 {
            if n.get() > bytes.len() {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            self.0 = None;
            return Ok(n.get());
        }
        let count = send(bytes)?;
        if count > bytes.len() {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
        Ok(count)
    }
}

/// Whether the connection goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Standing {
    /// The client has taken all that it was sent.
    UpToDate,
    /// It has not, for so many pulses in a row now.
    Behind(u16),
    /// It is given up, as if its line had dropped. The character stays in the game.
    GivenUp,
}

#[derive(Clone, Debug, Default)]
pub struct Client {
    typed: VecDeque<TypedLine>,
    /// The bytes in `typed`, and one more for each line.
    typed_bytes: usize,
    /// How many pulses until the next command, `wait` in the C++ server. It goes on below 0.
    wait: i32,
    /// What the player is to read, and is not sent yet.
    waits: Waiting,
    /// What was sent, and the client has not taken it yet.
    unread: Vec<u8>,
    /// Remaining sizes of the complete protocol messages appended
    /// behind echo and text. Together they occupy at most MAX_QUEUED bytes.
    protocol: VecDeque<usize>,
    /// Bytes still owed on the one message the line has already begun.
    partial: usize,
    /// Within unread, what went through write_to_descriptor in comm.c.
    text: Range<usize>,
    /// For how many pulses in a row it has been behind.
    behind: u16,
}

impl Client {
    /// Pulses until a client is given up that does not read: 30 seconds, `GMCP_STUCK_PULSES`.
    pub const PATIENCE: u16 = 120;
    /// How many bytes wait at most to be carried out. More stay with the system, which then lets
    /// the client wait. One line always has room.
    pub const MOST_TYPED: usize = crate::pulse::recording::MOST_EVENT_BYTES;
    /// How many bytes may wait for a client.
    pub const MOST_UNREAD: usize = 1 << 20;

    /// Somebody new, who has their first turn as soon as they have typed a line.
    pub fn new() -> Client {
        Client::default()
    }

    /// A full game sends just these words and closes the line.
    /// No option offer or greeting precedes them.
    pub fn turned_away() -> Client {
        let mut client = Client::new();
        client.show(b"Sorry.. The game is full...\n\r");
        client
    }

    /// An admitted connection gets the offer before anything in the greeting.
    pub fn greeted() -> Client {
        let mut client = Client::new();
        client.queue(&OFFER);
        client
    }

    /// Returns only text for the player. Negotiation replies wait behind
    /// any bytes already on their way.
    pub fn hears_from_terminal(&mut self, terminal: &mut Terminal, bytes: Vec<u8>) -> Vec<u8> {
        terminal.text(bytes, |reply| self.queue(&reply))
    }

    /// A replay has already counted each recorded write. Its next
    /// write must count the rest sent while this game was put aside.
    pub fn count_on_return(&self) -> PartialWrite {
        PartialWrite(NonZeroUsize::new(self.partial))
    }

    /// Option replies and notices of death can go behind a partly sent
    /// message. Each message fits in full or stays out.
    fn queue(&mut self, bytes: &[u8]) {
        // The text and echo still in front of it have a separate allowance.
        let queued = self.unread.len().saturating_sub(self.text.end);
        if !bytes.is_empty() && bytes.len() <= MAX_QUEUED.saturating_sub(queued) {
            self.protocol.push_back(bytes.len());
            self.unread.extend_from_slice(bytes);
        }
    }

    /// The player has typed a line. If there is no room for it, it comes back, and the program
    /// around the game keeps it and reads no more from this client for now.
    pub fn typed(&mut self, line: TypedLine) -> Result<(), TypedLine> {
        let bytes = self.typed_bytes + line.len() + 1;
        if bytes > Client::MOST_TYPED && !self.typed.is_empty() {
            return Err(line);
        }
        self.typed_bytes = bytes;
        self.typed.push_back(line);
        Ok(())
    }

    /// The line that is carried out in this pulse, if the player has a turn: one in each pulse.
    /// While the client is behind it has none, and the time that a command makes the player wait
    /// stands still as well.
    pub fn turn(&mut self) -> Option<TypedLine> {
        if self.is_behind() {
            return None;
        }
        self.wait = self.wait.saturating_sub(1);
        if self.wait > 0 {
            return None;
        }
        let line = self.typed.pop_front()?;
        self.typed_bytes -= line.len() + 1;
        self.wait = 1;
        Some(line)
    }

    /// The command just carried out makes the player wait: `WAIT_STATE`.
    pub fn wait(&mut self, pulses: i32) {
        self.wait = pulses;
    }

    /// The player is to read this. It waits with the game until it is sent, at whatever time in
    /// the pulse this happens, and costs the player no turn.
    pub fn tell(&mut self, text: &[u8]) {
        self.waits.tell(text);
    }

    /// The same for what [`Sessions`](crate::session::Sessions) have to say, which can be the last.
    /// True if the connection must have its last write before the next command.
    #[must_use]
    pub fn add(&mut self, sent: Sent) -> bool {
        let open = !self.has_ended();
        let write_now = self.waits.add(sent);
        // An empty close ends the connection at once, as close_socket
        // does when a player changes windows. Never cancel an earlier
        // closing message which is already on its way.
        if open && self.nothing_more_to_send() {
            self.unread.clear();
            self.protocol.clear();
            self.partial = 0;
            self.text = 0..0;
        }
        write_now
    }

    /// Nothing more comes after what waits now.
    pub fn has_ended(&self) -> bool {
        self.waits.has_ended()
    }

    fn nothing_more_to_send(&self) -> bool {
        self.has_ended() && self.waits.at_once().is_empty() && self.waits.text().is_none()
    }

    /// A final text can still be waiting behind part of a message.
    pub fn is_finished(&self) -> bool {
        self.nothing_more_to_send() && !self.is_behind()
    }

    /// Send what the player is to read, in the parts of a pulse that are for this, in this `frame`.
    /// If the client is behind, it is kept until it is not. Says whether there was a text, which can
    /// be an empty one.
    pub fn send(&mut self, frame: impl FnOnce(Vec<u8>) -> Vec<u8>) -> bool {
        if self.is_behind() {
            return false;
        }
        let (echo, at_once, text) = self.waits.take();
        self.unread.extend(at_once);
        let is_told = text.is_some();
        self.unread.extend(text.map(frame).unwrap_or_default());
        self.text = echo..self.unread.len();
        is_told
    }

    /// What [`Client::send`] would send now, without its frame.
    pub fn waits(&self) -> Option<&[u8]> {
        self.waits.text().filter(|_| !self.is_behind())
    }

    /// Something that is not told but shown at once, as a prompt is, if the client is not behind.
    pub fn show(&mut self, text: &[u8]) {
        if !self.is_behind() {
            self.unread.extend_from_slice(text);
            self.text = 0..text.len();
        }
    }

    /// All that was sent and waits for the client, in order.
    pub fn unread(&self) -> &[u8] {
        &self.unread
    }

    /// Write as much as the line takes now. Count the game text in
    /// each part as it goes, even if a later write fails.
    pub fn write_now<E>(
        &mut self,
        mut write: impl FnMut(&[u8]) -> Result<usize, E>,
        mut count: impl FnMut(usize),
    ) -> Result<(), E> {
        while self.is_behind() {
            let taken = write(self.unread())?;
            if taken == 0 {
                return Ok(());
            }
            count(self.took(taken));
        }
        Ok(())
    }

    /// The client has taken this much. Return how many of those bytes count for stats.
    pub fn took(&mut self, bytes: usize) -> usize {
        if bytes == 0 {
            return 0;
        }
        self.unread.drain(..bytes);
        self.partial = interrupted(&self.text, bytes);
        // Keep the original write size and the archive of bytes offered
        // to the line. A single write can finish several queued messages.
        let mut extra = bytes.saturating_sub(self.text.end);
        while extra > 0
            && let Some(frame) = self.protocol.front_mut()
        {
            if extra < *frame {
                *frame -= extra;
                self.partial = *frame;
                break;
            }
            extra -= *frame;
            self.protocol.pop_front();
        }
        written(&mut self.text, bytes)
    }

    /// Whether the client has not taken all that it was sent: `gmcp_busy` in gmcp.c.
    pub fn is_behind(&self) -> bool {
        !self.unread.is_empty()
    }

    /// How it stands, asked once in each pulse, after all that can be written now was written:
    /// `gmcp_update` in gmcp.c.
    pub fn standing(&mut self) -> Standing {
        if !self.is_behind() {
            self.behind = 0;
            return Standing::UpToDate;
        }
        self.behind = self.behind.saturating_add(1);
        let waits = self.waits.len() + self.unread.len();
        if self.behind >= Client::PATIENCE || waits > Client::MOST_UNREAD {
            Standing::GivenUp
        } else {
            Standing::Behind(self.behind)
        }
    }

    /// How many bytes are kept for this player.
    pub fn backlog(&self) -> usize {
        self.typed_bytes + self.waits.len() + self.unread.len()
    }
}

/// Echo control and the text after it are separate. A write ending
/// on their boundary has not begun the text.
fn interrupted(text: &Range<usize>, taken: usize) -> usize {
    if taken <= text.start {
        text.start - taken
    } else {
        text.end.saturating_sub(taken)
    }
}

/// The text in what was written and the part still to go. A short write
/// can stop among the echo controls, the text or the protocol bytes after it.
fn written(text: &mut Range<usize>, bytes: usize) -> usize {
    let count = text.end.min(bytes).saturating_sub(text.start);
    *text = text.start.saturating_sub(bytes)..text.end.saturating_sub(bytes);
    count
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// At every possible cut in the refusal, the line can take
    /// the rest, stall or go away. Count only what it took.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_full_game_finishes_the_word_if_the_line_takes_it() {
        let message = b"Sorry.. The game is full...\n\r";
        let first = usize::from(kani::any::<u8>());
        kani::assume(first <= message.len());
        let next = kani::any::<u8>();
        // A single arbitrary position checks every byte without a loop in memcmp.
        let at = usize::from(kani::any::<u8>());
        let agrees = |left: &[u8], start: usize| {
            assert_eq!(left.len(), message.len() - start);
            if at < left.len() {
                assert_eq!(left[at], message[start + at]);
            }
        };
        let mut attempts = 0;
        let mut sent = 0;
        let mut client = Client::turned_away();
        let result = client.write_now(
            |bytes| {
                attempts += 1;
                if attempts == 1 {
                    agrees(bytes, 0);
                    return Ok(first);
                }
                assert_eq!(attempts, 2);
                agrees(bytes, first);
                match next {
                    0 => Ok(0),
                    1 => Err(()),
                    _ => Ok(bytes.len()),
                }
            },
            |n| sent += n,
        );
        let short = first > 0 && first < message.len();
        let taken = if short && next > 1 {
            message.len()
        } else {
            first
        };
        assert_eq!(attempts, if short { 2 } else { 1 });
        assert_eq!(result.is_err(), short && next == 1);
        assert_eq!(sent, taken);
        agrees(client.unread(), taken);
        // gmcp_update counts one busy pulse, however many writes
        // were tried. A finished message clears the count.
        if result.is_ok() {
            let prior = u16::from(kani::any::<u8>());
            kani::assume(prior < 120);
            client.behind = prior;
            let waiting = taken < message.len();
            match client.standing() {
                Standing::UpToDate => {
                    assert!(!waiting);
                    assert_eq!(client.behind, 0);
                }
                Standing::Behind(n) => {
                    assert!(waiting && n < 120);
                    assert_eq!(n, prior + 1);
                    assert_eq!(client.behind, n);
                }
                Standing::GivenUp => assert!(waiting && prior == 119),
            }
            kani::cover!(waiting && prior == 119, "the last busy pulse");
        }
        kani::cover!(first == 0, "no room");
        kani::cover!(first == message.len(), "all at once");
        kani::cover!(short && next == 0, "stalled");
        kani::cover!(short && next == 1, "disconnected");
        kani::cover!(short && next > 1, "finished after a short write");
    }

    /// There are seven possible suffixes of two offers. Check the
    /// exact inputs to hand_over, including where each reply ends.
    fn remaining(source: &Client, left: usize) {
        let [a, b, c] = OFFER;
        let both = [a, b, c, a, b, c];
        assert!(source.unread() == &both[both.len() - left..]);
        assert_eq!(source.text, 0..0);
        let part = left % OFFER.len();
        assert_eq!(source.partial, part);
        assert_eq!(source.protocol.len(), left.div_ceil(OFFER.len()));
        if left != 0 {
            let first = if part == 0 { OFFER.len() } else { part };
            assert_eq!(source.protocol[0], first);
            if left > OFFER.len() {
                assert_eq!(source.protocol[1], OFFER.len());
            }
        }
    }

    /// Check every prefix, a stall, an optional second offer, then
    /// every length of the next write. Reuse the drained player queue.
    #[kani::proof]
    #[kani::unwind(8)]
    fn a_stalled_offer_keeps_its_boundary() {
        let mut source = Client::greeted();
        let host = Client::default();
        for first in 0..=OFFER.len() {
            for offers in 1..=2 {
                let more = offers == 2;
                let total = offers * OFFER.len();
                for took in 0..=total - first {
                    let mut game = PartialWrite::default();
                    remaining(&source, OFFER.len());
                    let paid = game.offer(&host, source.unread(), |_| Ok(first)).unwrap();
                    assert_eq!(paid, first);
                    assert_eq!(source.took(paid), 0);
                    assert_eq!(game.offer(&host, source.unread(), |_| Ok(0)).unwrap(), 0);
                    if more {
                        source.queue(&OFFER);
                    }
                    let paid = game.offer(&host, source.unread(), |_| Ok(took)).unwrap();
                    assert_eq!(paid, took);
                    assert_eq!(source.took(paid), 0);
                    assert_eq!(source.took(0), 0);
                    let end = first + took;
                    remaining(&source, total - end);
                    assert!(game.0.is_none());
                    kani::cover!(
                        more && took > 0 && end < OFFER.len(),
                        "part of the first frame"
                    );
                    kani::cover!(more && end == OFFER.len(), "only the first frame");
                    kani::cover!(
                        more && first == 0 && took == OFFER.len(),
                        "one whole offer after a stall"
                    );
                    kani::cover!(
                        more && end > OFFER.len() && end < total,
                        "part of the second frame"
                    );
                    kani::cover!(more && end == total, "both offers complete");
                    kani::cover!(first == 0, "an untouched message");
                    kani::cover!(first == 1, "only IAC got through");
                    kani::cover!(first == 2, "only the option remains");
                    kani::cover!(first == OFFER.len(), "nothing to finish");
                    assert_eq!(source.took(total - end), 0);
                    source.queue(&OFFER);
                }
            }
        }
    }

    /// Reach those same seven suffixes by taking one byte at a time.
    /// At each one, the replay and the parked game have the same credit.
    #[kani::proof]
    #[kani::unwind(8)]
    fn a_rewind_preserves_the_offer_at_every_byte() {
        let mut source = Client::greeted();
        let mut game = PartialWrite::default();
        let mut host = Client::default();
        host.show(b".");
        assert_eq!(
            game.offer(&host, source.unread(), |_| unreachable!())
                .unwrap(),
            0
        );
        assert!(game.hand_over(&source, &mut host));
        assert!(host.unread() == b".");
        assert_eq!(host.took(1), 1);
        assert!(game.0.is_none());

        source.queue(&OFFER);
        let total = 2 * OFFER.len();
        for end in 0..=total {
            remaining(&source, total - end);
            let pending = source.unread();
            let progress = end % OFFER.len();
            let begun = progress != 0;
            let owed = if begun { &OFFER[progress..] } else { &[][..] };
            let snapshot = source.count_on_return();
            assert!(game.hand_over(&source, &mut host));
            assert_eq!(snapshot.0, NonZeroUsize::new(owed.len()));
            assert_eq!(game.0, snapshot.0);
            let replayed: bool = kani::any();
            let mut active = if replayed { snapshot } else { game };
            assert!(active.hand_over(&source, &mut host));
            if begun {
                assert!(host.unread() == owed);
                assert_eq!(active.offer(&host, pending, |_| unreachable!()).unwrap(), 0);
                assert_eq!(host.took(owed.len()), owed.len());
            }
            assert!(!host.is_behind());
            host.show(b"!");
            assert_eq!(active.offer(&host, pending, |_| unreachable!()).unwrap(), 0);
            assert!(active.hand_over(&source, &mut host));
            assert!(host.unread() == b"!");
            assert_eq!(host.took(1), 1);
            assert!(active.hand_over(&source, &mut host));
            assert!(!host.is_behind());

            let mut sent = 0;
            let paid = active
                .offer(&host, pending, |bytes| {
                    sent += bytes.len();
                    Ok(bytes.len())
                })
                .unwrap();
            assert_eq!(paid, if begun { owed.len() } else { pending.len() });
            assert_eq!(sent, if begun { 0 } else { pending.len() });
            let later = &pending[paid..];
            assert_eq!(
                active.offer(&host, later, |bytes| Ok(bytes.len())).unwrap(),
                later.len()
            );
            assert_eq!(active.offer(&host, b"?", |_| Ok(0)).unwrap(), 0);
            kani::cover!(begun && replayed, "a reconstructed moment");
            kani::cover!(begun && !replayed, "an undo");
            assert!(active.0.is_none());
            game = active;
            if end < total {
                assert_eq!(source.took(1), 0);
            }
        }
    }

    /// A handover has no last word. A connection with a word to
    /// read must take it after the rest, even if told again to end.
    #[kani::proof]
    #[kani::unwind(4)]
    fn a_final_word_waits_but_an_empty_end_closes_the_line() {
        use crate::session::Then;
        let to = kani::any();
        let ends = |word| Sent {
            to,
            echo: Vec::new(),
            then: Then::Ends(word),
        };
        let mut client = Client::new();
        let pending: u8 = kani::any();
        let word: u8 = kani::any();
        client.show(&[pending]);
        let last = kani::any::<bool>();
        assert_eq!(
            client.add(ends(if last { vec![word] } else { Vec::new() })),
            last
        );
        assert!(client.has_ended() && client.is_finished() == !last);
        if last {
            assert!(client.unread() == [pending]);
            assert!(client.took(1) == 1);
            assert!(!client.is_finished());
            client.send(|text| text);
            assert!(!client.add(ends(Vec::new())));
            assert!(client.unread() == [word] && !client.is_finished());
            assert!(client.took(1) == 1);
        }
        assert!(client.unread().is_empty() && client.is_finished());
        kani::cover!(
            last && pending != word,
            "a different last word after the first"
        );
        kani::cover!(!last, "an immediate close");
    }

    /// No matter where either write ends, the same text has been counted
    /// exactly once, and the same part waits for the next write.
    #[kani::proof]
    fn only_text_written_counts() {
        let start = kani::any::<usize>();
        let end = kani::any::<usize>();
        let one = kani::any::<usize>();
        let total = kani::any::<usize>();
        kani::assume(start <= end && one <= total);
        let mut text = start..end;
        if one > 0 {
            let owed = interrupted(&text, one);
            if one < start {
                assert_eq!(owed, start - one);
            } else if one > start && one < end {
                assert_eq!(owed, end - one);
            } else {
                assert_eq!(owed, 0);
            }
        }
        let first = written(&mut text, one);
        let second = written(&mut text, total - one);
        let count = |n: usize| {
            if n <= start {
                0
            } else if n < end {
                n - start
            } else {
                end - start
            }
        };
        assert_eq!(first, count(one));
        assert_eq!(first + second, count(total));
        assert_eq!(text.start, if total >= start { 0 } else { start - total });
        assert_eq!(text.end - text.start, end - start - count(total));
        kani::cover!(
            one < start && start < total && total < end,
            "from echo into text"
        );
        kani::cover!(
            start < one && one < end && total > end,
            "past the end of the text"
        );
        kani::cover!(
            one > 0 && one == total && total < start,
            "only echo and then a lost connection"
        );
    }
}
