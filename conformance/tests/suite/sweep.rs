//! Every command in the game's table with long arguments, against the sanitizer build.
//!
//! The commands copy what a player types into fixed buffers of many sizes, often together
//! with the player's name. A line has at most 254 characters, so the longest ones sit just
//! below the common 256, where a few more characters are too many.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Mutex;
use std::time::Duration;

use crate::side_by_side;
use conformance::asked::Asked;
use conformance::compile::Build;
use conformance::inventory::{self, COMMAND, Coverage};
use conformance::playable::{PASSWORD, character, named};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;
use game::world::flags::RoomFlags;

/// The longest and the shortest name that the server accepts (_parse_name in interpreter.c).
const LONG_NAME: &str = "propsweepswepper";
const SHORT_NAME: &str = "z";
/// Characters in the whole line. The server cuts it at the last of these (MAX_LINE_LENGTH in
/// comm.c, since compat/0019).
const LENGTHS: [usize; 5] = [100, 120, 240, 247, 254];

const WORKERS: usize = 5;

/// Files with undefined behaviour that does no harm with our compiler: both shift negative
/// numbers to the left, in the chance of a monster's kick and in a hash.
pub const KNOWN_UNDEFINED: [&str; 2] = ["englogic.c", "sstring.c"];

/// They turn the character into something that cannot talk, so each line needs a new server:
/// only the longest line, in the ordinary room.
const CHANGING: [&str; 2] = ["cocoon", "melt"];

/// Left out: they end the session or the server.
const LEFT_OUT: [&str; 2] = ["quit", "shutdown"];

/// A room without its exits, so that no command walks out of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Setting {
    Room,
    Shop,
    Fight,
    /// The commands that need a god, in the ordinary room.
    God,
}

impl Setting {
    fn room(self) -> i32 {
        match self {
            Setting::Room | Setting::God => QUIET_ROOM,
            Setting::Shop => 3010, // Old Tower General Store
            Setting::Fight => ARENA,
        }
    }

