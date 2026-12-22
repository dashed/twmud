//! The `tw sandbox` report: the sanitizer logs of every run, symbolized after the
//! fact (the confined server cannot run a symbolizer), and the footprint samples.
//!
//! Order: memory errors (AddressSanitizer), undefined behaviour (UBSan), leaks
//! grouped by allocation site (LeakSanitizer), then memory use over time.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::memory::format_size;
use crate::serve::RunRecord;

pub struct Inputs<'a> {
    pub sanitizer_logs: &'a Path,
    pub footprints: &'a Path,
    pub binary: &'a Path,
    /// Where the patched sources the binary was built from are.
    pub sources: &'a Path,
    pub leak_detection: bool,
    pub runs: &'a [RunRecord],
}

/// One stack frame as the sanitizers print it with `symbolize=0`:
/// `#3 0x000104adb2d4  (/path/to/module:arm64+0x1001b32d4)`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Frame {
    module: String,
    offset: u64,
}

fn parse_frame(line: &str) -> Option<Frame> {
    let line = line.trim_start();
    if !line.starts_with('#') {
        return None;
    }
    let inner = &line[line.rfind('(')? + 1..line.rfind(')')?];
    let (module, offset) = inner.rsplit_once("+0x")?;
    let offset = u64::from_str_radix(offset, 16).ok()?;
    // `module:arch`, where the architecture never contains a slash.
    let module = match module.rsplit_once(':') {
        Some((path, arch)) if !arch.contains('/') => path,
        _ => module,
    };
    Some(Frame {
        module: module.to_string(),
        offset,
    })
}

#[derive(Debug, Default)]
struct Logs {
    asan: Vec<AsanError>,
    ubsan: Vec<UbsanError>,
    leaks: Vec<Leak>,
}

#[derive(Debug)]
struct AsanError {
    kind: String,
    /// The report's lines, with frames parsed for symbolization.
    lines: Vec<Line>,
}

#[derive(Debug)]
enum Line {
    Text(String),
    Frame(usize, Frame),
}

#[derive(Debug)]
struct UbsanError {
    location: String,
    message: String,
    stack: Vec<Frame>,
}

#[derive(Debug)]
struct Leak {
    direct: bool,
    bytes: u64,
    objects: u64,
    stack: Vec<Frame>,
}

/// `==51156==ERROR: ...` as `ERROR: ...`.
fn strip_pid(line: &str) -> &str {
    line.strip_prefix("==")
        .and_then(|rest| rest.split_once("=="))
        .filter(|(pid, _)| !pid.is_empty() && pid.bytes().all(|b| b.is_ascii_digit()))
        .map_or(line, |(_, rest)| rest)
}

/// `Direct leak of 19448 byte(s) in 1390 object(s) allocated from:`
fn parse_leak_header(line: &str) -> Option<(bool, u64, u64)> {
    let (direct, rest) = if let Some(rest) = line.strip_prefix("Direct leak of ") {
        (true, rest)
    } else {
        (false, line.strip_prefix("Indirect leak of ")?)
    };
    let (bytes, rest) = rest.split_once(" byte(s) in ")?;
    let (objects, _) = rest.split_once(" object(s)")?;
    Some((direct, bytes.parse().ok()?, objects.parse().ok()?))
}

