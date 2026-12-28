//! `do_calculate` in act.other.c uses the expression language of `mpset` in mobcmd.c.
//! An operator takes everything to its right. A function, a named constant and a conditional
//! in that place give the answer themselves, even when there was something to their left.

use crate::commands::only_a_number;
use crate::telling::{Connections, Telling};
use crate::world::live::CharacterId;

/// `MVarMath` rounds to a float, both for the player who asks and for a monster
/// writing the result to a variable.
pub(crate) fn evaluated(game: &mut impl Connections, who: CharacterId, expression: &[u8]) -> f32 {
    let expression: Vec<_> = expression
        .iter()
        .copied()
        .filter(|byte| *byte != b' ')
        .collect();
    let mut tell = |message: &[u8]| game.tell(who, message);
    eval(&mut tell, 1, b"0", b'+', &expression) as f32
}

pub fn calculate(game: &mut impl Connections, who: CharacterId, argument: &[u8]) {
    if argument.iter().all(|byte| *byte == b' ') {
        return game.tell(who, "You must type in an expression to calculate.\n\r");
    }
    let answer = evaluated(game, who, argument);
    let printed = if answer.is_nan() && answer.is_sign_negative() {
        "-nan".to_owned()
    } else if answer.is_nan() {
        "nan".to_owned()
    } else {
        format!("{answer:.6}")
    };
    let number = printed.trim_end_matches('0').trim_end_matches('.');
    game.tell(who, &format!("The result is: {number}\n\r"));
}

// is_number accepts a dot by itself, which atof reads as zero.
fn number(word: &[u8]) -> Option<f64> {
    only_a_number(word)?;
    Some(str::from_utf8(word).ok()?.parse().unwrap_or_default())
}

// Find the end of a pair of parentheses, or the second arm of a conditional.
fn boundary(text: &[u8], wanted: u8) -> Option<usize> {
    let mut level = 0_isize;
    for (place, byte) in text.iter().enumerate() {
        if *byte == wanted && level == 0 {
            return Some(place);
        }
        match byte {
            b'(' => level += 1,
            b')' => level -= 1,
            _ => {}
        }
    }
    None
}

fn eval(tell: &mut impl FnMut(&[u8]), depth: u8, left: &[u8], operator: u8, right: &[u8]) -> f64 {
    if depth > 40 {
        tell(b"ERROR: MVarEval has recurssively executed WAY too many times...aborting\n\r");
        return 0.0;
    }
    if left.is_empty() {
        return eval(tell, depth + 1, b"0", b'+', right);
    }
    let lhs = number(left).unwrap_or_else(|| eval(tell, depth + 1, b"0", b'+', left));
    if right.is_empty() {
        return lhs;
    }
    if let Some(rhs) = number(right) {
        return apply(tell, lhs, operator, rhs);
    }

    let (first, rest) = if let Some(after) = right.strip_prefix(b"(") {
        if let Some(end) = boundary(after, b')') {
            (&after[..end], &after[end + 1..])
        } else {
            tell(
                &[
                    b"No ending parentheses found in ".as_slice(),
                    right,
                    b"\n\r",
                ]
                .concat(),
            );
            (after, &[][..])
        }
    } else if right
        .get(..3)
        .is_some_and(|word| word.eq_ignore_ascii_case(b"sin") || word.eq_ignore_ascii_case(b"cos"))
    {
        let sine = right[..3].eq_ignore_ascii_case(b"sin");
        let Some(after) = right[3..].strip_prefix(b"(") else {
            tell(if sine {
                b"SIN must be followed by a pair of ()'s\n\r"
            } else {
                b"COS must be followed by a pair of ()'s\n\r"
            });
            return lhs;
        };
        let Some(end) = boundary(after, b')') else {
            let start: &[u8] = if sine {
                b"No ending parentheses found in SIN function: "
            } else {
                b"No ending parenthese found in COS function: "
            };
            tell(&[start, after, b"\n\r"].concat());
            return lhs;
        };
        // MVarEval gives up its own level before evaluating the argument of a function.
        let angle = eval(tell, depth, b"0", b'+', &after[..end]);
        return if sine { angle.sin() } else { angle.cos() };
    } else if let Some(end) = right.iter().position(|byte| b"+-*/&^|=".contains(byte)) {
        right.split_at(end)
    } else if right.eq_ignore_ascii_case(b"pi") {
        // Keep the precision of the two constants in mobcmd.c.
        return 31_415_926_535.0 / 10_000_000_000.0;
    } else if right.eq_ignore_ascii_case(b"e") {
        return 27_182_818_284.0 / 10_000_000_000.0;
    } else {
        tell(&[b"Non-Number or opr: ".as_slice(), right, b"\n\r"].concat());
        return lhs;
    };

    let rhs = match rest {
        [] => eval(tell, depth + 1, b"0", b'+', first),
        [b'?', arms @ ..] => {
            let Some(colon) = boundary(arms, b':').filter(|end| end + 1 < arms.len()) else {
                tell(b"Syntax error in MVarEval: No ':' with '?' operator.\n\r");
                return lhs;
            };
            let condition = eval(tell, depth + 1, b"0", b'+', first);
            let arm = if condition != 0.0 {
                &arms[..colon]
            } else {
                &arms[colon + 1..]
            };
            return eval(tell, depth + 1, b"0", b'+', arm);
        }
        [next, tail @ ..] => eval(tell, depth + 1, first, *next, tail),
    };
    apply(tell, lhs, operator, rhs)
}

