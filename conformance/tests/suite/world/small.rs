//! Small worlds that Ephyra makes up: a few zones with rooms on both sides of each boundary, each
//! room with a way to the next, and monsters, items, resets, shops and programs that refer to
//! each other, and now and then to nothing. And ways to damage them.

use std::fmt::{self, Write};

use ephyra::Source;

/// Files by their name in `lib/`.
#[derive(Clone)]
pub struct Lib(pub Vec<(String, Vec<u8>)>);

/// As text, to be read when a case fails.
impl fmt::Debug for Lib {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, bytes) in &self.0 {
            write!(f, "\n==== {name} ====\n")?;
            for line in bytes.split_inclusive(|byte| *byte == b'\n') {
                writeln!(f, "{}", line.escape_ascii())?;
            }
        }
        Ok(())
    }
}

/// Bytes that a file may have: `\xe9` is an é in Latin-1, and no UTF-8.
const WORDS: &[&str] = &[
    "gate",
    "The Square",
    "caf\u{e9}",
    "a",
    "back\\slash",
    "50% off",
    "tab\there",
    "one ~ two",
    "",
];

struct Writer<'a> {
    g: &'a mut Source,
    text: String,
}

impl Writer<'_> {
    fn line(&mut self, line: impl AsRef<str>) {
        self.text.push_str(line.as_ref());
        self.text.push('\n');
    }

    /// One of the words, and never nothing: the server cannot copy an item with such a text.
    fn word(&mut self) -> &'static str {
        self.g.pick(&WORDS[..WORDS.len() - 1])
    }

    /// Text for `fread_string` or `ss_fread`, of up to three lines.
    fn text(&mut self) {
        for _ in 0..self.g.int(0..3) {
            let word = *self.g.pick(WORDS);
            self.line(word);
        }
        let word = *self.g.pick(WORDS);
        let behind = *self.g.weighted(&[(9, ""), (1, " \t")]);
        self.line(format!("{word}~{behind}"));
    }

    fn number(&mut self) -> i64 {
        let usual = self.g.int(-2..60);
        *self.g.weighted(&[
            (12, usual),
            (1, 127),
            (1, 128),
            (1, -129),
            (1, 40_000),
            (1, 3 << 30),
        ])
    }

    /// One of these numbers, or one that names nothing.
    fn one_of(&mut self, numbers: &[i64]) -> i64 {
        let known = *self.g.pick(numbers);
        *self.g.weighted(&[(8, known), (1, 77), (1, -1)])
    }

    fn finish(self) -> Vec<u8> {
        // One byte for each character, as WORDS says.
        self.text.chars().map(|c| c as u8).collect()
    }
}

pub fn world(g: &mut Source) -> Lib {
    // Where the zones end, and rooms at each end and behind it.
    let mut last = 0;
    let ends: Vec<i64> = (0..g.int(1..4))
        .map(|_| {
            last += g.int(3..40);
            last
        })
        .collect();
    let mut rooms = vec![g.int(0..3)];
    for end in &ends {
        rooms.push(*end);
        if end != ends.last().unwrap() {
            rooms.push(end + 1);
        }
    }
    let monsters: Vec<i64> = (1..g.int(2..6)).map(|n| n * 3).collect();
    let items: Vec<i64> = (1..g.int(2..6)).map(|n| n * 5).collect();
    let mut lib = Vec::new();
    let mut add = |name: &str, bytes| lib.push((name.to_owned(), bytes));
    add("tinyworld.zon", zones(g, &ends, &rooms, &monsters, &items));
    add("tinyworld.wld", rooms_file(g, &rooms, &items));
    add("tinyworld.mob", monsters_file(g, &monsters));
    add("tinyworld.obj", items_file(g, &items));
    add("tinyworld.shp", shops(g, &rooms, &monsters, &items));
    add("mobprogs/mobprog.ini", old_list(g, &monsters));
    add("mobprogs/old.prg", old_programs(g));
    add(
        "progs/include/more.prg",
        b"#define MORE (1<<3)\n>more(a) { Str(a); }\n".to_vec(),
    );
    for (kind, numbers) in [
        ("mob", &monsters),
        ("obj", &items),
        ("room", &rooms),
        ("zone", &rooms),
    ] {
        let list = script_list(g, numbers);
        add(&format!("progs/{kind}prog.ini"), list);
        let script = script(g);
        add(&format!("progs/{kind}progs/new.prg"), script);
    }
    Lib(lib)
}

