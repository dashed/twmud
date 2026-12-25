//! Applying compat patches: exactly the expected bytes, or a refusal. `apply` returns new
//! files and cannot change the ones it is given.
//!
//! The expectation comes from the edit itself. A test generates a list of kept, removed and
//! added lines, which gives the old file, the new file and the diff between them without
//! asking the code under test.

use std::process::Command;

use conformance::scratch;
use ephyra::prelude::*;
use ephyra::{BoxGen, Source, check_shrinker, gens};
use tw::patch::{Files, apply};

use crate::{cover, reaches};

#[derive(Clone, Debug, PartialEq)]
enum Line {
    Keep(Vec<u8>),
    Remove(Vec<u8>),
    Add(Vec<u8>),
}
use Line::{Add, Keep, Remove};

#[derive(Clone, Debug, PartialEq)]
struct Edit {
    /// Without line endings.
    lines: Vec<Line>,
    context: usize,
}

const PATH: &str = "src/x.c";

impl Edit {
    fn before(&self) -> Vec<&[u8]> {
        self.lines
            .iter()
            .filter_map(|l| match l {
                Keep(t) | Remove(t) => Some(&t[..]),
                Add(_) => None,
            })
            .collect()
    }
    fn after(&self) -> Vec<&[u8]> {
        self.lines
            .iter()
            .filter_map(|l| match l {
                Keep(t) | Add(t) => Some(&t[..]),
                Remove(_) => None,
            })
            .collect()
    }
    fn changes(&self) -> bool {
        self.lines.iter().any(|l| !matches!(l, Keep(_)))
    }

    /// Which `lines` a unified diff with this much context shows.
    fn shown(&self) -> Vec<bool> {
        let changed: Vec<usize> = (0..self.lines.len())
            .filter(|&i| !matches!(self.lines[i], Keep(_)))
            .collect();
        (0..self.lines.len())
            .map(|i| changed.iter().any(|&c| c.abs_diff(i) <= self.context))
            .collect()
    }

    /// The diff, in the format of `git diff -U<context>`.
    fn diff(&self) -> Vec<u8> {
        let mut out = format!("--- a/{PATH}\n+++ b/{PATH}\n").into_bytes();
        let shown = self.shown();
        let (mut old_at, mut new_at, mut i) = (0, 0, 0);
        while i < self.lines.len() {
            if !shown[i] {
                (old_at, new_at, i) = (old_at + 1, new_at + 1, i + 1);
                continue;
            }
            let (mut body, mut old_len, mut new_len) = (Vec::new(), 0, 0);
            while i < self.lines.len() && shown[i] {
                let (sign, text, old, new) = match &self.lines[i] {
                    Keep(t) => (b' ', t, 1, 1),
                    Remove(t) => (b'-', t, 1, 0),
                    Add(t) => (b'+', t, 0, 1),
                };
                body.push(sign);
                body.extend(text);
                body.push(b'\n');
                (old_len, new_len, i) = (old_len + old, new_len + new, i + 1);
            }
            // An empty side names the line before it.
            let start = |at: usize, len: usize| if len == 0 { at } else { at + 1 };
            out.extend(
                format!(
                    "@@ -{},{old_len} +{},{new_len} @@\n",
                    start(old_at, old_len),
                    start(new_at, new_len)
                )
                .bytes(),
            );
            out.extend(body);
            (old_at, new_at) = (old_at + old_len, new_at + new_len);
        }
        out
    }
}

fn join(lines: &[&[u8]]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|l| l.iter().copied().chain(*b"\n"))
        .collect()
}

fn files(contents: &[u8]) -> Files {
    Files::from([
        (PATH.to_owned(), contents.to_vec()),
        ("src/other.c".to_owned(), b"untouched\n".to_vec()),
    ])
}

