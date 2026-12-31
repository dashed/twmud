//! `inventory.tsv`: everything the server answers to, and how far the tests cover it.
//!
//! What the build can tell comes from the server itself, which `interpose/inventory.cc` has
//! write its tables after it has booted. The list is compared with that, and rewritten from it.
//! README.md explains the columns.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

use crate::asked::Asked;
use crate::compile::{self, Build};
use crate::repo;
use crate::server::{World, tail};

pub mod behavior;

/// The columns between a row's name and its coverage: what the build says.
pub const FACTS: [&str; 7] = [
    "index",
    "handler",
    "posture",
    "level",
    "privilege",
    "from",
    "where",
];
const HANDLER: usize = 1;
const FROM: usize = 5;
const WHERE: usize = 6;
/// An empty cell.
const NONE: &str = "-";
pub const COMMAND: &str = "command";
/// `interpose/inventory.cc` is for Linux. Elsewhere no server is watched, and what the list says
/// of handlers that ran is not checked.
const WATCHES: bool = cfg!(target_os = "linux");
/// The evidence that only says that a handler ran, on a line of nonsense.
pub const SWEEP: &str = "sweep";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Coverage {
    /// No test compares what it does with anything.
    Unobserved,
    /// A test of the default suite says what it does.
    Characterized,
    /// A test compares the C++ server with another one.
    Compared,
    /// The Rust server does it.
    Rust,
    /// It does something else than the original, on purpose.
    Changed,
    /// The server no longer has it, on purpose.
    Retired,
}

impl Coverage {
    pub const ALL: [Coverage; 6] = [
        Coverage::Unobserved,
        Coverage::Characterized,
        Coverage::Compared,
        Coverage::Rust,
        Coverage::Changed,
        Coverage::Retired,
    ];
}

impl fmt::Display for Coverage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.pad(match self {
            Coverage::Unobserved => "unobserved",
            Coverage::Characterized => "characterized",
            Coverage::Compared => "compared",
            Coverage::Rust => "rust",
            Coverage::Changed => "changed",
            Coverage::Retired => "retired",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Kind and name identify a row. An index or a handler can belong to several.
    pub kind: String,
    pub name: String,
    pub facts: [String; FACTS.len()],
    pub coverage: Coverage,
    pub evidence: Vec<String>,
    pub note: String,
}

impl Row {
    fn new(kind: &str, name: &str, facts: [String; FACTS.len()]) -> Row {
        Row {
            kind: kind.to_owned(),
            name: name.to_owned(),
            facts,
            coverage: Coverage::Unobserved,
            evidence: Vec::new(),
            note: NONE.to_owned(),
        }
    }

    /// Kind and name, as messages give them.
    pub fn key(&self) -> String {
        format!("{} {}", self.kind, self.name)
    }

    pub fn handler(&self) -> &str {
        &self.facts[HANDLER]
    }

    pub fn place(&self) -> &str {
        &self.facts[WHERE]
    }

    pub fn privilege(&self) -> Option<&str> {
        Some(self.facts[4].as_str()).filter(|p| *p != NONE)
    }

    fn parse(line: &str) -> Result<Row, String> {
        let cells: Vec<&str> = line.split('\t').collect();
        let [kind, name, facts @ .., coverage, evidence, note] = &cells[..] else {
            return Err("too few columns".into());
        };
        let facts: [&str; FACTS.len()] = facts
            .try_into()
            .map_err(|_| format!("{} columns", cells.len()))?;
        if cells.contains(&"") {
            return Err(format!("an empty cell; write {NONE}"));
        }
        let coverage = Coverage::ALL
            .into_iter()
            .find(|c| c.to_string() == *coverage)
            .ok_or(format!("no coverage is called {coverage:?}"))?;
        let evidence: Vec<String> = evidence
            .split(' ')
            .filter(|e| *e != NONE)
            .map(str::to_owned)
            .collect();
        let tests = evidence.iter().any(|e| e != SWEEP);
        match coverage {
            Coverage::Unobserved if tests => return Err("unobserved, but a test shows it".into()),
            Coverage::Characterized | Coverage::Compared | Coverage::Rust if !tests => {
                return Err(format!("{coverage}, but no test shows it"));
            }
            Coverage::Changed | Coverage::Retired if *note == NONE => {
                return Err(format!("{coverage}, but no note says why"));
            }
            _ => {}
        }
        Ok(Row {
            kind: kind.to_string(),
            name: name.to_string(),
            facts: facts.map(str::to_owned),
            coverage,
            evidence,
            note: note.to_string(),
        })
    }

    fn line(&self) -> String {
        let evidence = if self.evidence.is_empty() {
            NONE.to_owned()
        } else {
            self.evidence.join(" ")
        };
        let mut cells = vec![self.kind.clone(), self.name.clone()];
        cells.extend(self.facts.iter().cloned());
        cells.extend([self.coverage.to_string(), evidence, self.note.clone()]);
        cells.join("\t")
    }
}

fn header() -> String {
    format!("kind\tname\t{}\tcoverage\tevidence\tnote", FACTS.join("\t"))
}

pub fn path() -> PathBuf {
    repo().join("conformance/inventory.tsv")
}

pub fn parse(text: &str) -> Result<Vec<Row>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(&header()) {
        return Err(format!("the first line is not {:?}", header()));
    }
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (n, line) in lines.enumerate() {
        let row = Row::parse(line).map_err(|e| format!("line {}: {e}: {line}", n + 2))?;
        if !seen.insert(row.key()) {
            return Err(format!("line {}: {} is there twice", n + 2, row.key()));
        }
        rows.push(row);
    }
    Ok(rows)
}