fn writer(g: &mut Source) -> Writer<'_> {
    Writer {
        g,
        text: String::new(),
    }
}

fn zones(g: &mut Source, ends: &[i64], rooms: &[i64], monsters: &[i64], items: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for (which, end) in ends.iter().enumerate() {
        w.line(format!("#{}", which + 1));
        w.text();
        let (lifespan, mode) = (w.g.int(1..40), w.g.int(0..7));
        w.line(format!("{end} {lifespan} {mode}"));
        for _ in 0..w.g.int(0..8) {
            let letter = *w.g.pick(b"MCOPGEDXRLHFQ*") as char;
            let mut line = format!("{letter} {}", w.g.int(0..3));
            let limit = w.g.int(-1..5);
            let small = w.g.int(0..20);
            let (monster, item) = (w.one_of(monsters), w.one_of(items));
            let (room, other) = (w.one_of(rooms), w.one_of(items));
            match letter {
                'M' => write!(line, " {monster} {limit} {room}"),
                // Flags, of which the server keeps more bits than the file can have.
                'C' => write!(line, " {monster} {limit} {}", small - 10),
                'O' => write!(line, " {item} {limit} {room}"),
                'P' => write!(line, " {item} {limit} {other}"),
                'E' => write!(line, " {item} {limit} {small}"),
                'G' | 'L' => write!(line, " {item} {limit} ; a comment"),
                'D' => write!(line, " {room} {} {}", small % 7, small % 3),
                'X' => write!(line, " {item} {room}"),
                'R' => write!(line, " {small}"),
                _ => write!(line, " {small} {limit}"),
            }
            .unwrap();
            w.line(line);
        }
        w.line("S");
    }
    w.line("$~");
    w.finish()
}

fn rooms_file(g: &mut Source, rooms: &[i64], items: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for (which, room) in rooms.iter().enumerate() {
        w.line(format!("#{room}"));
        w.text();
        w.text();
        let mut line = format!("{} ", w.number());
        let flags = *w.g.pick(&[0i64, 4, 1 << 8, (1 << 8) | 8, 1 << 40]);
        write!(line, "{flags}").unwrap();
        if w.g.bool_with(0.2) {
            let mask = w.g.int(0..16);
            let to = w.one_of(rooms);
            write!(line, " -1 {} {to} {mask}", w.number()).unwrap();
            if mask & 2 != 0 {
                write!(line, " {}", w.number()).unwrap();
            }
        }
        let sector = w.g.int(0..14);
        write!(line, " {sector}").unwrap();
        if [7, 9].contains(&sector) {
            write!(line, " {} {}", w.number(), w.g.int(0..6)).unwrap();
        }
        if flags & (1 << 8) != 0 {
            write!(line, " {}", w.number()).unwrap();
        }
        w.line(line);
        // To the next room, so that all are connected, and back to any.
        let next = rooms[(which + 1) % rooms.len()];
        let any = w.one_of(rooms);
        for (direction, to) in [(w.g.int(0..3), next), (w.g.int(3..6), any)] {
            w.line(format!("D{direction}"));
            w.text();
            w.text();
            let key = w.one_of(items);
            let state = w.g.int(0..64);
            w.line(format!("{state} {key} {to}"));
        }
        for _ in 0..w.g.int(0..3) {
            w.line("E");
            w.text();
            w.text();
        }
        w.line("S");
    }
    w.line("$~");
    w.finish()
}