/// Few distinct lines, so that a hunk could match in the wrong place; some that look like
/// diff syntax, and some latin-1 as in src/.
fn text(g: &mut Source) -> Vec<u8> {
    let line: &[u8] = g.pick(&[
        &b""[..],
        b"x",
        b"y",
        b"}",
        b"-",
        b"+ z",
        b"-- a/src/x.c",
        b"@@ -1 +1 @@",
        b"caf\xe9",
        b"\ttab \r",
    ]);
    line.to_vec()
}

fn edits() -> BoxGen<Edit> {
    (|g: &mut Source| {
        let len = g.int(1usize..=30);
        let mut lines: Vec<Line> = (0..len)
            .map(|_| match g.int(0u8..=9) {
                0 => Remove(text(g)),
                1 => Add(text(g)),
                _ => Keep(text(g)),
            })
            .collect();
        let at = g.index(len);
        if !lines.iter().any(|l| !matches!(l, Keep(_))) {
            lines[at] = Add(text(g));
        }
        Edit {
            lines,
            context: g.int(0..=3),
        }
    })
    .with_shrink(shrink_edit)
    .boxed()
}

#[ephyra::shrinker]
fn shrink_edit(edit: &Edit) -> Vec<Edit> {
    (0..edit.lines.len())
        .map(|i| {
            let mut fewer = edit.clone();
            fewer.lines.remove(i);
            fewer
        })
        .filter(Edit::changes)
        .collect()
}

#[test]
fn generator_and_shrinker_hold() {
    let size = |e: &Edit| e.lines.len() as u64;
    check_shrinker(
        &Config::default().tests(2_000).name("edit_shrinker"),
        edits(),
        Edit::changes,
        size,
    )
    .assert_passed();
}

#[test]
fn a_matching_patch_gives_exactly_the_new_file() {
    reaches(&[], 30_000, edits(), |edit: Edit| {
        let old = files(&join(&edit.before()));
        assert_eq!(apply(&edit.diff(), &old), Ok(files(&join(&edit.after()))));
    });
}

/// The same, with diffs written by git instead of by this file.
#[test]
fn a_patch_made_by_git_gives_exactly_the_new_file() {
    reaches(&["git writes a diff"], 60, edits(), |edit| {
        apply_what_git_writes(&edit);
    });
}

fn apply_what_git_writes(edit: &Edit) {
    // Half the time, leave out the last newline on each side.
    let trim = |mut bytes: Vec<u8>, trim: bool| {
        if trim {
            bytes.pop_if(|b| *b == b'\n');
        }
        bytes
    };
    let old = trim(join(&edit.before()), edit.context.is_multiple_of(2));
    let new = trim(join(&edit.after()), edit.context < 2);
    cover(old != new, "git writes a diff");
    if old == new {
        return;
    }
    let dir = scratch("git");
    std::fs::create_dir_all(dir.join("a/src")).unwrap();
    std::fs::create_dir_all(dir.join("b/src")).unwrap();
    std::fs::write(dir.join("a").join(PATH), &old).unwrap();
    std::fs::write(dir.join("b").join(PATH), &new).unwrap();
    let diff = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "diff",
            "--no-index",
            "--no-prefix",
            "--text",
            "--no-color",
            "--no-ext-diff",
        ])
        .arg(format!("-U{}", edit.context))
        .args([format!("a/{PATH}"), format!("b/{PATH}")])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(
        diff.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&diff.stderr)
    );
    assert_eq!(apply(&diff.stdout, &files(&old)), Ok(files(&new)));
    std::fs::remove_dir_all(dir).unwrap();
}

/// Change one line of the file after the diff was made. If the diff shows that line, nothing
/// may be applied; if it does not, the result keeps the changed line.
#[test]
fn an_edited_line_blocks_the_patch_only_where_it_shows() {
    let outcomes = ["the diff shows the line", "the diff leaves the line out"];
    let inputs = (edits(), gens::int(0usize..=1000));
    reaches(&outcomes, 30_000, inputs, |(edit, which)| {
        apply_over_an_edited_line(&edit, which);
    });
}