/// The committed list.
pub fn list() -> Vec<Row> {
    let text = fs::read_to_string(path()).unwrap();
    parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path().display()))
}

pub fn write(rows: &[Row]) {
    let mut text = header() + "\n";
    for row in rows {
        text += &(row.line() + "\n");
    }
    fs::write(path(), text).unwrap();
}

/// Whether the tests are to bring the list up to date, instead of only checking it.
pub fn updating() -> bool {
    Asked::InventoryUpdate.is_set()
}

/// What each word selects that begins a command's name, itself included: the name of the
/// command, or nothing. All of it follows from the column `from`, the shortest beginning that
/// selects the command: so does every longer one.
pub fn prefixes(rows: &[Row]) -> BTreeMap<String, Option<String>> {
    let commands = || {
        rows.iter()
            .filter(|r| r.kind == COMMAND && r.coverage != Coverage::Retired)
    };
    let mut selected = BTreeMap::new();
    for row in commands() {
        for (at, letter) in row.name.char_indices() {
            selected.insert(row.name[..at + letter.len_utf8()].to_owned(), None);
        }
    }
    for row in commands().filter(|r| r.facts[FROM] != NONE) {
        for n in row.facts[FROM].len()..=row.name.len() {
            selected.insert(row.name[..n].to_owned(), Some(row.name.clone()));
        }
    }
    selected
}

// ---- What the build says ----

/// The tables of a server that has booted.
#[derive(Clone, Debug, PartialEq)]
pub struct Tables {
    /// In the order of the server's own tables. A fact that they do not tell is empty.
    pub rows: Vec<Row>,
    /// What the server's own `lookup_command` returns, in the form of [`prefixes`].
    pub prefixes: BTreeMap<String, Option<String>>,
}

/// Names and addresses in a program.
pub(crate) struct Symbols(Vec<(u64, String)>);

impl Symbols {
    pub(crate) fn of(binary: &Path) -> Symbols {
        let output = Command::new("nm").arg("-C").arg(binary).output().unwrap();
        assert!(output.status.success(), "nm {}", binary.display());
        let text = String::from_utf8_lossy(&output.stdout);
        let mut all: Vec<(u64, String)> = text
            .lines()
            .filter_map(|line| {
                let (address, rest) = line.split_once(' ')?;
                // A letter for the kind of symbol, then the name with its parameters.
                let (_, name) = rest.split_once(' ')?;
                let name = name.split('(').next()?;
                Some((u64::from_str_radix(address, 16).ok()?, name.to_owned()))
            })
            .collect();
        all.sort();
        Symbols(all)
    }

    pub(crate) fn name(&self, address: &str) -> String {
        let address = u64::from_str_radix(address, 16).unwrap();
        let first = self.0.partition_point(|(a, _)| *a < address);
        match self.0.get(first) {
            Some((a, name)) if *a == address => name.clone(),
            _ if address == 0 => NONE.to_owned(),
            _ => panic!("no symbol at {address:x}"),
        }
    }

