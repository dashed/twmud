//! What the login decides about who comes in, each as a function of values and nothing else. The
//! proofs are for every input up to the lengths that they name.

/// What counts of a hash: `chpwd` keeps no more than so many letters.
pub(super) const COUNTED: usize = 10;

/// How many wrong passwords end it.
const TRIES: u8 = 3;

/// Whether `crypt` can have made this from a password and a salt of two letters.
pub(super) fn is_hash(bytes: &[u8]) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        let letter = matches!(bytes[at], b'.'..=b'9' | b'A'..=b'Z' | b'a'..=b'z');
        if !letter {
            return false;
        }
        at += 1;
    }
    bytes.len() >= COUNTED
}

/// Whether two hashes are of the same password. Of something that is no hash, nothing is.
pub(super) fn same_password(kept: &[u8], made: &[u8]) -> bool {
    if !is_hash(kept) || !is_hash(made) {
        return false;
    }
    let mut at = 0;
    while at < COUNTED {
        if kept[at] != made[at] {
            return false;
        }
        at += 1;
    }
    true
}

/// Whether whoever types the name of a character may play it, without any password. Only with
/// `--no-passwords`. If another connection is using the name, and the character has no password at
/// all, there is still nobody who could take it from them.
pub(super) fn name_is_enough(passwords: bool, has_password: bool, in_use: bool) -> bool {
    !passwords && (has_password || !in_use)
}

/// How many wrong passwords there were with one more, or nothing if that ends it.
pub(super) fn one_more_wrong(before: u8) -> Option<u8> {
    if before >= TRIES - 1 {
        None
    } else {
        Some(before + 1)
    }
}

/// Of the connections that use a name, the newest first, how many end when somebody takes it over.
/// `plays` says which of them plays the character: that one is the last. After it there can only be
/// some who are asked for the password of a name that is in use.
pub(super) fn how_many_end(plays: &[bool]) -> usize {
    let mut at = 0;
    while at < plays.len() {
        if plays[at] {
            return at + 1;
        }
        at += 1;
    }
    plays.len()
}

#[cfg(kani)]
mod proofs {
    use super::*;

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
