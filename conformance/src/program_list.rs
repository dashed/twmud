//! `programs.tsv`: what the shipped programs of monsters, items, rooms and zones use of their two
//! languages, which special procedures have a place in the world, and what of all this is switched
//! off, never runs or names something that does not exist.
//!
//! What the languages have, what is loaded and what exists comes from the server itself
//! (`drive/program_list.c`). README.md explains the columns.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::commands;
use crate::compile::{self, Build};
use crate::inventory::{Symbols, numbers};
use crate::repo;

const HEADER: &str = "kind\tname\tstate\tuses\twhere";
const NONE: &str = "-";

/// What the list says of one thing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    pub kind: String,
    pub name: String,
    pub state: String,
    /// How often it is written in the programs. A text that several owners have counts once.
    pub uses: usize,
    pub place: String,
}

impl Row {
    fn new(kind: &str, name: &str, state: &str, uses: usize, place: String) -> Row {
        let place = Some(place).filter(|p| !p.is_empty());
        Row {
            kind: kind.to_owned(),
            name: name.to_owned(),
            state: state.to_owned(),
            uses,
            place: place.unwrap_or(NONE.to_owned()),
        }
    }

    fn line(&self) -> String {
        let Row {
            kind,
            name,
            state,
            uses,
            place,
        } = self;
        format!("{kind}\t{name}\t{state}\t{uses}\t{place}")
    }
}

pub fn path() -> PathBuf {
    repo().join("conformance/programs.tsv")
}

pub fn text(rows: &[Row]) -> String {
    let lines = rows.iter().map(|row| row.line() + "\n");
    format!("{HEADER}\n{}", lines.collect::<String>())
}

/// The older language is for monsters only, in `lib/mobprogs`. The newer one is in `lib/progs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Language {
    Old,
    New,
}

/// A new trigger counts even when it is missing from the reserved names.
pub fn new_trigger(name: &[u8]) -> bool {
    name.ends_with(b"_prog")
}

/// A program as the server has loaded it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Program {
    language: Language,
    /// The trigger, or the name of a function.
    name: String,
    head: String,
    code: String,
}

/// An entry of `spec_assign.c`.
struct Special {
    owner: String,
    number: i64,
    procedure: String,
    /// What the owner has in the end: None if there is no such owner, `-` for no procedure.
    has: Option<String>,
}

/// Everything that `drive/program_list.c` prints before it answers questions.
#[derive(Default)]
struct Tables {
    /// Kind (trigger, function, block) and name, in the order of the server.
    names: Vec<(String, String)>,
    /// Kind of row, and operator.
    operators: Vec<(String, String)>,
    variables: Vec<char>,
    /// With the owners of each: mob, object, room or zone, and its number.
    programs: BTreeMap<Program, BTreeSet<(String, i64)>>,
    /// What `#define` gave a name, with its value and the owners that have it.
    constants: BTreeMap<(String, String), Owners>,
    specials: Vec<Special>,
    assigned: BTreeSet<String>,
}

