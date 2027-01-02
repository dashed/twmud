//! Refresh and late operations on one admitted game.

use crate::spock_test;
use conformance::spock::{agrees, differs};

#[test]
fn a_turn_accepts_its_commands_in_order() {
    spock_test("spec/stream.spock")
        .driver("stream-driver", env!("CARGO_BIN_EXE_stream-driver"))
        .gives(&[
            agrees("game_stream"),
            differs("late_close", "Stream::detach", &["writer"]),
            differs("late_command", "Stream::claim", &["accepted", "seen"]),
            differs("skips_first", "Stream::claim", &["accepted", "seen"]),
        ]);
}
