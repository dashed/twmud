//! A program from `drive/`, built with [`crate::compile::driver`], that reads a command from each
//! line and answers with one line, or with some and an empty one.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub struct Program {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    /// The line it answered with last. One that has to end says why in it.
    last: String,
}

impl Program {
    pub fn new(program: &Path) -> Program {
        Program::start(&mut Command::new(program))
    }

    /// One that wants arguments.
    pub fn start(command: &mut Command) -> Program {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()) // the server's log
            .spawn()
            .unwrap_or_else(|e| panic!("{command:?}: {e}"));
        Program {
            input: child.stdin.take().unwrap(),
            output: BufReader::new(child.stdout.take().unwrap()),
            last: String::new(),
            child,
        }
    }

    pub fn ask(&mut self, command: &str) -> String {
        writeln!(self.input, "{command}").unwrap();
        self.line(command)
    }

    /// The lines of an answer that ends with an empty line.
    pub fn lines(&mut self, command: &str) -> Vec<String> {
        writeln!(self.input, "{command}").unwrap();
        let line = || Some(self.line(command)).filter(|line| !line.is_empty());
        std::iter::from_fn(line).collect()
    }

    fn line(&mut self, command: &str) -> String {
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 {
            let status = self.child.wait().unwrap();
            let last = &self.last;
            panic!("{command:?}: the program ended with {status} after it said {last:?}");
        }
        assert_eq!(line.pop(), Some('\n'), "{command:?}: half a line");
        self.last.clone_from(&line);
        line
    }

    /// A command that has nothing to say but that it is done.
    pub fn tell(&mut self, command: &str) {
        assert_eq!(self.ask(command), "done", "{command:?}");
    }

    /// Many of these, without a wait after each, but no more at once than fit into a pipe.
    pub fn tell_all(&mut self, commands: &[String]) {
        const PIPE: usize = 60_000;
        let mut left = commands;
        while !left.is_empty() {
            let mut text = String::new();
            let fits = |command: &&String| {
                let fits = text.len() + command.len() < PIPE;
                if fits {
                    text.extend([command.as_str(), "\n"]);
                }
                fits
            };
            let (now, later) = left.split_at(left.iter().take_while(fits).count());
            assert!(!now.is_empty(), "{} bytes", later[0].len());
            self.input.write_all(text.as_bytes()).unwrap();
            for command in now {
                assert_eq!(self.line(command), "done", "{command:?}");
            }
            left = later;
        }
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