struct Driver {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

fn unhex(hex: &str) -> String {
    let digit = |d: u8| (d as char).to_digit(16).unwrap() as u8;
    let pairs = hex.as_bytes().chunks(2);
    pairs
        .map(|two| char::from(digit(two[0]) * 16 + digit(two[1])))
        .collect()
}

impl Driver {
    fn start(build: Build) -> (Driver, Tables) {
        let program = compile::driver("program_list", build);
        let symbols = Symbols::of(&program);
        let mut process = Command::new(&program)
            .current_dir(repo().join("lib"))
            .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut driver = Driver {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        };
        let mut tables = Tables::default();
        loop {
            let line = driver.line();
            let cells: Vec<&str> = line.split('\t').collect();
            match cells[..] {
                ["ready"] => return (driver, tables),
                [kind @ ("trigger" | "function" | "block"), name] => {
                    tables.names.push((kind.to_owned(), name.to_owned()));
                }
                ["operator", language, name] => {
                    let kind = match language {
                        "assign" => "new assignment".to_owned(),
                        _ => format!("{language} operator"),
                    };
                    tables.operators.push((kind, name.to_owned()));
                }
                ["variable", letter] => tables.variables.extend(letter.chars()),
                ["program", owner, number, name, head, code] => {
                    tables.add(Language::New, owner, number, name, head, code)
                }
                ["constant", owner, number, name, value] => {
                    let constant = (name.to_owned(), value.to_owned());
                    let owner = (owner.to_owned(), number.parse().unwrap());
                    tables.constants.entry(constant).or_default().insert(owner);
                }
                ["old", number, name, head, code] => {
                    tables.add(Language::Old, "mob", number, name, head, code)
                }
                ["special", owner, number, procedure, has] => tables.specials.push(Special {
                    owner: owner.to_owned(),
                    number: number.parse().unwrap(),
                    procedure: symbols.name(procedure),
                    has: (has != "none").then(|| symbols.name(has)),
                }),
                ["assigned", procedure] => {
                    tables.assigned.insert(symbols.name(procedure));
                }
                _ => panic!("not a line of the driver: {line:?}"),
            }
        }
    }

    fn line(&mut self) -> String {
        let mut line = Vec::new();
        self.output.read_until(b'\n', &mut line).unwrap();
        assert_eq!(line.pop(), Some(b'\n'), "{:?}", self.process.wait());
        String::from_utf8(line).unwrap()
    }

    fn ask(&mut self, what: &str, about: &str) -> String {
        writeln!(self.input, "{what}\t{about}").unwrap();
        self.line()
    }

    fn has(&mut self, what: &str, about: &str) -> bool {
        self.ask(what, about) == "1"
    }
}

/// What a god reads at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Page by page.
    Pages(Vec<u8>),
    Line(Vec<u8>),
}

/// What a god reads for each of these: `mpstat`, `opstat` or `rpstat`, and an argument.
pub fn shown(build: Build, commands: &[(&str, &[u8])]) -> Vec<Vec<Shown>> {
    let (mut driver, _) = Driver::start(build);
    let mut show = |(command, argument): &(&str, &[u8])| {
        let line = [command.as_bytes(), b"\t", argument, b"\n"].concat();
        driver.input.write_all(&line).unwrap();
        let line = driver.line();
        let texts = line.split(' ').skip(1);
        let texts = texts.map(|text| match text.split_at(1) {
            ("=", text) => Shown::Pages(commands::unhex(text)),
            (_, text) => Shown::Line(commands::unhex(text)),
        });
        texts.collect()
    };
    commands.iter().map(&mut show).collect()
}

impl Tables {
    fn add(
        &mut self,
        language: Language,
        owner: &str,
        number: &str,
        name: &str,
        head: &str,
        code: &str,
    ) {
        let program = Program {
            language,
            name: name.to_owned(),
            head: unhex(head),
            code: unhex(code),
        };
        let owner = (owner.to_owned(), number.parse().unwrap());
        self.programs.entry(program).or_default().insert(owner);
    }
}

type Owners = BTreeSet<(String, i64)>;

/// `mob 3 5-6, room 12`.
fn places(owners: &Owners) -> String {
    let mut kinds: BTreeMap<&str, BTreeSet<i64>> = BTreeMap::new();
    for (owner, number) in owners {
        kinds.entry(owner).or_default().insert(*number);
    }
    let each = kinds
        .iter()
        .map(|(owner, all)| format!("{owner} {}", numbers(all)));
    each.collect::<Vec<_>>().join(", ")
}

/// How often each thing is used, and by whom.
#[derive(Default)]
struct Uses(BTreeMap<(String, String), (usize, Owners)>);

impl Uses {
    fn add(&mut self, kind: &str, name: &str, owners: &Owners) {
        let uses = self
            .0
            .entry((kind.to_owned(), name.to_owned()))
            .or_default();
        uses.0 += 1;
        uses.1.extend(owners.iter().cloned());
    }

