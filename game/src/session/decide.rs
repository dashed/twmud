//! What the login decides about who comes in, each as a function of values and nothing else. The
//! proofs are for every input up to the lengths that they name.

use crate::calendar::UnixTime;

/// `TimeCheck` on a weekday from nine through five. The message says eight.
/// If local time is unavailable, the scheduled door stays shut for mortals.
pub(super) fn closed_at(
    lawful: bool,
    trust: i32,
    clock: impl FnOnce() -> (UnixTime, Option<(u8, u8)>),
) -> Option<UnixTime> {
    if !lawful || trust != 0 {
        return None;
    }
    let (at, hour) = clock();
    match hour {
        Some((1..=5, 9..=17)) | None => Some(at),
        _ => None,
    }
}

pub(super) use rules::session::{COUNTED, how_many_end, is_hash, one_more_wrong, same_password};

#[cfg(kani)]
mod proofs {
    use super::*;
    use rules::session::name_is_enough;

    #[kani::proof]
    fn only_a_mortal_has_to_wait_for_evening() {
        let (lawful, trust, at) = (kani::any(), kani::any(), UnixTime(kani::any()));
        let hour: Option<(u8, u8)> = kani::any();
        let mut consulted = false;
        let when = closed_at(lawful, trust, || {
            consulted = true;
            (at, hour)
        });
        let working = hour.is_none_or(|(day, h)| day > 0 && day < 6 && h > 8 && h < 18);
        assert_eq!(consulted, lawful && trust == 0);
        assert_eq!(when, (consulted && working).then_some(at));
        kani::cover!(consulted && hour == Some((1, 8)) && when.is_none(), "eight");
        kani::cover!(when.is_some() && hour == Some((5, 17)), "last hour");
        kani::cover!(lawful && trust > 0 && working && !consulted, "a god");
    }

    /// Longer than what the C library gives for two letters of salt.
    const LONGEST: usize = 14;

    fn some_of(bytes: &[u8; LONGEST]) -> &[u8] {
        let length: usize = kani::any();
        kani::assume(length <= LONGEST);
        &bytes[..length]
    }

    /// The first letters are the same, all are of the alphabet, and there are enough: that is all
    /// that opens a character, and it always does.
    #[kani::proof]
    #[kani::unwind(16)]
    fn a_password_is_right_only_for_its_own_hash() {
        let (kept, made): ([u8; LONGEST], [u8; LONGEST]) = (kani::any(), kani::any());
        let (kept, made) = (some_of(&kept), some_of(&made));
        let right = same_password(kept, made);
        if right {
            assert!(kept.len() >= COUNTED && made.len() >= COUNTED);
            let at: usize = kani::any();
            kani::assume(at < COUNTED);
            assert!(kept[at] == made[at]);
            assert!(kept[at] != b'$' && kept[at] != b'*' && kept[at] != 0);
        } else if is_hash(kept) && is_hash(made) {
            assert!(kept[..COUNTED] != made[..COUNTED]);
        }
        kani::cover!(
            right && kept.len() == COUNTED,
            "ten letters, as chpwd keeps"
        );
        kani::cover!(right && kept.len() == 13, "all letters");
        kani::cover!(
            !right && kept.is_empty() && made.is_empty(),
            "nothing and nothing"
        );
        kani::cover!(!right && is_hash(kept) && is_hash(made), "another password");
    }

    /// Enough letters and digits, points and strokes, and nothing else at any place.
    #[kani::proof]
    #[kani::unwind(16)]
    fn only_what_crypt_can_make_is_a_hash() {
        let bytes: [u8; LONGEST] = kani::any();
        let bytes = some_of(&bytes);
        let is_one = is_hash(bytes);
        let mut other = false;
        for byte in bytes {
            other |= !(byte.is_ascii_alphanumeric() || *byte == b'.' || *byte == b'/');
        }
        assert!(is_one == (bytes.len() >= COUNTED && !other));
        kani::cover!(is_one && bytes.len() == COUNTED, "just enough");
        kani::cover!(
            !is_one && bytes.len() == 13 && bytes[12] == b'$',
            "the last"
        );
        kani::cover!(!is_one && !other && bytes.len() + 1 == COUNTED, "cut off");
    }

    /// If the letters alone were compared, two that are cut off would be the same.
    #[kani::proof]
    #[kani::unwind(16)]
    #[kani::should_panic]
    fn comparing_what_there_is_is_noticed() {
        let (kept, made): ([u8; LONGEST], [u8; LONGEST]) = (kani::any(), kani::any());
        let (kept, made) = (some_of(&kept), some_of(&made));
        let short = kept.len().min(COUNTED);
        let right = made.len() >= short && kept[..short] == made[..short];
        kani::cover!(right, "the same");
        assert!(right == same_password(kept, made));
    }

    #[kani::proof]
    fn a_name_is_enough_only_without_passwords() {
        let (passwords, has_password, in_use) = (kani::any(), kani::any(), kani::any());
        let enough = name_is_enough(passwords, has_password, in_use);
        assert!(!(enough && passwords));
        assert!(!(enough && in_use && !has_password));
        assert!(enough || passwords || (in_use && !has_password));
        kani::cover!(enough && in_use, "takes over");
        kani::cover!(enough && !has_password, "nobody has a password for it");
        kani::cover!(!enough && !passwords, "still being made");
    }

    /// Whoever begins with none has three, whatever happens in between.
    #[kani::proof]
    #[kani::unwind(5)]
    fn the_third_wrong_password_ends_it() {
        let mut wrong = Some(0);
        let mut typed = 0;
        while let Some(before) = wrong {
            wrong = one_more_wrong(before);
            typed += 1;
        }
        assert!(typed == 3);
        let any: u8 = kani::any();
        assert!(one_more_wrong(any).is_none_or(|now| now == any + 1 && now < 3));
        kani::cover!(one_more_wrong(any).is_none(), "the last");
        kani::cover!(one_more_wrong(any).is_some(), "not the last");
    }

    /// Whoever plays the character is among those that end, and nobody older is.
    #[kani::proof]
    #[kani::unwind(8)]
    fn whoever_plays_ends_and_is_the_last_who_does() {
        let plays: [bool; 6] = kani::any();
        let length: usize = kani::any();
        kani::assume(length <= plays.len());
        let ends = how_many_end(&plays[..length]);
        assert!(ends <= length);
        let at: usize = kani::any();
        kani::assume(at < length);
        if at < ends {
            assert!(!plays[at] || at + 1 == ends);
        } else {
            assert!(plays[ends - 1]);
        }
        kani::cover!(ends == length && plays[at], "the oldest plays");
        kani::cover!(at >= ends, "one stays");
    }
}
