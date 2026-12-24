//! `src/bounded.h`, with which the whole server writes a text into an array.

use super::*;

/// For each two lengths around the 8 bytes of the array: what has room is there, and nothing behind it
/// is touched. Through a pointer, all is there. What is written from itself is what it says: the C
/// library may empty the array before it reads what was there.
#[test]
fn a_text_ends_where_its_array_ends() {
    let mut server = Server::new(program());
    for first in 0..=17 {
        for second in 0..=17 {
            let (first, second) = (
                &"abcdefghijklmnopq"[..first],
                &"ABCDEFGHIJKLMNOPQ"[..second],
            );
            let both = format!("{first}{second}");
            let length = both.len().to_string();
            let cut = |text: &str| text[..text.len().min(7)].to_owned();
            let there = cut(&both);
            let third = &there[if there.len() < 2 { 0 } else { 2 }..];
            let expected = [
                cut(first),
                cut(&both),
                cut(&both),
                both.len().min(7).to_string(),
                "behind".into(),
                first.into(),
                both.clone(),
                both,
                length,
                third.into(),
                cut(&there.repeat(2)),
                cut(&format!("({there})")),
                cut(&format!("{third}{there}")),
                "behind".into(),
            ];
            assert_eq!(server.fits(first, second), expected);
        }
    }
}