fn apply_over_an_edited_line(edit: &Edit, which: usize) {
    let old_lines: Vec<usize> = (0..edit.lines.len())
        .filter(|&i| !matches!(edit.lines[i], Add(_)))
        .collect();
    if old_lines.is_empty() {
        return;
    }
    let target = old_lines[which % old_lines.len()];
    let mut edited = edit.clone();
    match &mut edited.lines[target] {
        Keep(t) | Remove(t) => t.extend(b" edited"),
        Add(_) => unreachable!(),
    }
    let shown = edit.shown()[target];
    let result = apply(&edit.diff(), &files(&join(&edited.before())));
    cover(shown, "the diff shows the line");
    cover(!shown, "the diff leaves the line out");
    if shown {
        assert!(result.is_err(), "applied over an edited line");
    } else {
        assert_eq!(result, Ok(files(&join(&edited.after()))));
    }
}

/// Two files, the second of which does not match: the whole patch is refused.
#[test]
fn a_patch_of_several_files_is_all_or_nothing() {
    reaches(&[], 10_000, edits(), |edit: Edit| {
        let mut patch = edit.diff();
        patch.extend(
            b"--- a/src/other.c\n+++ b/src/other.c\n@@ -1,1 +1,1 @@\n-something else\n+new\n",
        );
        assert!(apply(&patch, &files(&join(&edit.before()))).is_err());
    });
}

/// Damage the diff itself: some bytes, or a number in a hunk header. It must not panic, and
/// may only ever touch files the diff names.
#[test]
fn a_damaged_patch_never_panics_or_changes_other_files() {
    reaches(&["applied", "refused"], 60_000, damage(), apply_damaged);
}

/// Numbers around the limits of what a line number can be.
const NUMBERS: [u64; 10] = [
    0,
    1,
    2,
    1 << 31,
    1 << 32,
    1 << 62,
    i64::MAX as u64,
    1 << 63,
    u64::MAX - 1,
    u64::MAX,
];

/// An edit, bytes to overwrite in its diff, and a hunk header number to replace.
type Damage = (Edit, Vec<(usize, u8)>, Option<(usize, u64)>);

fn damage() -> BoxGen<Damage> {
    let bytes = gens::vec((gens::int(0usize..=10_000), gens::int(0u8..=255))).len(0..=3);
    let number = gens::option((gens::int(0usize..=4), gens::pick_from(NUMBERS.to_vec())));
    (edits(), bytes, number).boxed()
}

fn apply_damaged((edit, bytes, number): Damage) {
    let mut patch = edit.diff();
    if let Some((which, value)) = number {
        let text: Vec<&[u8]> = patch.split_inclusive(|&b| b == b'\n').collect();
        let header = String::from_utf8(text[2].to_vec()).unwrap();
        let mut fields: Vec<String> = header
            .split([' ', ',', '-', '+'])
            .filter(|f| f.parse::<u64>().is_ok())
            .map(str::to_owned)
            .collect();
        // One number, or both starts, which keeps the header consistent with itself.
        for i in if which < 4 { vec![which] } else { vec![0, 2] } {
            fields[i] = value.to_string();
        }
        let header = format!(
            "@@ -{},{} +{},{} @@\n",
            fields[0], fields[1], fields[2], fields[3]
        );
        patch = [text[0], text[1], header.as_bytes(), &text[3..].concat()].concat();
    }
    for (at, value) in bytes {
        let at = at % patch.len();
        patch[at] = value;
    }
    let before = files(&join(&edit.before()));
    let after = apply(&patch, &before);
    cover(after.is_ok(), "applied");
    cover(after.is_err(), "refused");
    let Ok(after) = after else {
        return;
    };
    let named = |path: &str| patch.windows(path.len()).any(|w| w == path.as_bytes());
    for (path, contents) in &after {
        assert!(
            before.get(path) == Some(contents) || named(path),
            "changed {path}, which the patch does not name"
        );
    }
}
