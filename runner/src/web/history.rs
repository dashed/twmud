//! A cursor counts complete page messages. A network retry can continue at
//! that cursor. A new document has no previous panel state, so it gets
//! recent game text and requests the *current* reports from the game.

use std::collections::VecDeque;
use std::fmt::Write as _;

use crate::telnet::page;

// One maximum GMCP packet fits even as lossy UTF-8. Both limits matter:
// many tiny messages must not consume unbounded space in the queue.
const BYTES: usize = 256 * 1024;
const MESSAGES: usize = 1024;
const SCROLLBACK: usize = 32 * 1024;

#[derive(Default)]
pub(super) struct History {
    messages: VecDeque<String>,
    bytes: usize,
    last: u64,
    password: bool,
}

impl History {
    pub(super) fn record(&mut self, kind: char, body: &str) {
        if kind == 'E' {
            self.password = body == "0";
        }
        let message = page::message(kind, body);
        self.bytes += message.len();
        self.last += 1;
        self.messages.push_back(message);
        while self.bytes > BYTES || self.messages.len() > MESSAGES {
            if let Some(old) = self.messages.pop_front() {
                self.bytes -= old.len();
            }
        }
    }

    pub(super) fn last(&self) -> u64 {
        self.last
    }

    pub(super) fn retained(&self) -> u64 {
        u64::try_from(self.messages.len()).unwrap_or(u64::MAX)
    }

    fn pending(&self, cursor: u64) -> Option<usize> {
        let retained = u64::try_from(self.messages.len()).ok()?;
        usize::try_from(rules::web::replay_start(self.last, retained, cursor)?).ok()
    }

    /// The initial response and the cursor it represents are taken under
    /// the same lock as record(). No turn of the game can fall between.
    pub(super) fn start(
        &self,
        session: &str,
        turn: u64,
        after: Option<u64>,
        gmcp: bool,
    ) -> (String, u64) {
        let resumed = turn != 1;
        let reset = after.is_none_or(|id| self.pending(id).is_none());
        let hello = serde_json::json!({
            "session": session, "turn": turn, "resumed": resumed, "reset": reset,
            "echo": !self.password,
        });
        let mut output = format!("event: ready\ndata: {hello}\n\n");
        if !reset {
            return (output, after.unwrap_or_default());
        }
        if resumed {
            // Never play old deaths, gear, room transitions or other GMCP
            // reports into a new document. Only the server's own text.
            let mut size = 0;
            let recent = self
                .messages
                .iter()
                .rev()
                .filter_map(|m| m.strip_prefix('T'))
                .take_while(|body| {
                    size += body.len();
                    size <= SCROLLBACK
                })
                .collect::<Vec<_>>();
            if !recent.is_empty() {
                let mut text = String::from("T");
                text.extend(recent.into_iter().rev());
                data(&mut output, &text);
            }
            if gmcp {
                data(&mut output, "S");
            }
            if self.last > 0 {
                let _ = writeln!(output, "id: {}", self.last);
            }
            data(&mut output, if self.password { "E0" } else { "E1" });
        }
        (output, self.last)
    }

    /// A slow reader that lost events must negotiate a new snapshot.
    pub(super) fn append_from(&self, start: u64, cursor: &mut u64, output: &mut String) -> bool {
        let Ok(start) = usize::try_from(start) else {
            return false;
        };
        if start > self.messages.len() {
            return false;
        }
        for message in self.messages.range(start..) {
            *cursor += 1;
            let _ = writeln!(output, "id: {cursor}");
            data(output, message);
        }
        true
    }

    #[cfg(test)]
    pub(super) fn append(&self, cursor: &mut u64, output: &mut String) -> bool {
        let Some(start) = rules::web::replay_start(self.last, self.retained(), *cursor) else {
            return false;
        };
        self.append_from(start, cursor, output)
    }
}

// One JSON string per SSE record, including for ANSI, bare CR and LF.
pub(super) fn data(output: &mut String, message: &str) {
    let _ = writeln!(output, "data: {}\n", serde_json::Value::from(message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_continuing_page_gets_each_intervening_message() {
        let mut history = History::default();
        for (kind, body) in [
            ('T', "First.\r\n"),
            ('G', "Char.Died {\"num\":2}"),
            ('T', "Second.\r\n\nid: 44\n\ndata: \"X\"\n\u{001b}[0m"),
            ('E', "0"),
        ] {
            history.record(kind, body);
        }
        let (snapshot, cursor) = history.start("t", 2, None, true);
        assert!(snapshot.contains("\"reset\":true"));
        assert!(!snapshot.contains("Char.Died"));
        assert!(
            snapshot
                .contains(r#"data: "TFirst.\r\nSecond.\r\n\nid: 44\n\ndata: \"X\"\n\u001b[0m""#)
        );
        assert!(snapshot.ends_with("data: \"S\"\n\nid: 4\ndata: \"E0\"\n\n"));
        assert_eq!(cursor, 4);

        let (mut output, mut cursor) = history.start("t", 3, Some(1), true);
        assert!(output.contains("\"reset\":false"));
        assert!(history.append(&mut cursor, &mut output));
        assert_eq!(cursor, 4);
        assert_eq!(output.matches("\nid: ").count(), 3);
        assert!(output.contains("Char.Died"));
        assert!(!output.contains("First."));
        let previous = output.clone();
        assert!(history.append(&mut cursor, &mut output));
        assert_eq!(previous, output);
    }

    #[test]
    fn retention_is_bounded_even_for_one_byte_messages_and_a_gap_needs_a_snapshot() {
        for body in ["", &"a".repeat(8192)] {
            let mut history = History::default();
            history.record('E', "0");
            for _ in 0..=MESSAGES {
                history.record('T', body);
            }
            assert!(history.bytes <= BYTES && history.messages.len() <= MESSAGES);
            assert!(!history.append(&mut 1, &mut String::new()));
            let (snapshot, cursor) = history.start("t", 5, Some(1), false);
            assert!(snapshot.contains("\"reset\":true"));
            assert!(snapshot.len() < SCROLLBACK + 512);
            assert!(snapshot.ends_with("data: \"E0\"\n\n"));
            assert_eq!(cursor, history.last());
        }
    }
}
