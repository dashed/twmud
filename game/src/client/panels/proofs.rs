use super::letter;

/// For each Latin-1 byte the encoding is the same as add_string in gmcp.c.
/// An encoded byte neither ends a subnegotiation nor the quoted string.
#[kani::proof]
#[kani::unwind(8)]
fn every_letter_has_one_bounded_spelling() {
    let c: u8 = kani::any();
    let mut out = String::with_capacity(6);
    letter(&mut out, c);
    let bytes = out.as_bytes();
    assert!((1..=6).contains(&bytes.len()));
    let i: usize = kani::any();
    kani::assume(i < bytes.len());
    assert!(bytes[i] >= 32 && bytes[i] != 127 && bytes[i] != 255);
    let digit = |n: u8| if n < 10 { n + b'0' } else { n - 10 + b'a' };
    match c {
        0..=31 | 127 => {
            assert!(bytes == [92, 117, 48, 48, digit(c / 16), digit(c % 16)]);
        }
        34 | 92 => assert!(bytes == [92, c]),
        128.. => assert!(bytes == [192 + c / 64, 128 + c % 64]),
        _ => assert!(bytes == [c]),
    }
    kani::cover!(c == 255, "Latin-1 y with diaeresis");
    kani::cover!(c == 34, "a quote");
    kani::cover!(c == 10, "a line break");
    kani::cover!(c == 127, "delete");
    kani::cover!(c == 65, "a plain letter");
}

/// The whole notice goes after the unfinished part, or after a fresh
/// room when the first message was taken in full. A prompt must wait.
#[kani::proof]
#[kani::unwind(8)]
fn a_death_cannot_cut_a_panel_in_two() {
    // One concrete cut for each possible prefix. This keeps the lengths
    // of the two remaining slices known while checking their contents.
    for taken in 0..=6 {
        after(taken);
    }
}

fn after(taken: usize) {
    use super::{Client, Death, Message, Panel, Terminal};
    let mut terminal = Terminal::default();
    let mut client = Client::greeted();
    assert_eq!(client.took(3), 0);
    let data = client.hears_from_terminal(&mut terminal, vec![255, 253, 201]);
    assert!(data.is_empty() && terminal.enabled() && !client.is_behind());
    let panel = |n: u8| Message {
        kind: Panel::Room,
        bytes: vec![255, 250, 201, n, 255, 240],
    };
    let first = panel(65);
    let bytes = first.bytes.clone();
    client.update(&mut terminal, first);
    assert!(taken <= bytes.len());
    assert_eq!(client.took(taken), 0);
    let death = Death {
        here: panel(66),
        notice: vec![255, 250, 201, 67, 255, 240],
    };
    client.died(&mut terminal, death);
    client.show(b">");
    let queue = client.unread();
    let split = queue.len() - 6;
    if taken < bytes.len() {
        assert!(queue[..split] == bytes[taken..]);
    } else {
        assert!(queue[..split] == [255, 250, 201, 66, 255, 240]);
    }
    assert!(queue[split..] == [255, 250, 201, 67, 255, 240]);
    if taken == bytes.len() {
        // The socket took exactly the updated room. The death notice
        // belongs to this game, even if a rewind happens just then.
        let mut line = crate::client::PartialWrite::default();
        let mut host = Client::default();
        assert_eq!(line.offer(&host, queue, |_| Ok(split)).unwrap(), split);
        assert_eq!(client.took(split), 0);
        assert!(line.hand_over(&client, &mut host));
        assert!(!host.is_behind());
        assert!(client.unread() == [255, 250, 201, 67, 255, 240]);
    }
    let rest = client.unread().len();
    assert_eq!(client.took(rest), 0);
    client.show(b">");
    assert_eq!(client.took(1), 1);

    // If the first panel blocked the new room, the next update must
    // still send that room. Only a queued panel counts as sent.
    client.update(&mut terminal, panel(66));
    if taken < bytes.len() {
        assert!(client.unread() == [255, 250, 201, 66, 255, 240]);
        assert_eq!(client.took(6), 0);
    }
    assert!(!client.is_behind());
    client.update(&mut terminal, panel(66));
    assert!(!client.is_behind());
    kani::cover!(taken == 0, "still at the beginning");
    kani::cover!(taken == 3, "the client is inside the first panel");
    kani::cover!(taken == bytes.len(), "a fresh room before the death");
}