    fn of(&self, kind: &str, name: &str) -> (usize, String) {
        let uses = self.0.get(&(kind.to_owned(), name.to_owned()));
        uses.map_or((0, String::new()), |(n, owners)| (*n, places(owners)))
    }

    fn names(&self, kind: &str) -> Vec<String> {
        let names = self.0.keys().filter(|(k, _)| k == kind);
        names.map(|(_, name)| name.clone()).collect()
    }
}

/// The parts of the newer language that a count needs. A comment is none.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
    Word(String),
    Text(String),
    Mark(String),
    /// The `%` before the name that a statement gives a value.
    Assign,
    /// The lines between `[` and `]`.
    Lines(String),
}

fn pieces(code: &str) -> Vec<Piece> {
    const MARKS: &str = "=!<>/&|+-*^~%";
    let mut pieces = Vec::new();
    let mut rest = code;
    // Whether a statement begins here.
    let mut begins = true;
    while let Some(first) = rest.chars().next() {
        let length =
            |wanted: &dyn Fn(char) -> bool| rest.find(|c| !wanted(c)).unwrap_or(rest.len());
        let used = if rest.starts_with("//") {
            length(&|c| c != '\n' && c != '\r')
        } else if first.is_ascii_alphanumeric() || first == '_' {
            let n = length(&|c| c.is_ascii_alphanumeric() || c == '_');
            pieces.push(Piece::Word(rest[..n].to_owned()));
            n
        } else if first == '%' && begins {
            pieces.push(Piece::Assign);
            1
        } else if first == '"' || first == '[' {
            let end = if first == '"' { '"' } else { ']' };
            let n = rest[1..].find(end).unwrap_or(rest.len() - 2) + 1;
            let inside = rest[1..n].to_owned();
            pieces.push(if first == '"' {
                Piece::Text(inside)
            } else {
                Piece::Lines(inside)
            });
            n + 1
        } else if MARKS.contains(first) {
            let n = length(&|c| MARKS.contains(c));
            pieces.push(Piece::Mark(rest[..n].to_owned()));
            n
        } else {
            if !first.is_whitespace() {
                pieces.push(Piece::Mark(first.to_string()));
            }
            1
        };
        begins = match first {
            '\n' | '\r' | '{' | '}' => true,
            _ => begins && first.is_whitespace(),
        };
        rest = &rest[used..];
    }
    pieces
}

/// The word that selects a command, as the interpreter takes it from a line.
fn command(line: &str) -> String {
    let line = line.trim_start();
    match line.chars().next() {
        Some(c) if !c.is_ascii_alphanumeric() => c.to_string(),
        _ => line
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase(),
    }
}

/// The numbers in a line that a monster gives as a command: of what, and which.
fn numbers_in(line: &str) -> Vec<(&'static str, String)> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let number = |n: usize| {
        let word = words.get(n)?;
        word.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| word.to_string())
    };
    let rest = |n: usize| numbers_in(&words.get(n..).unwrap_or_default().join(" "));
    let room = |n: usize| number(n).map(|room| ("room", room));
    match words.first().copied().unwrap_or("") {
        "mpload" => {
            let kind = match words.get(1).and_then(|w| w.chars().next()) {
                Some('m') => "mob",
                _ => "object",
            };
            number(2).map(|n| (kind, n)).into_iter().collect()
        }
        "mpgoto" | "mpgo" => room(1).into_iter().collect(),
        "mptransfer" => room(2).into_iter().collect(),
        "mpat" => room(1).into_iter().chain(rest(2)).collect(),
        "mpforce" => rest(2),
        _ => Vec::new(),
    }
}

/// Functions with a number of this kind as this argument.
const NUMBERS: [(&str, usize, &str); 8] = [
    ("doat", 0, "room"),
    ("foreachmobinroom", 1, "room"),
    ("getcharinroom", 1, "room"),
    ("hasobj", 1, "object"),
    ("loadobjonchar", 1, "object"),
    ("sendchartoroom", 1, "room"),
    ("sendtoroom", 1, "room"),
    ("sendtoroomexcept", 1, "room"),
];

