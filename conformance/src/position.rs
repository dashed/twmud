//! A character in the C++ server whose position `update_pos` in fight.c decides, through
//! `drive/position.c`, and the positions by the names that structs.h gives them. Which rule
//! `update_pos` asks depends on the build that the program is linked with.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};

use rules::position::{Condition, Position};

/// Every position, with its name in structs.h.
pub const POSITIONS: [(Position, &str); 10] = [
    (Position::Dead, "POSITION_DEAD"),
    (Position::MortallyWounded, "POSITION_MORTALLYW"),
    (Position::Incapacitated, "POSITION_INCAP"),
    (Position::Stunned, "POSITION_STUNNED"),
    (Position::Sleeping, "POSITION_SLEEPING"),
    (Position::Resting, "POSITION_RESTING"),
    (Position::Sitting, "POSITION_SITTING"),
    (Position::Fighting, "POSITION_FIGHTING"),
    (Position::Standing, "POSITION_STANDING"),
    (Position::Mounted, "POSITION_MOUNTED"),
];

/// One character in the C++ server.
pub struct Character {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Character {
    /// `program` is `drive/position.c`, built.
    pub fn new(program: &Path) -> Character {
        let mut server = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Character {
            input: server.stdin.take().unwrap(),
            output: BufReader::new(server.stdout.take().unwrap()),
            server,
        }
    }

    /// Put the character in this condition, and in a position or else the one that they are
    /// in, and call `update_pos`. The condition must stay; the position is returned.
    pub fn update(&mut self, position: Option<Position>, condition: Condition) -> Position {
        let name = position.map_or("-", |position| {
            let (_, name) = POSITIONS.iter().find(|(p, _)| *p == position).unwrap();
            name
        });
        let after = self.ask(name, condition).expect("the server ended");
        let known = POSITIONS.iter().find(|(_, n)| *n == after);
        known.unwrap_or_else(|| panic!("no position: {after}")).0
    }

    /// The same for any position, by its name, or by its number if it has none, and so is the
    /// answer. Err is how the program ended without one.
    pub fn ask(&mut self, position: &str, condition: Condition) -> Result<String, ExitStatus> {
        let Condition {
            hit_points,
            paralysed,
            mounted,
        } = condition;
        let rest = format!("{hit_points} {} {}", paralysed as u8, mounted as u8);
        writeln!(self.input, "{position} {rest}").unwrap();
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 {
            return Err(self.server.wait().unwrap());
        }
        let (position, after) = line.trim_end().split_once(' ').expect("an answer");
        assert_eq!(after, rest, "update_pos changed the condition");
        Ok(position.to_owned())
    }
}

impl Drop for Character {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}
