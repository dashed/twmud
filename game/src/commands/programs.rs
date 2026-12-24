//! Which lines start a program: the first arguments of a `command_prog`, in `mobprog2.c`.

/// An argument in the head of a program, as its file has it: `$n` of `ch=$n` is one too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Argument<'a> {
    Number(i64),
    Text(&'a [u8]),
    /// A name without a value.
    Nothing,
}

/// Whether a line that begins with `word` starts a program with these arguments, and the place
/// of the argument that made it start, which the program gets as `$m`.
///
/// A program starts at every beginning of its word, before the game looks for a command: beside
/// a monster that hears `grovel`, `g` starts its program, and is only then get. There are three
/// forms: a word; a number and that many words, any of which will do; and `all`, a number and
/// that many words, for a line that begins them all. So `all, 0` hears every line.
pub fn starts_at(arguments: &[Argument], word: &[u8]) -> Option<usize> {
    let begun = |text: &[u8]| {
        let beginning = text.get(..word.len());
        beginning.is_some_and(|beginning| beginning.eq_ignore_ascii_case(word))
    };
    // What is not text among the words is passed over.
    let words = |first: usize, count: i64| {
        let count = usize::try_from(count).unwrap_or(0);
        let counted = arguments.iter().enumerate().skip(first).take(count);
        counted.filter_map(|(at, argument)| match argument {
            Argument::Text(text) => Some((at, *text)),
            _ => None,
        })
    };
    match *arguments {
        [Argument::Number(count), ..] => {
            let mut words = words(1, count);
            words.find(|(_, text)| begun(text)).map(|(at, _)| at)
        }
        [Argument::Text(all), ref rest @ ..] if all.eq_ignore_ascii_case(b"all") => {
            let Some(Argument::Number(count)) = rest.first() else {
                return None;
            };
            words(2, *count).all(|(_, text)| begun(text)).then_some(0)
        }
        [Argument::Text(text), ..] => begun(text).then_some(0),
        _ => None,
    }
}
