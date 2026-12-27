//! The game's clock without the rest of the game: the C++ server's, through `drive/calendar.c`.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use game::random::Random;

pub mod rust;

/// When the game's year 0 began, in Unix time: `beginning_of_time` in db.c.
pub const EPOCH: i64 = 650_336_715;
/// Seconds in a game hour.
pub const HOUR: i64 = 75;

/// Hour, day, month and year, as numbers from 0 on.
pub type When = [i64; 4];

/// Something that the clock asked of the rest of the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// What the game's clock showed then. Nobody else sees a random number being drawn, so there
    /// it is left out.
    pub shown: Option<When>,
    /// The function of the C++ server that weather.c calls for it.
    pub what: String,
    pub with: String,
}

impl Note {
    /// If a program of a monster may run here: which one, as `player 1` or `monster 2`, and the
    /// hour that it is given. The game asks this for players too, who have no programs.
    pub fn program(&self) -> Option<(String, i64)> {
        let kind = match self.what.as_str() {
            "mprog_weather_trigger" => 1,
            "mprog_weather_trigger2" => 2,
            _ => return None,
        };
        let (who, hour) = self.with.split_once(' ').unwrap();
        Some((format!("{who} {kind}"), hour.parse().unwrap()))
    }
}

/// How things stand between two hours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub unix: i64,
    pub date: When,
    /// The stage of the moon, and the sunlight.
    pub sky: [i64; 2],
    /// Both as a server has them that starts now.
    pub at_a_start: (When, [i64; 2]),
    /// How many pulses of its first hour are over then.
    pub pulse_at_a_start: i64,
    /// Pressure, change and sky.
    pub weather: [i64; 3],
    /// The disaster ordered, how many there were, the pirates ordered, whether they are here, and
    /// how many ships there were.
    pub town: [i64; 5],
    pub casino: i64,
    pub way_to_the_ship: bool,
    /// How many random numbers were drawn since the last answer.
    pub drawn: i64,
    /// What `time` tells a player.
    pub time: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub notes: Vec<Note>,
    pub state: State,
}

/// A game's clock, and what the world around it can do to it.
pub trait Clock {
    /// A server starts at this time. The seed is for the generator.
    fn start(&mut self, unix: i64, seed: u64) -> State;
    /// The same, but the numbers are those that a real server has which starts then.
    fn serve(&mut self, unix: i64) -> State;
    /// A game hour passes, and its first random numbers are these.
    fn hour(&mut self, first: &[i64]) -> Answer;
    fn order_disaster(&mut self, number: i32);
    fn order_pirates(&mut self, number: i32);
    /// From 0 to 3: cloudless, cloudy, raining, lightning.
    fn set_sky(&mut self, number: i32);
    /// Whether the world has the rooms that pirates need.
    fn set_pier(&mut self, there: bool);
}

/// What the rest of the game draws between the hours, from the same generators.
impl Random for Cpp {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        numbers::<1>(&self.tell(&format!("number {from} {to}"))[0])[0] as i32
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        numbers::<1>(&self.tell(&format!("range {from} {to}"))[0])[0] as i32
    }
}

/// The clock of the C++ server.
pub struct Cpp {
    server: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    /// What the player outdoors was told in the last hour, from the first `\n\r` to the last.
    pub told: String,
}

impl Cpp {
    /// `program` is `drive/calendar.c`, built.
    pub fn new(program: &Path) -> Cpp {
        let mut server = Command::new(program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()) // the server's log
            .spawn()
            .unwrap();
        Cpp {
            input: server.stdin.take().unwrap(),
            output: BufReader::new(server.stdout.take().unwrap()),
            server,
            told: String::new(),
        }
    }

    /// Both rooms are there, but the world has no pirate to make.
    pub fn without_a_crew(&mut self) {
        self.tell("pier 2");
    }

    /// The next hour at a pier that already has an exit to the east.
    pub fn with_an_old_exit(&mut self) -> Answer {
        self.answer("old-way")
    }