fn parse_log(text: &str, logs: &mut Logs) {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    // Frames from line `i` on, up to the first line that is not a frame.
    let frames_from = |i: &mut usize| {
        let mut stack = Vec::new();
        while let Some(frame) = lines.get(*i).and_then(|l| parse_frame(l)) {
            stack.push(frame);
            *i += 1;
        }
        stack
    };
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        if let Some(at) = line.find("ERROR: AddressSanitizer: ") {
            let kind = line[at + "ERROR: AddressSanitizer: ".len()..]
                .split(" on ")
                .next()
                .unwrap_or_default()
                .trim()
                .to_string();
            let mut report = vec![Line::Text(strip_pid(line.trim()).to_string())];
            while i < lines.len() {
                let l = lines[i];
                i += 1;
                if l.starts_with("SUMMARY: ") {
                    break;
                }
                // Register dumps say little in a report.
                if l.contains("Register values:") || l.trim_start().starts_with("x[") {
                    continue;
                }
                // Shadow-byte legends repeat in every report and say little here.
                if l.starts_with("Shadow bytes around") {
                    while i < lines.len() && !lines[i].starts_with("SUMMARY: ") {
                        i += 1;
                    }
                    continue;
                }
                report.push(match (parse_frame(l), l.trim_start().strip_prefix('#')) {
                    (Some(frame), Some(n)) => {
                        let n = n.split(' ').next().and_then(|n| n.parse().ok());
                        Line::Frame(n.unwrap_or(0), frame)
                    }
                    _ => Line::Text(strip_pid(l.trim_end()).to_string()),
                });
            }
            logs.asan.push(AsanError {
                kind,
                lines: report,
            });
        } else if let Some((location, message)) = line.split_once(": runtime error: ") {
            // Notes may sit between the message and the stack.
            while i < lines.len() && parse_frame(lines[i]).is_none() && lines[i].contains("note:") {
                i += 1;
            }
            logs.ubsan.push(UbsanError {
                location: location.trim().to_string(),
                message: message.trim().to_string(),
                stack: frames_from(&mut i),
            });
        } else if let Some((direct, bytes, objects)) = parse_leak_header(line.trim()) {
            logs.leaks.push(Leak {
                direct,
                bytes,
                objects,
                stack: frames_from(&mut i),
            });
        }
    }
}

/// Where an address in the server is in the source.
#[derive(Clone, Debug)]
struct Place {
    function: String,
    /// `file.c:123`, or empty if unknown.
    line: String,
}

type Symbols = HashMap<u64, Place>;

/// Symbolize `offsets` in `binary` with llvm-symbolizer, else atos, else addr2line.
fn symbolize(binary: &Path, offsets: &[u64]) -> (Symbols, &'static str) {
    if offsets.is_empty() {
        return (Symbols::new(), "none needed");
    }
    let addrs: Vec<String> = offsets.iter().map(|o| format!("0x{o:x}")).collect();
    let run = |program: &str, args: &[&str]| -> Option<String> {
        let mut text = String::new();
        for chunk in addrs.chunks(400) {
            let out = Command::new(program)
                .args(args)
                .args(chunk)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            if !out.status.success() {
                return None;
            }
            text += &String::from_utf8_lossy(&out.stdout);
        }
        Some(text)
    };
    let obj = format!("--obj={}", binary.display());
    for program in [
        "/opt/homebrew/opt/llvm/bin/llvm-symbolizer",
        "llvm-symbolizer",
    ] {
        // Blocks of `function`, `file:line:col` (more pairs for inlined calls).
        if let Some(text) = run(program, &[&obj])
            && let Some(map) = zip_blocks(offsets, &text, |block| {
                let mut lines = block.lines();
                let function = lines.next()?.to_string();
                let line = lines.next().unwrap_or("??");
                Some(Place {
                    function,
                    line: short_location(line.rsplit_once(':').map_or(line, |(l, _)| l)),
                })
            })
        {
            return (map, "llvm-symbolizer");
        }
    }
    let bin = binary.display().to_string();
    if cfg!(target_os = "macos")
        && let Some(text) = run("atos", &["-o", &bin, "-arch", std::env::consts::ARCH, "-i"])
        // `function (in module) (file.c:123)`, then lines for inlined calls.
        && let Some(map) = zip_blocks(offsets, &text, |block| {
            let first = block.lines().next()?;
            let (function, rest) = first.split_once(" (in ")?;
            let line = rest
                .rsplit_once(") (")
                .map_or("", |(_, l)| l.trim_end_matches(')'));
            Some(Place {
                function: function.to_string(),
                line: line.to_string(),
            })
        })
    {
        return (map, "atos");
    }
    if let Some(text) = run("addr2line", &["-f", "-C", "-e", &bin]) {
        let lines: Vec<&str> = text.lines().collect();
        if lines.len() == 2 * offsets.len() {
            let map = offsets
                .iter()
                .zip(lines.chunks(2))
                .map(|(&o, pair)| {
                    (
                        o,
                        Place {
                            function: pair[0].to_string(),
                            line: short_location(pair[1]),
                        },
                    )
                })
                .collect();
            return (map, "addr2line");
        }
    }
    (Symbols::new(), "no symbolizer found")
}