fn is_number(word: &str) -> bool {
    word.bytes().all(|b| b.is_ascii_digit())
}

/// The number that is argument `wanted` of the call whose opening parenthesis is `pieces[at]`, or
/// that the variable there was given last.
fn argument(pieces: &[Piece], at: usize, wanted: usize) -> Option<&str> {
    let word = argument_word(&pieces[at..], wanted)?;
    if is_number(word) {
        return Some(word);
    }
    pieces[..at].windows(4).rev().find_map(|four| match four {
        [
            Piece::Assign,
            Piece::Word(name),
            Piece::Mark(is),
            Piece::Word(number),
        ] if name.eq_ignore_ascii_case(word) && is == "=" && is_number(number) => {
            Some(number.as_str())
        }
        _ => None,
    })
}

/// The argument if it is one word.
fn argument_word(pieces: &[Piece], wanted: usize) -> Option<&str> {
    let (mut depth, mut at) = (0, 0);
    for (n, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Mark(m) if m == "(" => depth += 1,
            Piece::Mark(m) if m == ")" => depth -= 1,
            Piece::Mark(m) if m == "," && depth == 1 => at += 1,
            Piece::Word(word) if at == wanted && depth == 1 => {
                let alone = matches!(&pieces[n + 1], Piece::Mark(m) if m == "," || m == ")");
                return alone.then_some(word);
            }
            _ => {}
        }
        if depth == 0 {
            return None;
        }
    }
    None
}

fn count_new(program: &Program, owners: &Owners, uses: &mut Uses, tables: &Tables) {
    for (owner, number) in owners {
        let one = BTreeSet::from([(owner.clone(), *number)]);
        if new_trigger(program.name.as_bytes()) {
            uses.add("new trigger", &program.name.to_ascii_lowercase(), &one);
        }
    }
    let pieces = pieces(&program.code);
    let named = |word: &str| {
        let is =
            |(kind, name): &&(String, String)| kind != "trigger" && name.eq_ignore_ascii_case(word);
        tables.names.iter().find(is)
    };
    let mut of_text = false; // the lines of MakeString are a text
    let mut assigns = false;
    for (n, piece) in pieces.iter().enumerate() {
        match piece {
            Piece::Word(word) => {
                if tables.constants.keys().any(|(name, _)| name == word) {
                    uses.add("constant", word, owners);
                }
                of_text |= word.eq_ignore_ascii_case("MakeString");
                if let Some((kind, name)) = named(word) {
                    uses.add(&format!("new {kind}"), name, owners);
                }
                let lower = word.to_ascii_lowercase();
                for (_, at, kind) in NUMBERS.iter().filter(|(name, ..)| *name == lower) {
                    if let Some(number) = argument(&pieces, n + 1, *at) {
                        uses.add("number", &format!("{kind} {number}"), owners);
                    }
                }
            }
            Piece::Lines(_) if of_text => of_text = false,
            // Two programs ask which monster somebody is.
            Piece::Mark(mark) if mark == "==" => {
                if let (
                    [
                        ..,
                        Piece::Word(asked),
                        Piece::Mark(_),
                        Piece::Word(_),
                        Piece::Mark(_),
                    ],
                    Some(Piece::Word(number)),
                ) = (&pieces[..n], pieces.get(n + 1))
                    && asked == "GetNum"
                    && is_number(number)
                {
                    uses.add("number", &format!("mob {number}"), owners);
                }
                uses.add("new operator", mark, owners);
            }
            Piece::Assign => assigns = true,
            Piece::Lines(lines) => {
                for line in lines.split(['\n', '\r']).filter(|l| !l.trim().is_empty()) {
                    count_command("new command", line, owners, uses);
                }
            }
            Piece::Mark(mark) if !"(){},".contains(mark.as_str()) => {
                let assigns = std::mem::take(&mut assigns);
                let kind = if assigns {
                    "new assignment"
                } else {
                    "new operator"
                };
                uses.add(kind, mark, owners)
            }
            _ => {}
        }
    }
}