fn apply(tell: &mut impl FnMut(&[u8]), lhs: f64, operator: u8, rhs: f64) -> f64 {
    match operator {
        b'+' => lhs + rhs,
        b'-' => lhs - rhs,
        b'*' => lhs * rhs,
        b'/' => lhs / if rhs == 0.0 { 0.00000000001 } else { rhs },
        b'&' => ((lhs as i64) & (rhs as i64)) as f64,
        b'|' => ((lhs as i64) | (rhs as i64)) as f64,
        b'^' => lhs.powf(rhs),
        b'%' => (lhs as i64).checked_rem(rhs as i64).unwrap_or_default() as f64,
        b'=' => f64::from(u8::from(lhs == rhs)),
        _ => {
            tell(
                &[
                    b"Illegal operator in MVarEval: ".as_slice(),
                    &[operator],
                    b"\n\r",
                ]
                .concat(),
            );
            0.0
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// All eight-byte expressions, including a conditional inside an arm of another.
    fn separators(find: impl Fn(&[u8], u8) -> Option<usize>) {
        let text: [u8; 8] = kani::any();
        let wanted = if kani::any() { b':' } else { b')' };
        let mut opens = 0_u8;
        let mut closes = 0_u8;
        let mut expected = None;
        for (i, byte) in text.iter().enumerate() {
            if *byte == wanted && opens == closes && expected.is_none() {
                expected = Some(i);
            }
            opens += u8::from(*byte == b'(');
            closes += u8::from(*byte == b')');
        }
        kani::cover!(
            wanted == b':' && text[0] == b'(' && text[1] == b':' && expected == Some(3),
            "an inner colon"
        );
        kani::cover!(wanted == b')' && expected == Some(7), "only at the end");
        kani::cover!(
            opens > closes && expected.is_none(),
            "an unfinished expression"
        );
        assert!(find(&text, wanted) == expected);
    }

    #[kani::proof]
    #[kani::unwind(10)]
    fn the_first_separator_outside_parentheses() {
        separators(boundary);
    }

    #[kani::proof]
    #[kani::should_panic]
    #[kani::unwind(10)]
    fn an_inner_separator_is_noticed() {
        separators(|text, wanted| text.iter().position(|byte| *byte == wanted));
    }
}