    /// Those that `interpose/inventory.cc` asks for.
    fn for_library(&self) -> String {
        const WANTED: [&str; 13] = [
            "cmd_list",
            "gcmd_list",
            "position_types",
            "lookup_command",
            "mob_index",
            "top_of_mobt",
            "obj_index",
            "top_of_objt",
            "real_roomp",
            "zone_table",
            "top_of_zone_table",
            "mprog_type_to_name",
            "make_mobile",
        ];
        let mut text = String::new();
        for (address, name) in &self.0 {
            if WANTED.contains(&name.as_str()) {
                write!(text, " {name}={address:x}").unwrap();
            }
        }
        text
    }
}

/// The names of all functions of the server.
pub fn functions(build: Build) -> BTreeSet<String> {
    let symbols = Symbols::of(&compile::server(build));
    symbols.0.into_iter().map(|(_, name)| name).collect()
}

/// Load the library into a server of `build`, with `variable` set to `file`.
fn insert(command: &mut Command, build: Build, variable: &str, file: &Path) {
    static LIBRARIES: Mutex<Option<HashMap<Build, (PathBuf, String)>>> = Mutex::new(None);
    let mut libraries = LIBRARIES.lock().unwrap_or_else(|e| e.into_inner());
    let (library, symbols) = libraries
        .get_or_insert_default()
        .entry(build)
        .or_insert_with(|| {
            let library = crate::interposer_with_sources("inventory", build);
            let symbols = Symbols::of(&compile::server(build)).for_library();
            (library, symbols)
        });
    crate::insert(command, library);
    command.env("INVENTORY_SYMBOLS", symbols);
    command.env(variable, file);
}

/// Boot a server of `build` and read its tables.
pub fn tables(build: Build) -> Tables {
    let world = World::new("inventory");
    let file = world.root.join("tables");
    let mut server = world.launch(build, |command| {
        insert(command, build, "INVENTORY_TABLES", &file)
    });
    server.wait(Duration::from_secs(90));
    drop(server);
    let bytes = fs::read(&file).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let text = text
        .strip_suffix("end\n")
        .unwrap_or_else(|| panic!("no tables from {build:?}:\n{}", tail(&world.log(), 30)));
    let tables = read_tables(text, &Symbols::of(&compile::server(build)));
    world.delete();
    tables
}

/// Numbers in order, with `a-b` for those that follow each other.
pub(crate) fn numbers(all: &BTreeSet<i64>) -> String {
    let mut runs: Vec<(i64, i64)> = Vec::new();
    for &n in all {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == n => *last = n,
            _ => runs.push((n, n)),
        }
    }
    let run = |(a, b): &(i64, i64)| {
        if a == b {
            a.to_string()
        } else {
            format!("{a}-{b}")
        }
    };
    runs.iter().map(run).collect::<Vec<_>>().join(" ")
}

