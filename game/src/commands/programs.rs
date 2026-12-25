//! Which lines start a program: the first arguments of a `command_prog`, in `mobprog2.c`.

/// An argument in the head of a program, as its file has it: `$n` of `ch=$n` is one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument<'a> {
    Number(i64),
    Text(&'a [u8]),
    /// A name without a value.
    Nothing,
}

/// The arguments that the head of a program has room for.
pub const MOST_WORDS: usize = 32;

/// Whether a line that begins with `word` starts a program with these arguments, and the place
/// of the argument that made it start, which the program gets as `$m`.
///
/// A program starts at every beginning of its word, before the game looks for a command: beside
/// a monster that hears `grovel`, `g` starts its program, and is only then get. There are three
/// forms: a word; a number and that many words, any of which will do; and `all`, a number and
/// that many words, for a line that begins them all. So `all, 0` hears every line.
///
/// `passed_over` gets the place of each argument that should be a word, or a number, and is not,
/// up to the one that decides.
pub fn starts_at(
    arguments: &[Argument],
    word: &[u8],
    mut passed_over: impl FnMut(usize),
) -> Option<usize> {
    let begun = |text: &[u8]| {
        let beginning = text.get(..word.len());
        beginning.is_some_and(|beginning| beginning.eq_ignore_ascii_case(word))
    };
    let places = |first: usize, count: i64| {
        let count = usize::try_from(count).unwrap_or(0);
        first..first.saturating_add(count).min(MOST_WORDS)
    };
    let mut text_at = |at: usize| match arguments.get(at) {
        Some(Argument::Text(text)) => Some(*text),
        _ => {
            passed_over(at);
            None
        }
    };
    match (arguments.first(), arguments.get(1)) {
        (Some(Argument::Number(count)), _) => {
            places(1, *count).find(|at| text_at(*at).is_some_and(begun))
        }
        (Some(Argument::Text(all)), second) if all.eq_ignore_ascii_case(b"all") => {
            let Some(Argument::Number(count)) = second else {
                passed_over(1);
                return None;
            };
            let begins_all = places(2, *count).all(|at| text_at(at).is_none_or(begun));
            begins_all.then_some(0)
        }
        _ => text_at(0).is_some_and(begun).then_some(0),
    }
}