/// Pair each offset with its blank-line-separated block of output, or `None` if the
/// counts differ (which would misattribute every line after the first mismatch).
fn zip_blocks(
    offsets: &[u64],
    text: &str,
    parse: impl Fn(&str) -> Option<Place>,
) -> Option<Symbols> {
    let blocks: Vec<&str> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|b| !b.is_empty())
        .collect();
    if blocks.len() != offsets.len() {
        return None;
    }
    let mut map = Symbols::new();
    for (&offset, block) in offsets.iter().zip(blocks) {
        let mut place = parse(block)?;
        if place.function == "??" || place.function.starts_with("0x") {
            continue;
        }
        if place.line.starts_with("??") {
            place.line.clear();
        }
        map.insert(offset, place);
    }
    Some(map)
}

/// `/long/path/stage/db.player.c:482` as `db.player.c:482`: all sources sit in one
/// directory.
fn short_location(location: &str) -> String {
    location.rsplit('/').next().unwrap_or(location).to_string()
}

struct Context {
    binary: String,
    binary_name: String,
    symbols: Symbols,
}

impl Context {
    fn is_server(&self, frame: &Frame) -> bool {
        frame.module == self.binary
            || Path::new(&frame.module)
                .file_name()
                .and_then(|n| n.to_str())
                == Some(self.binary_name.as_str())
    }

    fn describe(&self, frame: &Frame) -> String {
        if self.is_server(frame)
            && let Some(place) = self.symbols.get(&frame.offset)
        {
            return if place.line.is_empty() {
                place.function.clone()
            } else {
                format!("{} {}", short_function(&place.function), place.line)
            };
        }
        let module = Path::new(&frame.module)
            .file_name()
            .map_or(frame.module.clone(), |n| n.to_string_lossy().into_owned());
        format!("{module}+0x{:x}", frame.offset)
    }

    /// The first frame in the server itself, past the sanitizer's interceptors.
    fn first_server_frame<'f>(&self, stack: &'f [Frame]) -> Option<&'f Frame> {
        stack.iter().find(|f| self.is_server(f))
    }
}

/// `getstring(char**, __sFILE*)` as `getstring`.
fn short_function(function: &str) -> &str {
    function.split('(').next().unwrap_or(function)
}

/// Write the report to `to`; returns a one-line summary.
/// What [`write`] found, for a status line and for the exit status of `tw sandbox`.
pub struct Summary {
    pub text: String,
    /// AddressSanitizer reports: memory errors, and crashes it caught.
    pub memory_errors: usize,
}

pub fn write(inputs: &Inputs, to: &Path) -> io::Result<Summary> {
    let mut logs = Logs::default();
    let mut files: Vec<PathBuf> = match fs::read_dir(inputs.sanitizer_logs) {
        Ok(dir) => dir.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    files.sort();
    for file in &files {
        parse_log(&String::from_utf8_lossy(&fs::read(file)?), &mut logs);
    }

    let binary = inputs.binary.display().to_string();
    let binary_name = inputs
        .binary
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let mut cx = Context {
        binary,
        binary_name,
        symbols: Symbols::new(),
    };
    let mut wanted: Vec<u64> = logs
        .asan
        .iter()
        .flat_map(|e| {
            e.lines.iter().filter_map(|l| match l {
                Line::Frame(_, f) => Some(f),
                Line::Text(_) => None,
            })
        })
        .chain(logs.ubsan.iter().flat_map(|e| &e.stack))
        .chain(logs.leaks.iter().flat_map(|l| &l.stack))
        .filter(|f| cx.is_server(f))
        .map(|f| f.offset)
        .collect();
    wanted.sort_unstable();
    wanted.dedup();
    let (symbols, symbolizer) = symbolize(inputs.binary, &wanted);
    cx.symbols = symbols;

    let footprints = read_footprints(inputs.footprints);
    let (text, summary) = render(inputs, &cx, &logs, &footprints, symbolizer, files.len());
    fs::write(to, text)?;
    Ok(Summary {
        text: summary,
        memory_errors: logs.asan.len(),
    })
}

/// Footprint samples by run: (seconds into the run, bytes).
fn read_footprints(path: &Path) -> BTreeMap<u32, Vec<(u64, u64)>> {
    let mut runs: BTreeMap<u32, Vec<(u64, u64)>> = BTreeMap::new();
    let text = fs::read_to_string(path).unwrap_or_default();
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split('\t').collect();
        if let [_, run, secs, bytes] = fields[..]
            && let (Ok(run), Ok(secs), Ok(bytes)) = (run.parse(), secs.parse(), bytes.parse())
        {
            runs.entry(run).or_default().push((secs, bytes));
        }
    }
    runs
}

