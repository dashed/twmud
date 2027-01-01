//! Pure login, password-hash, takeover, load, and rename decisions owned by `game::session`.
//!
//! Kept in `rules` so Lean can prove them for slices of any length without bounds.

pub mod ownership;

/// What counts of a hash: `chpwd` keeps no more than so many letters.
pub const COUNTED: usize = 10;

/// How many wrong passwords end a login attempt.
pub const TRIES: u8 = 3;

/// Whether a single byte belongs to the `crypt(3)` alphabet (`.`, `/`, `0-9`, `A-Z`, `a-z`).
#[allow(clippy::manual_range_contains)]
pub fn is_hash_byte(byte: u8) -> bool {
    (b'.' <= byte && byte <= b'9')
        || (b'A' <= byte && byte <= b'Z')
        || (b'a' <= byte && byte <= b'z')
}

/// Whether `crypt` can have made this from a password and a salt of two letters.
pub fn is_hash(bytes: &[u8]) -> bool {
    let mut at = 0;
    while at < bytes.len() {
        if !is_hash_byte(bytes[at]) {
            return false;
        }
        at += 1;
    }
    bytes.len() >= COUNTED
}

/// Whether two hashes are of the same password. Of something that is no hash, nothing is.
pub fn same_password(kept: &[u8], made: &[u8]) -> bool {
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
pub fn name_is_enough(passwords: bool, has_password: bool, in_use: bool) -> bool {
    !passwords && (has_password || !in_use)
}

/// How many wrong passwords there were with one more, or nothing if that ends it.
pub fn one_more_wrong(before: u8) -> Option<u8> {
    if before >= TRIES - 1 {
        None
    } else {
        Some(before + 1)
    }
}

/// Of the connections that use a name, the newest first, how many end when somebody takes it over.
/// `plays` says which of them plays the character: that one is the last. After it there can only be
/// some who are asked for the password of a name that is in use.
pub fn how_many_end(plays: &[bool]) -> usize {
    let mut at = 0;
    while at < plays.len() {
        if plays[at] {
            return at + 1;
        }
        at += 1;
    }
    plays.len()
}

/// Why a character cannot come into the world without its player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadRefusal {
    IsInTheWorld,
    IsAtTheMenu,
}

/// Whether a god may load a character into the world without its player.
/// Refuses whenever the body is already in the world (played or adrift) or at the menu.
pub fn may_load(in_world: bool, at_menu: bool) -> Result<(), LoadRefusal> {
    if in_world {
        return Err(LoadRefusal::IsInTheWorld);
    }
    if at_menu {
        return Err(LoadRefusal::IsAtTheMenu);
    }
    Ok(())
}

/// Whether a rename to a proposed name is allowed with respect to active sessions and adrift seats.
/// A change of capitalisation alone (`same == true`) never collides with another character.
pub fn may_rename(same: bool, in_use: bool, adrift: bool) -> bool {
    same || (!in_use && !adrift)
}
