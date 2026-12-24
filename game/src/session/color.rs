//! Colors in a text: `$CR` and so on, `format_string` in `comm.c`.

const NORMAL: &str = "\x1b[0m";

/// The text as a client gets it. `$C` and a letter is a color, and `$c` and a letter one behind
/// the text; both are left out for whoever sees none, and a letter that is no color always. `$$`
/// is one `$`, and any other `$` stays.
pub fn colored(text: &[u8], sees: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut rest = text.iter().copied();
    while let Some(byte) = rest.next() {
        if byte != b'$' {
            out.push(byte);
            continue;
        }
        match rest.next() {
            Some(b'$') => out.push(b'$'),
            Some(plane @ (b'C' | b'c')) => {
                let letter = rest.next();
                if let Some(code) = letter
                    .and_then(|letter| code(plane, letter))
                    .filter(|_| sees)
                {
                    out.extend(code.bytes());
                }
            }
            other => out.extend([Some(b'$'), other].into_iter().flatten()),
        }
    }
    if sees {
        out.extend(NORMAL.bytes());
    }
    out
}

fn code(plane: u8, letter: u8) -> Option<&'static str> {
    Some(match (plane, letter) {
        (b'C', b'K' | b'k') => "\x1b[30m",
        (b'C', b'R') => "\x1b[31;1m",
        (b'C', b'r') => "\x1b[31m",
        (b'C', b'G') => "\x1b[32;1m",
        (b'C', b'g') => "\x1b[32m",
        (b'C', b'Y') => "\x1b[33;1m",
        (b'C', b'y') => "\x1b[33m",
        (b'C', b'B') => "\x1b[34;1m",
        (b'C', b'b') => "\x1b[34m",
        (b'C', b'M') => "\x1b[35;1m",
        (b'C', b'm') => "\x1b[35m",
        (b'C', b'C') => "\x1b[36;1m",
        (b'C', b'c') => "\x1b[36m",
        // The capital letter is the darker one.
        (b'C', b'W') => "\x1b[37m",
        (b'C', b'w') => "\x1b[37;1m",
        (b'C', b'N') => NORMAL,
        (b'c', b'k') => "\x1b[40m",
        (b'c', b'r') => "\x1b[41m",
        (b'c', b'g') => "\x1b[42m",
        (b'c', b'y') => "\x1b[43m",
        (b'c', b'b') => "\x1b[44m",
        (b'c', b'm') => "\x1b[45m",
        (b'c', b'c') => "\x1b[46m",
        (b'c', b'w') => "\x1b[47m",
        _ => return None,
    })
}