fn count_command(kind: &str, line: &str, owners: &Owners, uses: &mut Uses) {
    uses.add(kind, &command(line), owners);
    for (kind, number) in numbers_in(&line.to_ascii_lowercase()) {
        uses.add("number", &format!("{kind} {number}"), owners);
    }
}

fn count_old(program: &Program, owners: &Owners, uses: &mut Uses) {
    uses.add("old trigger", &program.name, owners);
    for line in program
        .code
        .split(['\n', '\r'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        let mut letters = line.chars();
        while letters.any(|c| c == '$') {
            if let Some(letter) = letters.next() {
                uses.add("old variable", &letter.to_string(), owners);
            }
        }
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match word {
            "if" | "or" => {
                let (check, rest) = rest.split_once('(').unwrap_or((rest, ""));
                uses.add(
                    "old check",
                    &check.replace(' ', "").to_ascii_lowercase(),
                    owners,
                );
                let after = rest
                    .split_once(')')
                    .map_or("", |(_, after)| after.trim_start());
                let end = after.find(|c: char| c == ' ' || c.is_ascii_alphanumeric());
                if let Some(end) = end.filter(|end| *end > 0) {
                    uses.add("old operator", &after[..end], owners);
                }
            }
            "else" | "endif" | "break" => uses.add("old word", word, owners),
            _ => count_command("old command", line, owners, uses),
        }
    }
}

/// The names in the source of a function, between `before` and `after`.
fn names_in_source(file: &str, before: &str, after: &str) -> BTreeSet<String> {
    let source = fs::read(compile::sources(Build::Normal).join(file)).unwrap();
    let source = String::from_utf8_lossy(&source).into_owned();
    let parts = source.split(before).skip(1);
    parts
        .filter_map(|part| Some(part.split_once(after)?.0.trim().to_owned()))
        .collect()
}

/// Which files of programs the server reads for whom, and those that it never reads or looks for in
/// vain.
fn files(tables: &Tables, driver: &mut Driver) -> Vec<Row> {
    let lib = repo().join("lib");
    let lists = [
        ("mobprogs/mobprog.ini", "mobprogs", "mob", Language::Old),
        ("progs/mobprog.ini", "progs/mobprogs", "mob", Language::New),
        (
            "progs/objprog.ini",
            "progs/objprogs",
            "object",
            Language::New,
        ),
        (
            "progs/roomprog.ini",
            "progs/roomprogs",
            "room",
            Language::New,
        ),
        (
            "progs/zoneprog.ini",
            "progs/zoneprogs",
            "zone",
            Language::New,
        ),
    ];
    let mut used: BTreeMap<PathBuf, Owners> = BTreeMap::new();
    let mut in_vain: Vec<Row> = Vec::new();
    for (list, folder, owner, language) in lists {
        let text = fs::read_to_string(lib.join(list)).unwrap();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let [number, name, ..] = words[..] else {
                continue;
            };
            let Ok(number) = number.parse::<i64>() else {
                continue;
            };
            // The list of zones has a room in each.
            let number = match owner {
                "zone" => driver.ask("zone", &number.to_string()).parse().unwrap(),
                _ => number,
            };
            let who = (owner.to_owned(), number);
            let mut waiting = vec![name.to_owned()];
            while let Some(name) = waiting.pop() {
                let file = format!("{folder}/{name}.prg");
                let Ok(text) = fs::read(lib.join(&file)) else {
                    in_vain.push(Row::new(
                        "file",
                        &file,
                        "missing",
                        0,
                        format!("{owner} {number}"),
                    ));
                    continue;
                };
                let path = lib.join(&file).canonicalize().unwrap();
                used.entry(path).or_default().insert(who.clone());
                for line in String::from_utf8_lossy(&text).lines() {
                    if let Some(included) = line.strip_prefix("#include") {
                        waiting.push(included.trim().to_owned());
                    }
                }
            }
            let mut loaded = tables
                .programs
                .iter()
                .filter(|(p, _)| p.language == language);
            if !loaded.any(|(_, owners)| owners.contains(&who)) {
                let file = format!("{folder}/{name}.prg");
                in_vain.push(Row::new(
                    "file",
                    &file,
                    "nothing in it",
                    0,
                    format!("{owner} {number}"),
                ));
            }
        }
    }
    let mut rows = Vec::new();
    let all = ["mobprogs", "progs"].map(|folder| programs_under(&lib.join(folder)));
    for path in all.concat() {
        let name = path.strip_prefix(&lib).unwrap().display().to_string();
        let row = match used.get(&path.canonicalize().unwrap()) {
            Some(owners) => Row::new("file", &name, "used", owners.len(), places(owners)),
            None => Row::new("file", &name, "never loaded", 0, String::new()),
        };
        rows.push(row);
    }
    rows.extend(in_vain);
    rows
}