fn read_tables(text: &str, symbols: &Symbols) -> Tables {
    let mut commands: Vec<Row> = Vec::new();
    let mut prefixes: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut shortest: BTreeMap<String, String> = BTreeMap::new();
    // By kind and name: the numbers of those that have it.
    let mut others: BTreeMap<(String, String), BTreeSet<i64>> = BTreeMap::new();
    // By word: who takes it.
    let mut words: BTreeMap<String, BTreeMap<String, BTreeSet<i64>>> = BTreeMap::new();
    let mut resets: BTreeMap<String, usize> = BTreeMap::new();
    for line in text.lines() {
        let cells: Vec<&str> = line.split('\t').collect();
        match cells[..] {
            ["command", name, index, handler, posture, level, privilege] => {
                let handler = symbols.name(handler);
                let facts = [index, &handler, posture, level, privilege, NONE, NONE];
                commands.push(Row::new(COMMAND, name, facts.map(str::to_owned)));
            }
            ["prefix", prefix, found] => {
                let found = Some(found.to_owned()).filter(|f| !f.is_empty());
                if let Some(name) = &found {
                    let best = shortest
                        .entry(name.clone())
                        .or_insert_with(|| prefix.to_owned());
                    if prefix.len() < best.len() {
                        *best = prefix.to_owned();
                    }
                }
                prefixes.insert(prefix.to_owned(), found);
            }
            ["special", owner, number, handler] => {
                others
                    .entry((format!("{owner} special"), symbols.name(handler)))
                    .or_default()
                    .insert(number.parse().unwrap());
            }
            ["program", owner, number, name, ref arguments @ ..] => {
                let Some(trigger) = name.strip_suffix("_prog") else {
                    continue; // a function that programs call
                };
                let number = number.parse().unwrap();
                others
                    .entry((format!("{owner} program"), trigger.to_owned()))
                    .or_default()
                    .insert(number);
                if trigger == "command" {
                    for word in arguments {
                        words
                            .entry(word.to_string())
                            .or_default()
                            .entry(owner.to_owned())
                            .or_default()
                            .insert(number);
                    }
                }
            }
            ["reset", letter] => *resets.entry(letter.to_owned()).or_default() += 1,
            _ => panic!("not a line of the tables: {line:?}"),
        }
    }
    for row in &mut commands {
        if let Some(from) = shortest.get(&row.name) {
            row.facts[FROM] = from.clone();
        }
    }
    let other = |kind: &str, name: &str, handler: &str, place: String| {
        let mut facts = [NONE; FACTS.len()].map(str::to_owned);
        facts[HANDLER] = handler.to_owned();
        facts[WHERE] = place;
        Row::new(kind, name, facts)
    };
    let mut rows = commands;
    for (word, owners) in &words {
        let places: Vec<String> = owners
            .iter()
            .map(|(owner, all)| format!("{owner} {}", numbers(all)))
            .collect();
        rows.push(other("script word", word, NONE, places.join(", ")));
    }
    for ((kind, name), all) in &others {
        let handler = if kind.ends_with("special") { name } else { "" };
        rows.push(other(kind, name, handler, numbers(all)));
    }
    for (letter, count) in &resets {
        rows.push(other("zone reset", letter, "", format!("{count} times")));
    }
    Tables { rows, prefixes }
}

/// Whether the build says which rows of this kind there are. The rest are written by hand.
pub fn is_extracted(kind: &str) -> bool {
    kind == COMMAND
        || kind == "script word"
        || kind == "zone reset"
        || kind.ends_with(" special")
        || kind.ends_with(" program")
}

// ---- The list against the build ----

/// Every way in which the list is not what the build says, each with the entry's name.
pub fn differences(list: &[Row], built: &Tables) -> Vec<String> {
    let listed: BTreeMap<String, &Row> = list.iter().map(|r| (r.key(), r)).collect();
    let real: BTreeMap<String, &Row> = built.rows.iter().map(|r| (r.key(), r)).collect();
    let mut found = Vec::new();
    for row in list.iter().filter(|r| is_extracted(&r.kind)) {
        let key = row.key();
        match (real.get(&key), row.coverage) {
            (None, Coverage::Retired) => {}
            (None, _) => found.push(format!("{key}: gone from the server")),
            (Some(_), Coverage::Retired) => {
                found.push(format!("{key}: retired, but the server has it"));
            }
            (Some(real), _) => {
                for (n, fact) in FACTS.iter().enumerate() {
                    let (was, is) = (&row.facts[n], &real.facts[n]);
                    if is.is_empty() || was == is {
                        continue;
                    }
                    found.push(if n == WHERE {
                        let (lost, gained) = (without(was, is), without(is, was));
                        format!("{key}: {fact} lost {lost:?} and gained {gained:?}")
                    } else {
                        format!("{key}: {fact} is {is}, and was {was}")
                    });
                }
            }
        }
    }
    for row in &built.rows {
        if !listed.contains_key(&row.key()) {
            found.push(format!("{}: new in the server", row.key()));
        }
    }
    // The order decides which command a short word selects, and what `commands` shows.
    let both = |rows: &[Row]| -> Vec<String> {
        rows.iter()
            .map(Row::key)
            .filter(|key| listed.contains_key(key) && real.contains_key(key))
            .collect()
    };
    let (was, is) = (both(list), both(&built.rows));
    if let Some((was, is)) = was.iter().zip(&is).find(|(a, b)| a != b) {
        found.push(format!("{is}: now comes before {was}"));
    }
    let expected = prefixes(list);
    let all: BTreeSet<&String> = expected.keys().chain(built.prefixes.keys()).collect();
    let selects = |side: &BTreeMap<String, Option<String>>, word: &String| {
        side.get(word)
            .cloned()
            .flatten()
            .unwrap_or("nothing".into())
    };
    for word in all {
        let (was, is) = (selects(&expected, word), selects(&built.prefixes, word));
        if was != is {
            found.push(format!("the word {word}: selects {is}, and was {was}"));
        }
    }
    found
}

