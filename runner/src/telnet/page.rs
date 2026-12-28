//! The messages between the page and the game, independent of either socket.

use std::io::{self, Write};

use crate::telnet;

/// The longest line passed on to the game.
const LINE_MAX: usize = 1024;

/// A message for the browser.
pub fn message(kind: char, body: &str) -> String {
    let mut text = String::with_capacity(body.len() + 1);
    text.push(kind);
    text.push_str(body);
    text
}

/// Deliver everything in one reading, in the order the page expects.
pub fn to_page(out: &telnet::Output, mut say: impl FnMut(char, &str) -> bool) -> bool {
    let mut said = true;
    // A death is told before the menu. A single read can contain both.
    let text = |bytes: &[u8]| bytes.iter().copied().map(char::from).collect::<String>();
    let mut at = 0;
    for (&end, message) in out.before.iter().zip(&out.gmcp) {
        if at != end {
            said &= say('T', &text(&out.data[at..end]));
        }
        said &= say('G', &String::from_utf8_lossy(message));
        at = end;
    }
    if at != out.data.len() {
        said &= say('T', &text(&out.data[at..]));
    }
    if out.gmcp_started {
        said &= say('S', "");
    }
    if let Some(echo) = out.local_echo {
        said &= say('E', if echo { "1" } else { "0" });
    }
    said
}

/// Act on one message from the page. GMCP goes only to a game that has it on.
pub fn from_page(text: &str, gmcp_on: bool, server: &mut impl Write) -> io::Result<()> {
    let mut chars = text.chars();
    match chars.next() {
        Some('L') => {
            // One line: no control characters, so it cannot become several commands.
            // The game takes ASCII only; Latin-1 is passed on as the bytes it came from.
            let mut line: Vec<u8> = chars
                .filter(|c| !c.is_control())
                .take(LINE_MAX)
                .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
                .collect();
            line.push(b'\n');
            server.write_all(&telnet::encode_input(&line))
        }
        Some('G') if gmcp_on => server.write_all(&telnet::encode_gmcp(chars.as_str().as_bytes())),
        _ => Ok(()),
    }
}