    /// Someone for a command to act on.
    fn person(self, name: &'static str) -> &'static str {
        match self {
            Setting::Room | Setting::Shop => name,
            Setting::Fight => "dummy",
            Setting::God => "nobody",
        }
    }
}

pub const QUIET_ROOM: i32 = 531;
pub const ARENA: i32 = 532;
/// The only monster in the arena.
pub const DUMMY: i32 = 545;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Shape {
    OneWord,
    AfterItem,
    AfterPerson,
    Second,
}

const SHAPES: [Shape; 4] = [
    Shape::OneWord,
    Shape::AfterItem,
    Shape::AfterPerson,
    Shape::Second,
];

/// A line of `len` characters.
fn line(command: &str, shape: Shape, len: usize, person: &str) -> String {
    let mut line = match shape {
        Shape::OneWord => format!("{command} "),
        Shape::AfterItem => format!("{command} thing "),
        Shape::AfterPerson => format!("{command} {person} "),
        Shape::Second => format!("{command} 2."),
    };
    line += &"a".repeat(len - line.len());
    line
}

impl Entry {
    /// What a failure says something about: the function, or for the commands that only
    /// special code in a room or a monster answers, the command.
    fn code(&self) -> &str {
        if self.function == "do_not_here" {
            &self.name
        } else {
            &self.function
        }
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    function: String,
    pub god: bool,
}

/// The server's commands, from the list that `inventory` keeps equal to its table.
pub fn commands() -> Vec<Entry> {
    inventory::list()
        .into_iter()
        .filter(|row| row.kind == COMMAND && row.coverage != Coverage::Retired)
        .map(|row| Entry {
            function: row.handler().to_owned(),
            god: row.privilege().is_some(),
            name: row.name,
        })
        .collect()
}

/// Change the record of `number` in a world file, in the server's own copy.
pub fn edit(world: &World, file: &str, number: i32, change: impl Fn(&str) -> String) {
    edit_records(world, file, &[number], change);
}

/// Several changes in order, reading and writing the world file once.
fn edit_records(world: &World, file: &str, numbers: &[i32], change: impl Fn(&str) -> String) {
    edit_each(world, file, numbers.iter().map(|&number| (number, &change)));
}

/// Give each numbered record its own change. Apply them in order in memory.
pub fn edit_each<F>(world: &World, file: &str, changes: impl IntoIterator<Item = (i32, F)>)
where
    F: FnOnce(&str) -> String,
{
    let path = world.lib().join(file);
    // Latin-1, one byte to one character.
    let mut text: String = fs::read(&path)
        .unwrap()
        .iter()
        .map(|&b| b as char)
        .collect();
    for (number, change) in changes {
        let start = text.find(&format!("\n#{number}\n")).unwrap() + 1;
        let end = text[start..]
            .find("\n#")
            .map_or(text.len(), |i| start + i + 1);
        let new = change(&text[start..end]);
        text.replace_range(start..end, &new);
    }
    fs::write(&path, text.chars().map(|c| c as u8).collect::<Vec<u8>>()).unwrap();
}

/// Take all exits, `D0` to `D5`, out of a room.
fn close(room: &str) -> String {
    without_ways(room, "012345")
}

/// Take some of them out of it.
fn without_ways(room: &str, ways: &str) -> String {
    let mut out = String::new();
    let mut lines = room.lines();
    while let Some(line) = lines.next() {
        let way = line.strip_prefix('D').filter(|way| way.len() == 1);
        if way.is_some_and(|way| ways.contains(way)) {
            // A description and keywords, each up to a line ending in ~, then the target.
            for _ in 0..2 {
                while !lines.next().unwrap().ends_with('~') {}
            }
            lines.next();
        } else {
            out += line;
            out.push('\n');
        }
    }
    out
}

/// A room with these ways, each with where it leads, instead of those in the directions of `closed`.
/// They are open and have no door.
pub fn with_ways(room: &str, closed: &str, ways: &[(char, i32)]) -> String {
    let room = without_ways(room, closed);
    let new = |(way, to): &(char, i32)| format!("D{way}\n~\n~\n0 -1 {to}\n");
    let new: String = ways.iter().map(new).collect();
    let rest = room.strip_suffix("S\n").expect("a room ends with S");
    format!("{rest}{new}S\n")
}

/// A monster that lasts: many hit points, and blows that hardly hurt.
pub fn toughen(monster: &str) -> String {
    let mut lines: Vec<String> = monster.lines().map(str::to_owned).collect();
    lines[1] = "dummy~".into();
    let flags = lines.iter().position(|l| l.contains(" A ")).unwrap();
    lines[flags] = "2 0 0 A 1".into(); // stays where it is
    lines[flags + 1] = "50 20 -30 30000 1d1+0".into();
    lines.join("\n") + "\n"
}

/// A world in which nobody leaves or enters the rooms of [`Setting::room`].
pub fn quiet_world(label: &str) -> World {
    let world = World::new(label);
    // And the rooms that lead to them, so that no soldier walks in.
    let rooms = [QUIET_ROOM, ARENA, 533, 539, 540, 698, 3010, 2628];
    edit_records(&world, "tinyworld.wld", &rooms, close);
    world
}

/// These rooms are beaches. Closing the exits keeps soldiers out, but
/// leaves players with as few as one hit point exposed to lightning.
pub fn sheltered(label: &str, rooms: &[i32]) -> World {
    let world = quiet_world(label);
    edit_records(&world, "tinyworld.wld", rooms, |room| {
        with_flag(room, RoomFlags::INDOORS)
    });
    world
}

pub fn with_flag(room: &str, flag: RoomFlags) -> String {
    let mut lines: Vec<String> = room.lines().map(str::to_owned).collect();
    let at = lines
        .iter()
        .position(|l| l == "~")
        .expect("the end of the description")
        + 1;
    let mut fields: Vec<&str> = lines[at].split(' ').collect();
    let flags = format!("{}", fields[1].parse::<i64>().unwrap() | flag.0);
    fields[1] = &flags;
    lines[at] = fields.join(" ");
    lines.join("\n") + "\n"
}

/// Ask about the room they actually entered.
pub fn assert_indoors(client: &mut Client) {
    client.send("weather");
    let weather = [
        "You have no feeling about the weather at all.",
        "The sky is ",
    ];
    let reply = client.wait_for(&weather, Duration::from_secs(20));
    assert_eq!(reply.map(|(at, _)| at), Some(0), "the room is outdoors");
}

fn world(setting: Setting, name: &str) -> World {
    let world = quiet_world("sweep");
    edit(&world, "tinyworld.mob", DUMMY, toughen);

    let mut save = named(character(&mut Source::new(7, 30)), name);
    save.home = setting.room();
    save.class = 0x7ff;
    save.level = [0; 16];
    save.level[..11].fill(40);
    save.max_level = save.level;
    save.points.max_hit = 30_000;
    save.points.hit = 30_000;
    save.points.max_mana = 5_000;
    save.points.mana = 5_000;
    save.flags = 1 << 9; // PLR_ECHO: `say` shows the speaker the words, which `try_line` needs
    save.wimpy = 0;
    // Sober, or the server slurs the words `try_line` waits for; not hungry or thirsty.
    save.conditions = [0, 24, 24];
    save.talks.fill(100);
    save.aliases.clear();
    save.skills = vec![(90, 0); save.skills.len().max(200)];
    for object in &mut save.objects {
        object.name = b"thing".to_vec();
    }
    if setting == Setting::God {
        save.trust = 9;
        save.god_info = [1, -1]; // position, and every command group
    }
    fs::write(world.save_path(name), save.encode()).unwrap();
    world
}

/// Something the sanitizers or the server's end told us.
#[derive(Clone, Debug)]
struct Finding {
    setting: Setting,
    name: &'static str,
    entry: Entry,
    shape: Shape,
    len: usize,
    what: String,
}

enum Outcome {
    Fine {
        refused: Option<&'static str>,
    },
    /// The server works, but the character can no longer talk.
    Changed,
    /// The server ended, or stopped answering.
    Down(String),
}

const REFUSALS: [&str; 7] = [
    "Wanna try typing that again?",
    "You are paralyzed",
    "No way! You are fighting for your life!",
    "Lie still; you are DEAD",
    "In your dreams, or what?",
    "Maybe you should get on your feet first?",
    "Nah... You feel too relaxed",
];

struct Player<'w> {
    server: Server<'w>,
    client: Client,
    setting: Setting,
    marks: usize,
    /// How much of the log has been read.
    read: u64,
}

impl<'w> Player<'w> {
    fn new(world: &'w World, setting: Setting, name: &str) -> Player<'w> {
        let mut server = world.launch(Build::Sanitize, |command| {
            World::hurry(command, 200);
            world.watch(command, Build::Sanitize);
            command
                // Stop at the first memory error, so that it is clear which line made it.
                .env(
                    "ASAN_OPTIONS",
                    "halt_on_error=1:abort_on_error=0:exitcode=99:detect_leaks=0:\
                     handle_segv=2:handle_sigbus=2:handle_sigfpe=2:handle_sigill=2",
                )
                .env("UBSAN_OPTIONS", "print_stacktrace=0");
        });
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        let mut client = server.connect();
        client.log_in(name, PASSWORD);
        client.send("1");
        client.expect("watch your back!");
        let read = fs::metadata(world.root.join("output")).unwrap().len();
        Player {
            server,
            client,
            setting,
            marks: 0,
            read,
        }
    }

    /// Undefined behaviour that was reported since the last call.
    fn reports(&mut self) -> Vec<String> {
        let mut output = fs::File::open(self.server.world.root.join("output")).unwrap();
        output.seek(SeekFrom::Start(self.read)).unwrap();
        let mut new = Vec::new();
        self.read += output.read_to_end(&mut new).unwrap() as u64;
        let new = String::from_utf8_lossy(&new);
        new.lines()
            .filter(|l| l.contains(": runtime error: "))
            .map(|l| l.rsplit('/').next().unwrap().to_owned())
            .collect()
    }

    /// Send one line from a known state: awake, standing, in no editor, and fighting if that
    /// is the setting.
    fn try_line(&mut self, line: &str) -> Outcome {
        self.marks += 1;
        let (before, after, end) = (
            format!("before{}.", self.marks),
            format!("after{}.", self.marks),
            format!("end{}.", self.marks),
        );
        let mut lines = Vec::new();
        if self.setting == Setting::Fight {
            lines.push("kill dummy".to_owned());
        }
        lines.extend([
            format!("say {before}"),
            line.to_owned(),
            format!("say {after}"),
            // Leaves an editor or a pager, if the line opened one.
            format!("@\nwake\nstand\nsay {end}"),
        ]);
        self.client.send(lines.join("\n"));
        let mut seen = String::new();
        for attempt in 0.. {
            if let Some((_, text)) = self.client.wait_for(&[&end], Duration::from_secs(3)) {
                seen += &text;
                break;
            }
            if let Some(status) = self.server.wait(Duration::from_millis(500)) {
                return Outcome::Down(report(&self.server.world.log(), &status.to_string()));
            }
            if self.client.closed {
                return Outcome::Down("the server closed the connection".into());
            }
            if attempt == 3 {
                // A new connection gets the greeting, so the server is not what is stuck.
                self.server.connect();
                return Outcome::Changed;
            }
            self.client.send(format!("@\nwake\nstand\nsay {end}"));
        }
        let from = seen.find(&before).map_or(0, |i| i + before.len());
        let to = seen.find(&after).unwrap_or(from);
        let answer = seen.get(from..to).unwrap_or_default();
        Outcome::Fine {
            refused: REFUSALS.into_iter().find(|r| answer.contains(r)),
        }
    }
}

/// The kind of error and the first few of our own functions in the stack.
pub fn report(log: &str, status: &str) -> String {
    let Some(at) = log.rfind("ERROR: AddressSanitizer: ") else {
        return format!("{status}: {}", tail(log, 3));
    };
    let text = &log[at + "ERROR: AddressSanitizer: ".len()..];
    let kind = text.split_whitespace().next().unwrap_or_default();
    let stack: Vec<String> = text
        .lines()
        .skip_while(|l| !l.trim_start().starts_with("#0"))
        .take_while(|l| l.trim_start().starts_with('#'))
        .filter(|l| !l.contains(".dylib"))
        .take(4)
        .filter_map(|l| {
            let (_, frame) = l.split_once(" in ")?;
            let name = frame.split(['(', '+']).next()?;
            let place = frame.rsplit(['/', ' ']).next()?;
            Some(format!("{name} {place}"))
        })
        .collect();
    format!("{kind} in {}", stack.join(" < "))
}

#[derive(Default)]
struct Results {
    crashes: Vec<Finding>,
    undefined: BTreeMap<String, Finding>,
    /// For each command, the settings that let it run.
    ran: BTreeMap<String, Vec<Setting>>,
    refused: BTreeMap<String, &'static str>,
    /// The commands whose handlers ran.
    handled: BTreeSet<String>,
    lines: usize,
}

impl Results {
    /// A failure at a length says the same of every longer one, and of every other name for
    /// the same function. One in `command_interpreter` itself says the same of every command.
    fn known(&self, setting: Setting, entry: &Entry, shape: Shape, len: usize) -> bool {
        self.crashes.iter().any(|f| {
            f.shape == shape && f.entry.code() == entry.code()
                || f.setting == setting
                    && f.len <= len
                    && f.what.contains(" in command_interpreter ")
        })
    }
}

fn sweep(
    (setting, name): (Setting, &'static str),
    entries: &[Entry],
    lengths: &[usize],
    results: &Mutex<Results>,
) {
    let mut entries = entries.iter();
    let mut next = entries.next();
    let mut shapes = SHAPES.iter();
    let mut shape = shapes.next();
    let mut again = false;
    // One turn for each server: a crash ends it, and the next one goes on from there.
    while next.is_some() {
        let world = world(setting, name);
        let mut player = Player::new(&world, setting, name);
        'server: while let Some(entry) = next {
            while let Some(&form) = shape {
                for &len in lengths {
                    let changing = CHANGING.contains(&entry.name.as_str());
                    if changing && (setting != Setting::Room || len != LENGTHS[4]) {
                        continue;
                    }
                    if results.lock().unwrap().known(setting, entry, form, len) {
                        break;
                    }
                    let outcome =
                        player.try_line(&line(&entry.name, form, len, setting.person(name)));
                    let undefined = player.reports();
                    let mut results = results.lock().unwrap();
                    results.lines += 1;
                    let finding = |what: String| Finding {
                        setting,
                        name,
                        entry: entry.clone(),
                        shape: form,
                        len,
                        what,
                    };
                    for what in undefined {
                        results
                            .undefined
                            .entry(what.clone())
                            .or_insert_with(|| finding(what));
                    }
                    match outcome {
                        Outcome::Fine { refused: None } => {
                            let ran = results.ran.entry(entry.name.clone()).or_default();
                            if !ran.contains(&setting) {
                                ran.push(setting);
                            }
                        }
                        Outcome::Fine { refused: Some(why) } => {
                            results.refused.insert(entry.name.clone(), why);
                        }
                        Outcome::Changed if changing => {
                            results
                                .ran
                                .entry(entry.name.clone())
                                .or_default()
                                .push(setting);
                            (again, shape) = (false, shapes.next());
                            break 'server;
                        }
                        // It may have died: some commands move a player to where
                        // monsters are. A new server tries the same again, once.
                        Outcome::Changed if !again => {
                            again = true;
                            break 'server;
                        }
                        Outcome::Changed => {
                            let screen = tail(&player.client.transcript(), 4);
                            let what = format!("the player gets no more answers, after: {screen}");
                            results.crashes.push(finding(what));
                            (again, shape) = (false, shapes.next());
                            break 'server;
                        }
                        Outcome::Down(what) => {
                            results.crashes.push(finding(what));
                            (again, shape) = (false, shapes.next());
                            break 'server;
                        }
                    }
                }
                again = false;
                shape = shapes.next();
            }
            next = entries.next();
            shapes = SHAPES.iter();
            shape = shapes.next();
        }
        drop(player);
        results.lock().unwrap().handled.extend(world.handled());
        world.delete();
    }
}

/// One command for each function of the server, in every form, with the longest line and the
/// longest name. What overflows on a shorter line overflows on this one too.
#[test]
fn no_command_overflows_on_the_longest_line() {
    let mut seen = HashSet::new();
    let entries: Vec<Entry> = commands()
        .into_iter()
        .filter(|e| !LEFT_OUT.contains(&e.name.as_str()) && !CHANGING.contains(&e.name.as_str()))
        .filter(|e| seen.insert(e.code().to_owned()))
        .collect();
    assert!(entries.len() > 300);
    let settings = [(Setting::Room, LONG_NAME), (Setting::God, LONG_NAME)];
    let handled = sweep_all(&entries, &settings, &LENGTHS[4..], 3);
    inventory::check_sweep(&handled);
}

/// Every command, everywhere, at every length, with both names.
#[test]
#[ignore = "a long run, see README.md"]
fn no_command_overflows_on_a_long_argument() {
    let entries: Vec<Entry> = commands()
        .into_iter()
        .filter(|e| !LEFT_OUT.contains(&e.name.as_str()))
        .filter(|e| match Asked::SweepCommands.text() {
            Some(only) => only.split(',').any(|name| name == e.name),
            None => true,
        })
        .collect();
    let settings = [
        (Setting::Room, LONG_NAME),
        (Setting::Room, SHORT_NAME),
        (Setting::Shop, LONG_NAME),
        (Setting::Shop, SHORT_NAME),
        (Setting::Fight, LONG_NAME),
        (Setting::Fight, SHORT_NAME),
        (Setting::God, LONG_NAME),
    ];
    sweep_all(&entries, &settings, &LENGTHS, WORKERS);
}

fn sweep_all(
    all: &[Entry],
    settings: &[(Setting, &'static str)],
    lengths: &[usize],
    workers: usize,
) -> BTreeSet<String> {
    let results = Mutex::new(Results::default());
    let mut jobs: Vec<Box<dyn FnOnce() + Send + '_>> = Vec::new();
    for &setting in settings {
        let entries: Vec<Entry> = all
            .iter()
            .filter(|e| e.god == (setting.0 == Setting::God))
            .cloned()
            .collect();
        for part in entries.chunks(entries.len().div_ceil(5).max(1)) {
            let (part, results) = (part.to_vec(), &results);
            jobs.push(Box::new(move || sweep(setting, &part, lengths, results)));
        }
    }
    // These servers never rest, so fewer of them run at a time than in the other tests.
    let queue = Mutex::new(jobs);
    let next = || queue.lock().unwrap().pop();
    let worker = || {
        while let Some(job) = next() {
            job();
        }
    };
    side_by_side((0..workers).map(|_| Box::new(worker) as Box<_>).collect());
    drop(queue);

    let mut results = results.into_inner().unwrap();
    println!("{} commands, {} lines sent", all.len(), results.lines);
    let never: Vec<String> = results
        .refused
        .iter()
        .filter(|(name, _)| !results.ran.contains_key(*name))
        .map(|(name, why)| format!("{name} ({why})"))
        .collect();
    println!("never let through: {}", never.join(", "));
    for (what, f) in results.undefined {
        if !KNOWN_UNDEFINED.iter().any(|file| what.starts_with(file)) {
            results.crashes.push(f);
        }
    }
    // Two servers can find the same failure at the same time: keep the shortest.
    results
        .crashes
        .sort_by_key(|f| (f.entry.code().to_owned(), f.shape, f.len));
    results
        .crashes
        .dedup_by_key(|f| (f.entry.code().to_owned(), f.shape));
    let list: Vec<String> = results
        .crashes
        .iter()
        .map(|f| {
            format!(
                "{} | {:?} | {} | {:?} as {} | {}",
                f.entry.name, f.shape, f.len, f.setting, f.name, f.what
            )
        })
        .collect();
    assert!(
        list.is_empty(),
        "{} failures: command | shape | shortest line | where | what\n{}",
        list.len(),
        list.join("\n")
    );
    results.handled
}