/// The words of `text` that `other` does not have.
fn without(text: &str, other: &str) -> String {
    let other: BTreeSet<&str> = other.split(' ').collect();
    let left: Vec<&str> = text.split(' ').filter(|w| !other.contains(w)).collect();
    left.join(" ")
}

/// The list as the build has it now, with the coverage, evidence and notes that it had. What
/// is gone goes, unless it is retired.
pub fn updated(list: &[Row], built: &Tables) -> Vec<Row> {
    let old: BTreeMap<String, &Row> = list.iter().map(|r| (r.key(), r)).collect();
    let mut rows = built.rows.clone();
    for row in &mut rows {
        let old = old.get(&row.key());
        for n in 0..FACTS.len() {
            if row.facts[n].is_empty() {
                row.facts[n] = old.map_or("?".to_owned(), |o| o.facts[n].clone());
            }
        }
        if let Some(old) = old {
            row.coverage = old.coverage;
            row.evidence = old.evidence.clone();
            row.note = old.note.clone();
        }
    }
    rows.extend(
        list.iter()
            .filter(|r| !is_extracted(&r.kind) || r.coverage == Coverage::Retired)
            .cloned(),
    );
    rows
}

// ---- Evidence ----

impl World {
    /// Have the server note the commands whose handlers players reach in this world, for
    /// [`World::handled`].
    pub fn watch(&self, command: &mut Command, build: Build) {
        if WATCHES || build == Build::Observed {
            let file = self.root.join("handled");
            if build == Build::Observed {
                command.env("INVENTORY_HANDLED", &file);
            } else {
                insert(command, build, "INVENTORY_HANDLED", &file);
            }
            command.env("INVENTORY_MONSTERS", self.root.join("handled-by-monsters"));
        }
    }

    /// The commands whose handlers have run for a player, on servers that were watched.
    pub fn handled(&self) -> BTreeSet<String> {
        let text = fs::read_to_string(self.root.join("handled")).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Entries reached by monsters in the reference game. Never count them as player input.
    pub fn handled_by_monsters(&self) -> BTreeSet<String> {
        let path = self.root.join("handled-by-monsters");
        let text = fs::read_to_string(path).expect("a monster reached a handler");
        text.lines().map(str::to_owned).collect()
    }

    /// Called at the end of each test that the list names as evidence for commands: their
    /// handlers must have run here.
    pub fn shows_commands(&self, test: &str) {
        if WATCHES {
            check_commands(test, &self.handled());
        }
    }
}

/// A story that compares two games supplies just those spellings for which
/// it has observed both handlers. A C++-only check supplies its own record.
pub fn check_commands(test: &str, handled: &BTreeSet<String>) {
    let missing: Vec<String> = list()
        .into_iter()
        .filter(|r| r.kind == COMMAND && r.evidence.iter().any(|e| e == test))
        .map(|r| r.name)
        .filter(|name| !handled.contains(name))
        .collect();
    assert!(
        missing.is_empty(),
        "inventory.tsv names {test} as evidence for {missing:?}, whose handlers did not run"
    );
}

/// At the end of the sweep: it must still reach the handlers of the commands that the list
/// says it does.
pub fn check_sweep(handled: &BTreeSet<String>) {
    if !WATCHES {
        return;
    }
    let mut rows = list();
    let commands = || rows.iter().filter(|r| r.kind == COMMAND);
    let says = |r: &Row| r.evidence.iter().any(|e| e == SWEEP);
    let name = |r: &Row| r.name.clone();
    let new: Vec<String> = commands()
        .filter(|r| !says(r) && handled.contains(&r.name))
        .map(name)
        .collect();
    let lost: Vec<String> = commands()
        .filter(|r| says(r) && !handled.contains(&r.name))
        .map(name)
        .collect();
    if updating() {
        for row in rows.iter_mut().filter(|r| r.kind == COMMAND) {
            row.evidence.retain(|e| e != SWEEP);
            if handled.contains(&row.name) {
                row.evidence.push(SWEEP.to_owned());
            }
        }
        write(&rows);
        return;
    }
    println!("reached, which inventory.tsv does not say: {new:?}");
    assert!(
        lost.is_empty(),
        "inventory.tsv says that the sweep reaches the handlers of {lost:?}, and it did not"
    );
}
