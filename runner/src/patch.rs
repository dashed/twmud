//! Strict application of unified diffs to in-memory files, on bytes (some sources
//! are latin-1, so nothing here assumes UTF-8 content).
//!
//! Stricter than patch(1): every hunk must match the file byte for byte at exactly
//! the line numbers it states, with no fuzz and no offset, or nothing is applied.
//! Supported: changes to existing files and new files (`--- /dev/null`).

use std::collections::BTreeMap;
use std::fmt;

/// File contents keyed by repository-relative path, e.g. `src/comm.c`.
pub type Files = BTreeMap<String, Vec<u8>>;

#[derive(Debug, PartialEq, Eq)]
pub struct PatchError {
    /// The file in the repository the failing part of the patch is about, if known.
    pub file: Option<String>,
    pub problem: String,
}

impl fmt::Display for PatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.file {
            Some(file) => write!(f, "{file}: {}", self.problem),
            None => f.write_str(&self.problem),
        }
    }
}

fn fail<T>(file: Option<&str>, problem: impl Into<String>) -> Result<T, PatchError> {
    Err(PatchError {
        file: file.map(str::to_owned),
        problem: problem.into(),
    })
}

#[derive(Debug)]
struct Hunk {
    header: String,
    old_start: usize,
    old_len: usize,
    new_start: usize,
    new_len: usize,
    /// Lines the file must contain (context and removals), with their line endings.
    old: Vec<Vec<u8>>,
    /// Lines that replace them (context and additions).
    new: Vec<Vec<u8>>,
}

#[derive(Debug)]
struct FileDiff {
    path: String,
    creates: bool,
    hunks: Vec<Hunk>,
}

/// Lines with their terminating `\n` kept, so "no newline at end of file" survives.
fn lines(bytes: &[u8]) -> Vec<&[u8]> {
    bytes.split_inclusive(|&b| b == b'\n').collect()
}

/// `a/src/x.c` or `b/src/x.c` (optionally followed by a tab and a timestamp) to
/// `src/x.c`; `None` for `/dev/null`.
fn diff_path(line: &[u8], prefix: &[u8]) -> Result<Option<String>, PatchError> {
    let rest = &line[prefix.len()..];
    let rest = rest.strip_suffix(b"\n").unwrap_or(rest);
    let rest = rest.split(|&b| b == b'\t').next().unwrap_or(rest);
    let Ok(path) = std::str::from_utf8(rest) else {
        return fail(None, "file name in the patch is not UTF-8");
    };
    if path == "/dev/null" {
        return Ok(None);
    }
    let Some((_, stripped)) = path.split_once('/') else {
        return fail(
            None,
            format!("file name {path:?} lacks the a/ or b/ prefix"),
        );
    };
    let safe = !stripped.is_empty()
        && !stripped.starts_with('/')
        && stripped
            .split('/')
            .all(|c| !c.is_empty() && c != "." && c != "..");
    if !safe {
        return fail(None, format!("unsafe file name {path:?}"));
    }
    Ok(Some(stripped.to_owned()))
}

