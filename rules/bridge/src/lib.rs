//! The only way from the C++ server into `rules`: numbers in, a number out. No character comes
//! here, no pointer, and nothing to keep or to free. The other side is `src/rules.h`, which
//! compat/0078 adds. When the C++ server goes, so does this.
//!
//! It takes the numbers of the server, some of which mean nothing to a rule, and refuses what no
//! server has. It cannot unwind into the C++: the server's library is compiled to abort on a
//! panic, and an `extern "C"` function aborts by itself when it is not.

use std::ffi::c_int;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use rules::position::{Condition, Position};

/// The answer to numbers that no character has. The server stops, and does not try anything else.
pub const REFUSED: c_int = -1;

/// Each position at its number in `src/structs.h`.
const POSITIONS: [Position; 10] = [
    Position::Dead,
    Position::MortallyWounded,
    Position::Incapacitated,
    Position::Stunned,
    Position::Sleeping,
    Position::Resting,
    Position::Sitting,
    Position::Fighting,
    Position::Standing,
    Position::Mounted,
];

/// Where [`RULES_POSITION_ANSWERS`] counts those who stayed as they were.
pub const KEPT: usize = POSITIONS.len();

/// How often the rule answered here: by the number of the position that it put a character in,
/// and at [`KEPT`]. The tests read it in the memory of a running server. It is counted on this
/// side because a server without this rule then has no count, whatever it says of itself.
#[unsafe(no_mangle)]
pub static RULES_POSITION_ANSWERS: [AtomicU64; KEPT + 1] = [const { AtomicU64::new(0) }; KEPT + 1];

/// The position that a character comes to, for `update_pos` in `src/fight.c`. `paralysed` and
/// `mounted` are 1 or 0.
#[unsafe(no_mangle)]
pub extern "C" fn rules_position(
    position: c_int,
    hit_points: c_int,
    paralysed: c_int,
    mounted: c_int,
) -> c_int {
    let (Ok(number), Some(paralysed), Some(mounted)) =
        (usize::try_from(position), flag(paralysed), flag(mounted))
    else {
        return REFUSED;
    };
    // Three monsters of the world have position 10, which is none (9518, 9522 and 9525). To the
    // server every such number is above stunned, and it stays while they have hit points. So it
    // is here, with the highest position in its place.
    let from = POSITIONS.get(number).copied().unwrap_or(Position::Mounted);
    let to = from.updated(Condition {
        hit_points,
        paralysed,
        mounted,
    });
    let kept = to == from;
    let to = to as usize;
    RULES_POSITION_ANSWERS[if kept { KEPT } else { to }].fetch_add(1, Relaxed);
    if kept { position } else { to as c_int }
}

/// The server's own flags are 0 or some other number, and its side makes that 0 or 1.
fn flag(number: c_int) -> Option<bool> {
    match number {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}