fn monsters_file(g: &mut Source, monsters: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for monster in monsters {
        w.line(format!("#{monster}"));
        let name = w.word();
        w.line(format!("{name}~"));
        for _ in 0..3 {
            w.text();
        }
        let letter = *w.g.pick(b"SABNL") as char;
        let attacks = match letter {
            'A' | 'B' | 'L' => format!(" {}", w.g.int(0..10)),
            _ => String::new(),
        };
        let (flags, affected, alignment) = (w.g.int(0..99_999), w.g.int(0..1i64 << 32), w.number());
        w.line(format!("{flags} {affected} {alignment} {letter}{attacks}"));
        let (level, hit, armor) = (w.g.int(0..256), w.g.int(-20..30), w.g.int(-30..30));
        let dice = w.g.pick(&["2d8+10", "1D1+0", "3d1-1"]).to_string();
        let points = match letter {
            'S' => dice,
            _ if w.g.bool() => dice,
            _ => w.g.int(1..5000).to_string(),
        };
        let blow = *w.g.pick(&["1d4+2", "2d6", "10d10+100"]);
        w.line(format!("{level} {hit} {armor} {points} {blow}"));
        let gold = *w.g.pick(&["-1 5 100 3", "20 100"]);
        w.line(gold);
        let sex = w.g.int(0..8);
        let mut line = format!("{} {} {sex}", w.g.int(0..11), w.g.int(0..10));
        if (3..6).contains(&sex) {
            line.push(*w.g.pick(&[' ', '\n']));
            write!(line, "{} {} {}", w.number(), w.number(), w.number()).unwrap();
        }
        w.line(line);
        if letter == 'L' {
            w.text();
            w.text();
        }
    }
    w.line("$~");
    w.finish()
}

fn items_file(g: &mut Source, items: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for item in items {
        w.line(format!("#{item}"));
        let name = w.word();
        w.line(format!("{name}~"));
        for _ in 0..3 {
            w.text();
        }
        let kind = w.g.int(0..27);
        let (flags, wear) = (w.g.int(0..1i64 << 32), w.g.int(0..1i64 << 17));
        w.line(format!("{kind} {flags} {wear}"));
        let value = *w.g.pick(&[0, 1, 12]);
        let values = [(); 3].map(|()| w.g.int(0..20));
        w.line(format!("{} {} {} {value}", values[0], values[1], values[2]));
        let cost = *w.g.pick(&[0, 4999, 5000, 5001, 90_000]);
        let (weight, rent) = (w.number(), w.number());
        w.line(format!("{weight} {cost} {rent}"));
        let (level, durability, encumbrance) = (w.g.int(0..130), w.number(), w.number());
        w.line(format!("{level} {durability} {encumbrance}"));
        for _ in 0..w.g.int(0..3) {
            let (keyword, description) = (w.word(), w.word());
            w.line(format!("E\n{keyword}~\n{description}~"));
        }
        for _ in 0..w.g.int(0..7) {
            let effect = format!("A\n{} {}", w.g.int(0..60), w.number());
            w.line(effect);
        }
    }
    w.line("$~");
    w.finish()
}

fn shops(g: &mut Source, rooms: &[i64], monsters: &[i64], items: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for shop in 0..w.g.int(0..3) {
        w.line(format!("#{shop}~"));
        for _ in 0..5 {
            let item = w.one_of(items);
            w.line(item.to_string());
        }
        w.line("1.25");
        w.line("0.8");
        for _ in 0..5 {
            let kind = w.g.int(0..27).to_string();
            w.line(kind);
        }
        for _ in 0..7 {
            // The server hands it to `sprintf`.
            let word = w.word().replace('%', "%%");
            w.line(format!("%s {word}~"));
        }
        let (keeper, room) = (w.one_of(monsters), w.one_of(rooms));
        w.line(format!("1\n0\n{keeper}\n0\n{room}"));
        w.line("0\n12\n13\n28");
        let gold = w.g.int(0..100_000).to_string();
        w.line(gold);
    }
    w.line("$~");
    w.finish()
}