/// `@@ -a[,b] +c[,d] @@`
fn hunk_header(line: &[u8]) -> Option<(usize, usize, usize, usize)> {
    let text = std::str::from_utf8(line).ok()?;
    let inner = text.strip_prefix("@@ -")?;
    let (ranges, _) = inner.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(usize, usize)> {
        match r.split_once(',') {
            Some((start, len)) => Some((start.parse().ok()?, len.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (a, b) = range(old)?;
    let (c, d) = range(new)?;
    Some((a, b, c, d))
}

fn parse(patch: &[u8]) -> Result<Vec<FileDiff>, PatchError> {
    let lines = lines(patch);
    let mut diffs = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        for unsupported in [
            &b"Binary files "[..],
            b"GIT binary patch",
            b"rename from ",
            b"copy from ",
            b"deleted file mode",
        ] {
            if line.starts_with(unsupported) {
                return fail(
                    None,
                    format!(
                        "unsupported diff line {:?}: only changes to files and new files are applied",
                        String::from_utf8_lossy(line.trim_ascii_end())
                    ),
                );
            }
        }
        if !line.starts_with(b"--- ") {
            i += 1; // commit message, `diff --git`, `index` and similar headers
            continue;
        }
        let Some(plus) = lines.get(i + 1).filter(|l| l.starts_with(b"+++ ")) else {
            return fail(None, "a `---` line is not followed by `+++`");
        };
        let old = diff_path(line, b"--- ")?;
        let Some(path) = diff_path(plus, b"+++ ")? else {
            return fail(old.as_deref(), "deleting files is not supported");
        };
        if old.as_ref().is_some_and(|o| *o != path) {
            return fail(Some(&path), "renaming files is not supported");
        }
        i += 2;

        let mut hunks = Vec::new();
        while let Some(line) = lines.get(i).filter(|l| l.starts_with(b"@@ ")) {
            let header = String::from_utf8_lossy(line.trim_ascii_end()).into_owned();
            let Some((old_start, old_len, new_start, new_len)) = hunk_header(line) else {
                return fail(Some(&path), format!("malformed hunk header {header}"));
            };
            i += 1;
            let mut hunk = Hunk {
                header,
                old_start,
                old_len,
                new_start,
                new_len,
                old: Vec::new(),
                new: Vec::new(),
            };
            // Which side(s) the previous line went to, for "\ No newline at end of file".
            let mut last = (false, false);
            while hunk.old.len() < old_len || hunk.new.len() < new_len {
                let Some(&line) = lines.get(i) else {
                    return fail(Some(&path), format!("hunk {} ends early", hunk.header));
                };
                let (kind, body) = (line[0], line[1..].to_vec());
                last = match kind {
                    b' ' => {
                        hunk.old.push(body.clone());
                        hunk.new.push(body);
                        (true, true)
                    }
                    b'-' => {
                        hunk.old.push(body);
                        (true, false)
                    }
                    b'+' => {
                        hunk.new.push(body);
                        (false, true)
                    }
                    b'\\' => {
                        strip_newline(&mut hunk, last);
                        last
                    }
                    _ => {
                        return fail(
                            Some(&path),
                            format!("unexpected line in hunk {}", hunk.header),
                        );
                    }
                };
                i += 1;
            }
            if lines.get(i).is_some_and(|l| l.starts_with(b"\\")) {
                strip_newline(&mut hunk, last);
                i += 1;
            }
            if hunk.old.len() != old_len || hunk.new.len() != new_len {
                return fail(
                    Some(&path),
                    format!("hunk {} has the wrong number of lines", hunk.header),
                );
            }
            hunks.push(hunk);
        }
        if hunks.is_empty() {
            return fail(Some(&path), "file diff has no hunks");
        }
        diffs.push(FileDiff {
            path,
            creates: old.is_none(),
            hunks,
        });
    }
    if diffs.is_empty() {
        return fail(None, "contains no file diffs");
    }
    Ok(diffs)
}

fn strip_newline(hunk: &mut Hunk, (old, new): (bool, bool)) {
    for (side, applies) in [(&mut hunk.old, old), (&mut hunk.new, new)] {
        if applies && let Some(line) = side.last_mut() {
            line.pop_if(|b| *b == b'\n');
        }
    }
}

/// Apply every hunk at exactly its stated position, or fail without a result.
fn apply_file(path: &str, original: &[u8], hunks: &[Hunk]) -> Result<Vec<u8>, PatchError> {
    let old_lines = lines(original);
    let mut out = Vec::with_capacity(original.len() + 1024);
    let mut cursor = 0; // old lines consumed so far
    let mut offset: isize = 0; // new line count minus old line count so far
    for hunk in hunks {
        // Index of the first old line the hunk covers; an empty old side means
        // "insert after line old_start".
        let at = if hunk.old_len == 0 {
            hunk.old_start
        } else {
            hunk.old_start.saturating_sub(1)
        };
        let new_at = if hunk.new_len == 0 {
            hunk.new_start
        } else {
            hunk.new_start.saturating_sub(1)
        };
        if (hunk.old_len > 0 && hunk.old_start == 0) || at < cursor {
            return fail(Some(path), format!("hunk {} is out of order", hunk.header));
        }
        // In i128, so that line numbers near usize::MAX cannot wrap.
        if new_at as i128 != at as i128 + offset as i128 {
            return fail(
                Some(path),
                format!("hunk {} has inconsistent line numbers", hunk.header),
            );
        }
        if at
            .checked_add(hunk.old.len())
            .is_none_or(|end| end > old_lines.len())
        {
            return fail(
                Some(path),
                format!(
                    "hunk {} reaches past the end of the file ({} lines)",
                    hunk.header,
                    old_lines.len()
                ),
            );
        }
        for (n, (want, have)) in hunk.old.iter().zip(&old_lines[at..]).enumerate() {
            if want.as_slice() != *have {
                return fail(
                    Some(path),
                    format!(
                        "hunk {} does not match at line {}: expected {:?}, found {:?}",
                        hunk.header,
                        at + n + 1,
                        String::from_utf8_lossy(want.trim_ascii_end()),
                        String::from_utf8_lossy(have.trim_ascii_end()),
                    ),
                );
            }
        }
        for line in &old_lines[cursor..at] {
            out.extend_from_slice(line);
        }
        for line in &hunk.new {
            out.extend_from_slice(line);
        }
        cursor = at + hunk.old.len();
        offset += hunk.new.len() as isize - hunk.old.len() as isize;
    }
    for line in &old_lines[cursor..] {
        out.extend_from_slice(line);
    }
    Ok(out)
}

/// Apply one patch to `files` and return the result. Pure: it reads and writes no
/// files. Every hunk must match exactly where it says; on any mismatch the error
/// names the file and the hunk, and nothing is returned.
pub fn apply(patch: &[u8], files: &Files) -> Result<Files, PatchError> {
    let mut changed = Files::new();
    for diff in parse(patch)? {
        let current = changed.get(&diff.path).or_else(|| files.get(&diff.path));
        let result = match (current, diff.creates) {
            (None, false) => {
                return fail(
                    Some(&diff.path),
                    "the patch changes this file, which is not among the build sources",
                );
            }
            (Some(_), true) => {
                return fail(
                    Some(&diff.path),
                    "the patch creates this file, but it already exists",
                );
            }
            (current, _) => apply_file(
                &diff.path,
                current.map_or(&[][..], Vec::as_slice),
                &diff.hunks,
            )?,
        };
        changed.insert(diff.path, result);
    }
    let mut out = files.clone();
    out.extend(changed);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(entries: &[(&str, &[u8])]) -> Files {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_vec()))
            .collect()
    }

    const SOURCE: &[u8] = b"one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

    #[test]
    fn applies_hunks_at_their_exact_lines() {
        let patch = b"diff --git a/src/x.c b/src/x.c\nindex 1..2 100644\n\
--- a/src/x.c\n+++ b/src/x.c\n\
@@ -1,3 +1,3 @@\n-one\n+ONE\n two\n three\n\
@@ -5,2 +5,3 @@\n five\n+five and a half\n six\n";
        let f = files(&[("src/x.c", SOURCE)]);
        let f = apply(patch, &f).unwrap();
        assert_eq!(
            f["src/x.c"],
            b"ONE\ntwo\nthree\nfour\nfive\nfive and a half\nsix\nseven\n"
        );
    }

    #[test]
    fn mismatch_names_the_file_and_changes_nothing() {
        // The second file's hunk does not match, so the first change must not land either.
        let patch = b"--- a/src/a.c\n+++ b/src/a.c\n@@ -1 +1 @@\n-one\n+1\n\
--- a/src/x.c\n+++ b/src/x.c\n@@ -2,1 +2,1 @@\n-TWO\n+2\n";
        let f = files(&[("src/a.c", b"one\n"), ("src/x.c", SOURCE)]);
        let before = f.clone();
        let err = apply(patch, &f).unwrap_err();
        assert_eq!(err.file.as_deref(), Some("src/x.c"));
        assert!(err.problem.contains("does not match at line 2"), "{err}");
        assert_eq!(f, before);
    }

    #[test]
    fn no_offset_or_fuzz() {
        // The right text, one line lower than the hunk says: patch(1) would apply
        // this with an offset; it must be refused.
        let shifted = b"--- a/src/x.c\n+++ b/src/x.c\n@@ -2,2 +2,2 @@\n three\n-four\n+4\n";
        let f = files(&[("src/x.c", SOURCE)]);
        assert!(apply(shifted, &f).is_err());
        // Whitespace differences are not ignored either.
        let spaced = b"--- a/src/x.c\n+++ b/src/x.c\n@@ -1,1 +1,1 @@\n-one \n+1\n";
        assert!(apply(spaced, &f).is_err());
        assert_eq!(f["src/x.c"], SOURCE);
    }

    #[test]
    fn huge_line_numbers_are_refused_without_overflow() {
        let patch = b"--- a/src/x.c\n+++ b/src/x.c\n\
            @@ -18446744073709551614,3 +18446744073709551614,5 @@\n one\n two\n three\n+a\n+b\n";
        let f = files(&[("src/x.c", SOURCE)]);
        assert!(apply(patch, &f).is_err());
        assert_eq!(f["src/x.c"], SOURCE);
    }

    #[test]
    fn latin1_bytes_and_missing_final_newline() {
        let source = b"caf\xe9\nend";
        let patch = b"--- a/src/l.c\n+++ b/src/l.c\n@@ -1,2 +1,2 @@\n caf\xe9\n-end\n\\ No newline at end of file\n+fin\xe9\n";
        let f = files(&[("src/l.c", source)]);
        let f = apply(patch, &f).unwrap();
        assert_eq!(f["src/l.c"], b"caf\xe9\nfin\xe9\n");
    }

    #[test]
    fn creates_new_files_but_not_over_existing_ones() {
        let patch = b"--- /dev/null\n+++ b/src/new.h\n@@ -0,0 +1,2 @@\n+#pragma once\n+int x;\n";
        let f = files(&[("src/x.c", SOURCE)]);
        let f = apply(patch, &f).unwrap();
        assert_eq!(f["src/new.h"], b"#pragma once\nint x;\n");
        let err = apply(patch, &f).unwrap_err();
        assert!(err.problem.contains("already exists"), "{err}");
    }

    #[test]
    fn refuses_unknown_files_unsafe_paths_and_deletions() {
        let f = files(&[("src/x.c", SOURCE)]);
        for (patch, expect) in [
            (
                &b"--- a/src/autorun\n+++ b/src/autorun\n@@ -1 +1 @@\n-a\n+b\n"[..],
                "not among the build sources",
            ),
            (
                b"--- a/../etc/passwd\n+++ b/../etc/passwd\n@@ -1 +1 @@\n-a\n+b\n",
                "unsafe file name",
            ),
            (
                b"--- a/src/x.c\n+++ /dev/null\n@@ -1,7 +0,0 @@\n-one\n",
                "deleting files",
            ),
            (b"just some text\n", "no file diffs"),
            (
                b"--- a/src/x.c\n+++ b/src/x.c\n@@ -1,2 +1,2 @@\n one\n",
                "ends early",
            ),
        ] {
            let err = apply(patch, &f).unwrap_err();
            assert!(err.to_string().contains(expect), "{err} / {expect}");
        }
        assert_eq!(f["src/x.c"], SOURCE);
    }
}