    /// Send a command, and return the notes and the parts of the last line.
    fn ask(&mut self, command: &str) -> (Vec<Note>, Vec<String>) {
        writeln!(self.input, "{command}").unwrap();
        let mut notes = Vec::new();
        loop {
            let mut line = String::new();
            if self.output.read_line(&mut line).unwrap() == 0 {
                let status = self.server.wait().unwrap();
                panic!("{command:?}: the program ended with {status}, after {notes:#?}");
            }
            let mut parts = line.trim_end_matches('\n').split('\t').map(str::to_owned);
            let first = parts.next().unwrap();
            if first == "=" {
                return (notes, parts.collect());
            }
            let [what, with] = [(); 2].map(|()| parts.next().expect("a note"));
            assert_eq!(parts.next(), None, "{line:?}");
            let drawn = what == "number" || what == "dice";
            notes.push(Note {
                shown: (!drawn).then(|| numbers(&first)),
                what,
                with,
            });
        }
    }

    fn answer(&mut self, command: &str) -> Answer {
        let (notes, parts) = self.ask(command);
        let [
            unix,
            date,
            sky,
            date_at_a_start,
            sky_at_a_start,
            pulse_at_a_start,
            weather,
            town,
            casino,
            way,
            drawn,
            told,
            time,
        ] = &parts[..]
        else {
            panic!("not an answer: {parts:?}");
        };
        self.told.clone_from(told);
        let state = State {
            unix: numbers::<1>(unix)[0],
            date: numbers(date),
            sky: numbers(sky),
            at_a_start: (numbers(date_at_a_start), numbers(sky_at_a_start)),
            pulse_at_a_start: numbers::<1>(pulse_at_a_start)[0],
            weather: numbers(weather),
            town: numbers(town),
            casino: numbers::<1>(casino)[0],
            way_to_the_ship: way == "1",
            drawn: numbers::<1>(drawn)[0],
            time: time.clone(),
        };
        Answer { notes, state }
    }

    fn tell(&mut self, command: &str) -> Vec<String> {
        let (notes, parts) = self.ask(command);
        assert_eq!(notes, [], "{command:?}");
        parts
    }

    /// What players outdoors are told when one of them casts the spell for a `better` weather or
    /// a `worse` one.
    pub fn control_weather(&mut self, how: &str) -> String {
        self.tell(&format!("weather {how}")).remove(0)
    }

    /// How old somebody is at this time: hours, days, months and years.
    pub fn age(&mut self, birth: i64, now: i64) -> When {
        numbers(&self.tell(&format!("age {birth} {now}"))[0])
    }

    /// The same of the time that somebody has played, in the real world's hours and days. It
    /// has no months or years, and says -1.
    pub fn played(&mut self, seconds: i64) -> When {
        numbers(&self.tell(&format!("played {seconds}"))[0])
    }
}

fn numbers<const N: usize>(text: &str) -> [i64; N] {
    let numbers: Vec<i64> = text
        .split(' ')
        .map(|n| n.parse().unwrap_or_else(|e| panic!("{text:?}: {e}")))
        .collect();
    numbers
        .try_into()
        .unwrap_or_else(|_| panic!("not {N} numbers: {text:?}"))
}

impl Clock for Cpp {
    fn start(&mut self, unix: i64, seed: u64) -> State {
        let Answer { notes, state } = self.answer(&format!("start {unix} {seed}"));
        assert_eq!(notes, []);
        state
    }

    fn serve(&mut self, unix: i64) -> State {
        let Answer { notes, state } = self.answer(&format!("serve {unix}"));
        assert_eq!(notes, []);
        state
    }

    fn hour(&mut self, first: &[i64]) -> Answer {
        let first: Vec<String> = first.iter().map(i64::to_string).collect();
        self.answer(&format!("hour {}", first.join(" ")))
    }

    fn order_disaster(&mut self, number: i32) {
        self.tell(&format!("disaster {number}"));
    }

    fn order_pirates(&mut self, number: i32) {
        self.tell(&format!("pirates {number}"));
    }

    fn set_sky(&mut self, number: i32) {
        self.tell(&format!("sky {number}"));
    }

    fn set_pier(&mut self, there: bool) {
        self.tell(&format!("pier {}", there as u8));
    }
}

impl Drop for Cpp {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

/// The Unix time at which this hour of the calendar begins.
pub fn at_hour(hours: i64) -> i64 {
    EPOCH + hours * HOUR
}

/// The hour of the calendar at this Unix time, from its beginning on.
pub fn hour_of(unix: i64) -> i64 {
    (unix - EPOCH) / HOUR
}