fn programs_under(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(programs_under(&path));
        } else if path.extension().is_some_and(|e| e == "prg" || e == "prog") {
            found.push(path);
        }
    }
    found.sort();
    found
}

/// Every function with the parameters of a special procedure, and the object files that call it or
/// keep its address, without the one of `spec_assign.c`.
fn procedures() -> BTreeMap<String, BTreeSet<String>> {
    const SHAPE: &str = "(void*, char_data*, int, char*, int)";
    let run = |program: &str, options: &[&str], file: &Path| {
        let output = Command::new(program).args(options).arg(file).output();
        let output = output.unwrap_or_else(|e| panic!("{program}: {e}"));
        assert!(output.status.success(), "{program} {}", file.display());
        String::from_utf8(output.stdout).unwrap()
    };
    let server = compile::server(Build::Normal);
    let mut found = BTreeMap::new();
    for line in run("nm", &["-C"], &server).lines() {
        if let Some(start) = line.strip_suffix(SHAPE) {
            let name = start.rsplit(' ').next().unwrap();
            found.insert(name.to_owned(), BTreeSet::new());
        }
    }
    for entry in fs::read_dir(server.parent().unwrap()).unwrap() {
        let file = entry.unwrap().path();
        let name = file.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.ends_with(".o") || name == "spec_assign.o" {
            continue;
        }
        for line in run("objdump", &["-r", "-C"], &file).lines() {
            let target = line.rsplit("  ").next().unwrap();
            let Some((target, _)) = target.trim().split_once('(') else {
                continue;
            };
            if let Some(users) = found.get_mut(target) {
                users.insert(name.replace(".o", ".c"));
            }
        }
    }
    found
}

/// The operators in the values of the constants, one count for each line of a file.
fn count_definitions(tables: &Tables, uses: &mut Uses) {
    let everybody: Owners = tables.constants.values().flatten().cloned().collect();
    for path in programs_under(&repo().join("lib/progs")) {
        let text = String::from_utf8_lossy(&fs::read(path).unwrap()).into_owned();
        for line in text.lines().filter_map(|l| l.strip_prefix("#define")) {
            for piece in pieces(line) {
                if let Piece::Mark(mark) = piece
                    && !"()".contains(mark.as_str())
                {
                    uses.add("new operator", &mark, &everybody);
                }
            }
        }
    }
}

