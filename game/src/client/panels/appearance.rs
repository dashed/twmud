//! Char.Appearance is one replaceable snapshot. Only the two displays
//! that the player can read supply its contents. No inventory traversal,
//! item numbers, spell strengths, timers or other bodies.
use std::fmt::Write;

use super::letter;
use crate::telling::Connections;
use crate::world::live::CharacterId;
use crate::{looking, oneself};

// A single line of at most 48 Latin-1 bytes takes at most 101 bytes with
// quotes and an ellipsis. Even 19 equipped items fit. Leave room for one final label,
// closing punctuation and the GMCP frame in a 4096 byte message.
const LABEL: usize = 48;
const LAST_LABEL: usize = 3850;

fn label(out: &mut String, text: &[u8]) {
    out.push('"');
    let mut name = text.iter().copied().take_while(|&b| b != 0);
    for b in name.by_ref().take(LABEL) {
        letter(out, if b < 32 || b == 127 { b' ' } else { b });
    }
    if name.next().is_some() {
        out.push_str("...");
    }
    out.push('"');
}

fn names(out: &mut String, words: impl Iterator<Item = impl AsRef<str>>) -> bool {
    for (i, word) in words.enumerate() {
        if out.len() > LAST_LABEL {
            return false;
        }
        if i != 0 {
            out.push(',');
        }
        label(out, word.as_ref().as_bytes());
    }
    true
}

pub(super) fn describe(view: &impl Connections, who: CharacterId) -> Option<String> {
    let mut out = String::from(r#"{"equipment":"#);
    if let Some(worn) = looking::outfit(view, who) {
        out.push('{');
        for (i, (slot, name)) in worn.enumerate() {
            if i != 0 {
                out.push(',');
            }
            let _ = write!(out, r#""{}":"#, slot.number());
            match name {
                Some(name) => label(&mut out, name),
                None => out.push_str("null"),
            }
        }
        out.push('}');
    } else {
        out.push_str("null");
    }
    let summary = oneself::affecting(view, who)?;
    out.push_str(r#","states":["#);
    let all = names(&mut out, summary.words.split_ascii_whitespace());
    out.push_str(r#"],"effects":["#);
    let more = !all || !names(&mut out, summary.names());
    let _ = write!(out, r#"],"more":{more}}}"#);
    Some(out)
}