fn old_list(g: &mut Source, monsters: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for _ in 0..w.g.int(1..4) {
        let monster = w.one_of(monsters);
        let name = *w.g.pick(&["old", "none"]);
        w.line(format!("{monster} {name}"));
    }
    if w.g.bool() {
        w.text.pop();
    }
    w.finish()
}

fn old_programs(g: &mut Source) -> Vec<u8> {
    let mut w = writer(g);
    for _ in 0..w.g.int(1..4) {
        let trigger = *w.g.pick(&[
            "act_prog p says",
            "RAND_PROG 5",
            "greet_prog 100",
            "give_prog",
        ]);
        let word = w.word();
        w.line(format!(
            ">{trigger}\nsay {word}\nif rand(5)\n  bow\nendif\n~"
        ));
    }
    w.line("@");
    w.finish()
}

fn script_list(g: &mut Source, numbers: &[i64]) -> Vec<u8> {
    let mut w = writer(g);
    for _ in 0..w.g.int(0..3) {
        let number = w.one_of(numbers);
        let name = *w.g.pick(&["new", "none", "../include/more"]);
        w.line(format!("{number}  {name}"));
    }
    w.finish()
}

fn script(g: &mut Source) -> Vec<u8> {
    let mut w = writer(g);
    for which in 0..w.g.int(1..5) {
        let part = *w.g.pick(&[
            "#include ../include/more",
            "#include nothing",
            "#define ONE 1",
            "#define ONE (1<<2)",
            ">rand_prog(50) { // a } in a comment\n Do(\"a } in quotes\"); }",
            ">speech_prog(hello, a=1)\n{\n if(a) { Do(a); }\n}",
            "words between functions",
        ]);
        w.line(part);
        if w.g.bool() {
            w.line(format!(">f{which} (a, b) {{ Return(a); }}"));
        }
    }
    w.finish()
}

/// What was done to a file, to be shown with a case that fails.
#[derive(Clone, Debug)]
#[expect(dead_code, reason = "how is only shown")]
pub struct Damage {
    pub file: String,
    pub how: &'static str,
}

/// Damages one of the files.
pub fn damage(g: &mut Source, Lib(lib): &mut Lib) -> Damage {
    let which = g.index(lib.len());
    let (file, bytes) = &mut lib[which];
    let mut lines: Vec<Vec<u8>> = bytes
        .split_inclusive(|b| *b == b'\n')
        .map(<[u8]>::to_vec)
        .collect();
    if lines.is_empty() {
        lines.push(b"\n".to_vec());
    }
    let line = g.index(lines.len());
    let how = *g.pick(&[
        "cut off",
        "a line gone",
        "a line twice",
        "a byte changed",
        "a number changed",
        "a tilde gone",
        "a very long line",
        "no file",
    ]);
    match how {
        "cut off" => {
            let mut whole = lines.concat();
            whole.truncate(g.index(whole.len()));
            lines = vec![whole];
        }
        "a line gone" => drop(lines.remove(line)),
        "a line twice" => lines.insert(line, lines[line].clone()),
        "a byte changed" => {
            let at = g.index(lines[line].len());
            lines[line][at] = *g.pick(b"\0#$~S9- \n\xff");
        }
        "a number changed" => {
            let number = *g.pick(&["x", "-1", "99999999999999999999", "50000", ""]);
            let digits = lines[line].iter().position(u8::is_ascii_digit).unwrap_or(0);
            let end = lines[line][digits..]
                .iter()
                .position(|b| !b.is_ascii_digit());
            let end = digits + end.unwrap_or(0);
            lines[line].splice(digits..end, number.bytes());
        }
        "a tilde gone" => lines[line].retain(|b| *b != b'~'),
        "a very long line" => {
            let long = g.int(80..20_000);
            lines[line].splice(0..0, vec![b'a'; long]);
        }
        _ => {}
    }
    let file = file.clone();
    if how == "no file" {
        lib.remove(which);
    } else {
        *bytes = lines.concat();
    }
    Damage { file, how }
}