/// Everything, from the server and the files as they are now.
pub fn rows(build: Build) -> Vec<Row> {
    let (mut driver, tables) = Driver::start(build);
    let mut uses = Uses::default();
    for (program, owners) in &tables.programs {
        match program.language {
            Language::Old => count_old(program, owners, &mut uses),
            Language::New => count_new(program, owners, &mut uses, &tables),
        }
    }

    count_definitions(&tables, &mut uses);

    let mut rows = Vec::new();
    // What a language has, and what the programs use although it does not have it.
    let mut table = |kind: &str, has: Vec<String>, without: &str| {
        for name in &has {
            let (count, place) = uses.of(kind, name);
            let state = if count == 0 { "never used" } else { "used" };
            rows.push(Row::new(kind, name, state, count, place));
        }
        for name in uses.names(kind).iter().filter(|name| !has.contains(name)) {
            let (count, place) = uses.of(kind, name);
            rows.push(Row::new(kind, name, without, count, place));
        }
    };
    let triggers = names_in_source("mobprog.c", "str_cmp( name, \"", "\"");
    table("old trigger", triggers.into_iter().collect(), "unknown");
    // There is no table of these, so ask for every name in the source.
    let checks = names_in_source("mobprog.c", "str_cmp( buf, \"", "\"").into_iter();
    let checks = checks.chain(names_in_source("mobprog.c", "str_cmp(buf, \"", "\""));
    let checks: BTreeSet<String> = checks.filter(|name| driver.has("check", name)).collect();
    table("old check", checks.into_iter().collect(), "unknown");
    let operators = |kind: &str| {
        let of = tables.operators.iter().filter(|(k, _)| *k == kind);
        of.map(|(_, name)| name.clone()).collect::<Vec<_>>()
    };
    table("old operator", operators("old operator"), "unknown");
    let letters = tables.variables.iter().map(char::to_string).collect();
    table("old variable", letters, "unknown");
    let of_kind = |kind: &str| {
        let mut names: Vec<String> = Vec::new();
        for (k, name) in &tables.names {
            if k == kind && !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
    };
    // A function that a trigger calls and that the table does not have.
    table("new trigger", of_kind("trigger"), "not in the table");
    table("new function", of_kind("function"), "unknown");
    table("new block", of_kind("block"), "unknown");
    table(
        "new operator",
        operators("new operator"),
        "not between two values",
    );
    table("new assignment", operators("new assignment"), "unknown");

    let mut unused = 0;
    for (name, value) in tables.constants.keys() {
        let (count, place) = uses.of("constant", name);
        if count == 0 {
            unused += 1;
            continue;
        }
        let name = format!("{name} {value}");
        rows.push(Row::new("new constant", &name, "used", count, place));
    }
    let others = format!("{unused} others");
    rows.push(Row::new(
        "new constant",
        &others,
        "never used",
        0,
        String::new(),
    ));

    for kind in ["old command", "new command"] {
        for word in uses.names(kind) {
            let (count, place) = uses.of(kind, &word);
            let state = match driver.ask("command", &word) {
                none if none == NONE => "no such command".to_owned(),
                name if name == word => "used".to_owned(),
                name => format!("is {name}"),
            };
            rows.push(Row::new(kind, &word, &state, count, place));
        }
    }
    for number in uses.names("number") {
        let (what, which) = number.split_once(' ').unwrap();
        let (count, place) = uses.of("number", &number);
        let state = if driver.has(what, which) {
            "exists"
        } else {
            "does not exist"
        };
        rows.push(Row::new("number", &number, state, count, place));
    }
    rows.extend(files(&tables, &mut driver));

    for special in &tables.specials {
        let state = match &special.has {
            None => "nobody has this number".to_owned(),
            Some(has) if *has == special.procedure => continue, // inventory.tsv has it
            Some(has) if has == NONE => "taken away, no flag".to_owned(),
            Some(has) => format!("replaced by {has}"),
        };
        let name = format!("{} {} {}", special.owner, special.number, special.procedure);
        rows.push(Row::new("special", &name, &state, 0, String::new()));
    }
    for (name, users) in procedures() {
        if !tables.assigned.contains(&name) {
            let state = if users.is_empty() {
                "never runs"
            } else {
                "assigned to nobody"
            };
            let users: Vec<String> = users.into_iter().collect();
            rows.push(Row::new(
                "procedure",
                &name,
                state,
                users.len(),
                users.join(" "),
            ));
        }
    }
    rows
}