fn minutes(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

const MAX_SITES: usize = 40;
const MAX_FRAMES: usize = 10;

fn render(
    inputs: &Inputs,
    cx: &Context,
    logs: &Logs,
    footprints: &BTreeMap<u32, Vec<(u64, u64)>>,
    symbolizer: &str,
    log_files: usize,
) -> (String, String) {
    let mut out = String::new();
    let o = &mut out;
    let _ = writeln!(o, "tw sandbox report");
    let _ = writeln!(o, "=================");
    let _ = writeln!(o, "Server:     {}", inputs.binary.display());
    let _ = writeln!(
        o,
        "Sources:    {} (src/ with the compat/ patches; line numbers refer to these)",
        inputs.sources.display()
    );
    let _ = writeln!(
        o,
        "Raw logs:   {} ({log_files} file(s)); symbolized with {symbolizer}",
        inputs.sanitizer_logs.display()
    );
    let _ = writeln!(o, "\nRuns");
    for r in inputs.runs {
        let check = if !inputs.leak_detection {
            ""
        } else if r.exited {
            "; leak check ran at exit"
        } else {
            "; no leak check (killed by a signal, so its exit handlers never ran)"
        };
        let _ = writeln!(o, "  run {} (pid {}): {}{check}", r.run, r.pid, r.ended);
    }

    // Memory errors.
    let mut groups: BTreeMap<(String, String), Vec<&AsanError>> = BTreeMap::new();
    for e in &logs.asan {
        let first = e.lines.iter().find_map(|l| match l {
            Line::Frame(_, f) if cx.is_server(f) => Some(cx.describe(f)),
            _ => None,
        });
        groups
            .entry((
                e.kind.clone(),
                first.unwrap_or_else(|| "unknown place".into()),
            ))
            .or_default()
            .push(e);
    }
    let _ = write!(o, "\nMemory errors (AddressSanitizer): ");
    if groups.is_empty() {
        let _ = writeln!(o, "none");
    } else {
        let _ = writeln!(
            o,
            "{} report(s) at {} place(s)",
            logs.asan.len(),
            groups.len()
        );
        for ((kind, place), errors) in &groups {
            let _ = writeln!(o, "\n  [{}x] {kind} at {place}", errors.len());
            let mut frames_in_stack = 0;
            for line in &errors[0].lines {
                match line {
                    Line::Text(t) if t.trim().is_empty() => {}
                    Line::Text(t) => {
                        frames_in_stack = 0;
                        let _ = writeln!(o, "      {}", t.trim());
                    }
                    Line::Frame(n, f) => {
                        frames_in_stack += 1;
                        if frames_in_stack <= MAX_FRAMES {
                            let _ = writeln!(o, "        #{n} {}", cx.describe(f));
                        }
                    }
                }
            }
        }
    }

    // Undefined behaviour.
    let mut ub: BTreeMap<&str, (usize, &UbsanError)> = BTreeMap::new();
    for e in &logs.ubsan {
        ub.entry(e.location.as_str()).or_insert((0, e)).0 += 1;
    }
    let _ = write!(o, "\nUndefined behaviour (UBSan): ");
    if ub.is_empty() {
        let _ = writeln!(o, "none");
    } else {
        let _ = writeln!(
            o,
            "{} report(s) at {} place(s); each place is reported once per run",
            logs.ubsan.len(),
            ub.len()
        );
        for (location, (count, e)) in &ub {
            let function = cx
                .first_server_frame(&e.stack)
                .and_then(|f| cx.symbols.get(&f.offset))
                .map_or(String::new(), |p| {
                    format!(" in {}", short_function(&p.function))
                });
            let _ = writeln!(o, "  [{count}x] {location}{function}: {}", e.message);
        }
    }

    // Leaks, by allocation site, with the callers of each.
    let _ = write!(o, "\nLeaks (LeakSanitizer): ");
    let mut leak_total = (0u64, 0u64);
    let mut site_count = 0;
    if !inputs.leak_detection {
        let _ = writeln!(
            o,
            "not checked: this build has no LeakSanitizer (install Homebrew llvm)"
        );
    } else if logs.leaks.is_empty() {
        let _ = writeln!(o, "none found in the runs whose leak check ran");
    } else {
        #[derive(Default)]
        struct Site {
            bytes: u64,
            objects: u64,
            direct: bool,
            indirect: bool,
            callers: BTreeMap<String, (u64, u64)>,
        }
        let mut sites: BTreeMap<String, Site> = BTreeMap::new();
        for leak in &logs.leaks {
            let mut server = leak.stack.iter().filter(|f| cx.is_server(f));
            let site = server
                .next()
                .map_or_else(|| "outside the server".to_string(), |f| cx.describe(f));
            let caller = server
                .next()
                .map_or_else(|| "-".to_string(), |f| cx.describe(f));
            let s = sites.entry(site).or_default();
            s.bytes += leak.bytes;
            s.objects += leak.objects;
            s.direct |= leak.direct;
            s.indirect |= !leak.direct;
            let c = s.callers.entry(caller).or_default();
            c.0 += leak.bytes;
            c.1 += leak.objects;
            leak_total.0 += leak.bytes;
            leak_total.1 += leak.objects;
        }
        site_count = sites.len();
        let _ = writeln!(
            o,
            "{} bytes in {} object(s) at {} allocation site(s)",
            leak_total.0,
            leak_total.1,
            sites.len()
        );
        let _ = writeln!(
            o,
            "  Totals add up every run whose leak check ran. Indirect leaks are memory\n  \
             reachable only from other leaked memory.\n"
        );
        let _ = writeln!(
            o,
            "  {:>9} {:>8}  {:<8}  allocated at",
            "bytes", "objects", "kind"
        );
        let mut sorted: Vec<(&String, &Site)> = sites.iter().collect();
        sorted.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then(a.0.cmp(b.0)));
        for (site, s) in sorted.iter().take(MAX_SITES) {
            let kind = match (s.direct, s.indirect) {
                (true, true) => "both",
                (true, false) => "direct",
                _ => "indirect",
            };
            let _ = writeln!(o, "  {:>9} {:>8}  {kind:<8}  {site}", s.bytes, s.objects);
            let mut callers: Vec<_> = s.callers.iter().collect();
            callers.sort_by(|a, b| b.1.0.cmp(&a.1.0).then(a.0.cmp(b.0)));
            for (caller, (bytes, objects)) in callers.iter().take(5) {
                let _ = writeln!(
                    o,
                    "  {bytes:>9} {objects:>8}  {:<8}    called from {caller}",
                    ""
                );
            }
            if callers.len() > 5 {
                let _ = writeln!(
                    o,
                    "  {:>29}    ... and {} more callers",
                    "",
                    callers.len() - 5
                );
            }
        }
        if sorted.len() > MAX_SITES {
            let _ = writeln!(
                o,
                "  ... and {} more sites; see the raw logs",
                sorted.len() - MAX_SITES
            );
        }
    }

    // Footprint over time.
    let _ = writeln!(
        o,
        "\nMemory footprint over time (physical footprint, sampled every 10 s; data in {})",
        inputs.footprints.display()
    );
    let mut peak_all = 0;
    if footprints.is_empty() {
        let _ = writeln!(o, "  no samples");
    }
    for (run, samples) in footprints {
        let peak = samples.iter().map(|s| s.1).max().unwrap_or(0);
        peak_all = peak_all.max(peak);
        let (last_secs, last) = samples.last().copied().unwrap_or_default();
        let _ = writeln!(
            o,
            "  run {run}: {} sample(s) over {}, peak {}, last {}",
            samples.len(),
            minutes(last_secs),
            format_size(peak),
            format_size(last)
        );
        // At most 12 rows, evenly spread, always with the last sample.
        let step = samples.len().div_ceil(12).max(1);
        for (i, (secs, bytes)) in samples.iter().enumerate() {
            if i % step == 0 || i + 1 == samples.len() {
                let _ = writeln!(o, "    {:>7}  {:>11}", minutes(*secs), format_size(*bytes));
            }
        }
    }

    let summary = format!(
        "{} memory error report(s), {} undefined-behaviour place(s), {}; peak footprint {}",
        logs.asan.len(),
        ub.len(),
        if !inputs.leak_detection {
            "leaks not checked".to_string()
        } else {
            format!(
                "{} bytes leaked in {} object(s) at {site_count} site(s)",
                leak_total.0, leak_total.1
            )
        },
        format_size(peak_all)
    );
    (out, summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BIN: &str = "/x/build/sanitize/thievesworld";

    fn log() -> String {
        format!(
            "\
list.c:121:16: runtime error: call through pointer to incorrect function type
({BIN}:arm64+0x10025faf4): note: (unknown) defined here
    #0 0x000104bada50  ({BIN}:arm64+0x100285a50)
    #1 0x00018f89eb94  (/usr/lib/dyld:arm64e+0x6b94)

SUMMARY: UndefinedBehaviorSanitizer: undefined-behavior list.c:121:16
=================================================================
==77==ERROR: AddressSanitizer: heap-use-after-free on address 0x6020 at pc 0x1 bp 0x2 sp 0x3
READ of size 1 at 0x6020 thread T0
    #0 0x000104a00010  ({BIN}:arm64+0x100000010)
    #1 0x000104a00020  ({BIN}:arm64+0x100000020)

==77==Register values:
x[0] = 0x0000000000000004   x[1] = 0x0000000000000000
freed by thread T0 here:
    #0 0x000105cf10f8  (/opt/llvm/libclang_rt.asan_osx_dynamic.dylib:arm64+0x550f8)
    #1 0x000104a00030  ({BIN}:arm64+0x100000030)

Shadow bytes around the buggy address:
  0x6020: fa fa
SUMMARY: AddressSanitizer: heap-use-after-free act.c:10 in do_look
=================================================================
==77==ERROR: LeakSanitizer: detected memory leaks

Direct leak of 100 byte(s) in 10 object(s) allocated from:
    #0 0x000105cf10f8  (/opt/llvm/libclang_rt.asan_osx_dynamic.dylib:arm64+0x550f8)
    #1 0x000104ac4f80  ({BIN}:arm64+0x10019cf80)
    #2 0x000104ad69d4  ({BIN}:arm64+0x1001ae9d4)

Indirect leak of 8 byte(s) in 1 object(s) allocated from:
    #0 0x000105cf10f8  (/opt/llvm/libclang_rt.asan_osx_dynamic.dylib:arm64+0x550f8)
    #1 0x000104ac4f80  ({BIN}:arm64+0x10019cf80)
    #2 0x000104ad6dcc  ({BIN}:arm64+0x1001aedcc)

SUMMARY: AddressSanitizer: 108 byte(s) leaked in 11 allocation(s).
"
        )
    }

    #[test]
    fn parses_frames() {
        assert_eq!(
            parse_frame("    #12 0x000104bada50  (/a b/thievesworld:arm64+0x100285a50)"),
            Some(Frame {
                module: "/a b/thievesworld".into(),
                offset: 0x100285a50
            })
        );
        assert_eq!(
            parse_frame("    #0 0x55d1 in main (/usr/bin/x+0x1234)"),
            Some(Frame {
                module: "/usr/bin/x".into(),
                offset: 0x1234
            })
        );
        assert_eq!(parse_frame("SUMMARY: x (y+0x1)"), None);
    }

    #[test]
    fn finds_each_kind_of_report() {
        let mut logs = Logs::default();
        parse_log(&log(), &mut logs);
        assert_eq!(logs.ubsan.len(), 1);
        assert_eq!(logs.ubsan[0].location, "list.c:121:16");
        assert_eq!(logs.ubsan[0].stack.len(), 2);
        assert_eq!(
            logs.asan.len(),
            1,
            "the LeakSanitizer header is not a memory error"
        );
        assert_eq!(logs.asan[0].kind, "heap-use-after-free");
        let frames = logs.asan[0]
            .lines
            .iter()
            .filter(|l| matches!(l, Line::Frame(..)))
            .count();
        assert_eq!(frames, 4, "both stacks, without the shadow bytes");
        assert_eq!(logs.leaks.len(), 2);
        assert_eq!(
            (
                logs.leaks[0].direct,
                logs.leaks[0].bytes,
                logs.leaks[0].objects
            ),
            (true, 100, 10)
        );
        assert!(!logs.leaks[1].direct);
    }

    #[test]
    fn groups_leaks_by_allocation_site_with_callers() {
        let mut logs = Logs::default();
        parse_log(&log(), &mut logs);
        let place = |f: &str, l: &str| Place {
            function: f.into(),
            line: l.into(),
        };
        let symbols: Symbols = [
            (
                0x10019cf80,
                place("getstring(char**, __sFILE*)", "db.player.c:482"),
            ),
            (
                0x1001ae9d4,
                place("read_player(char_data*)", "db.player.c:1428"),
            ),
            (
                0x1001aedcc,
                place("read_player(char_data*)", "db.player.c:1460"),
            ),
        ]
        .into();
        let inputs = Inputs {
            sanitizer_logs: Path::new("/x/logs/sanitizer"),
            footprints: Path::new("/x/logs/footprint.tsv"),
            binary: Path::new(BIN),
            sources: Path::new("/x/build/sanitize/stage"),
            leak_detection: true,
            runs: &[RunRecord {
                run: 1,
                pid: 77,
                ended: "stopped by tw (exit status: 0)".into(),
                exited: true,
                crashed: false,
            }],
        };
        let cx = Context {
            binary: BIN.into(),
            binary_name: "thievesworld".into(),
            symbols,
        };
        let footprints = [(1, vec![(0, 1 << 20), (10, 300 << 20), (20, 290 << 20)])].into();
        let (text, summary) = render(&inputs, &cx, &logs, &footprints, "test", 1);

        let errors = text.find("Memory errors").unwrap();
        let ub = text.find("Undefined behaviour").unwrap();
        let leaks = text.find("Leaks (LeakSanitizer)").unwrap();
        let memory = text.find("Memory footprint").unwrap();
        assert!(errors < ub && ub < leaks && leaks < memory, "{text}");

        assert!(text.contains("[1x] heap-use-after-free at "), "{text}");
        assert!(
            text.contains("      ERROR: AddressSanitizer: heap-use-after-free"),
            "{text}"
        );
        assert!(!text.contains("x[0]") && !text.contains("==77=="), "{text}");
        assert!(
            text.contains("108 bytes in 11 object(s) at 1 allocation site(s)"),
            "{text}"
        );
        assert!(
            text.contains("      108       11  both      getstring db.player.c:482"),
            "{text}"
        );
        assert!(
            text.contains("called from read_player db.player.c:1428"),
            "{text}"
        );
        assert!(text.contains("run 1 (pid 77): stopped by tw (exit status: 0); leak check ran"));
        assert!(text.contains("peak 300.0 MiB"), "{text}");
        assert!(summary.contains("1 memory error report(s), 1 undefined-behaviour place(s)"));
    }
}
