//! A program from `drive/`, built with [`crate::compile::driver`], that reads a command from each
//! line and answers with one line.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub struct Program {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Program {
    pub fn new(program: &Path) -> Program {
        let mut child = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()) // the server's log
            .spawn()
            .unwrap_or_else(|e| panic!("{}: {e}", program.display()));
        Program {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }

    pub fn ask(&mut self, command: &str) -> String {
        writeln!(self.input, "{command}").unwrap();
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 {
            let status = self.child.wait().unwrap();
            panic!("{command:?}: the program ended with {status}");
        }
        assert_eq!(line.pop(), Some('\n'), "{command:?}: half a line");
        line
    }

    /// A command that has nothing to say but that it is done.
    pub fn tell(&mut self, command: &str) {
        assert_eq!(self.ask(command), "done", "{command:?}");
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The words of an answer, as numbers.
pub fn numbers(text: &str) -> Vec<i64> {
    let number = |word: &str| {
        word.parse()
            .unwrap_or_else(|e| panic!("{word:?} in {text:?}: {e}"))
    };
    text.split_whitespace().map(number).collect()
}
