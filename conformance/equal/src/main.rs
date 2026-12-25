//! Cuts what a function of the C++ server needs out of the source, for a proof about it: the function,
//! the functions that it calls, and the types and variables that these name, each word for word as the
//! compiler reads it after the preprocessor.
//!
//! `cut EXPANDED OWN` reads what `g++ -E` made of a file that includes sources of the server, and
//! writes all that OWN, the file itself, needs of it, in C: Kani's compiler for C++ leaves out the
//! padding in a struct, and the one for C does not. So a class is a struct without its functions. See
//! conformance/equal.sh, which also checks that the cut does what the whole does.
//!
//! It stops when something would be left out that decides what the function does: a function without
//! a body, a variable that is defined elsewhere, or one that can change and of which OWN says nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::process::ExitCode;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Sign,
    /// A text, a character or a number.
    Value,
}

#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    /// Where it begins in the whole text.
    at: usize,
}

/// What a piece is to whoever names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Type,
    /// `struct X;`
    Announced,
    Function,
    /// Without a body.
    Declared,
    Constant,
    Variable,
    /// Only `extern`.
    Elsewhere,
}

/// One declaration or definition at the top of a file.
struct Piece<'a> {
    what: What,
    names: Vec<&'a str>,
    tokens: Vec<Token<'a>>,
    text: &'a str,
    file: &'a str,
}

/// All tokens, and for each stretch of the text the file that it is from.
fn tokens(text: &str) -> (Vec<Token<'_>>, Vec<(usize, &str)>) {
    let bytes = text.as_bytes();
    let (mut tokens, mut files) = (Vec::new(), Vec::new());
    let mut at = 0;
    let mut line_begins = true;
    while at < bytes.len() {
        let from = at;
        let byte = bytes[at];
        if byte.is_ascii_whitespace() {
            line_begins |= byte == b'\n';
            at += 1;
            continue;
        }
        if byte == b'#' && line_begins {
            let end = text[at..].find('\n').map_or(text.len(), |end| at + end);
            // `# 12 "fight.c" 2`
            if let Some(file) = text[at..end].split('"').nth(1) {
                files.push((end, file));
            }
            at = end;
            continue;
        }
        line_begins = false;
        let kind = if byte == b'"' || byte == b'\'' {
            at += 1;
            while bytes[at] != byte {
                at += if bytes[at] == b'\\' { 2 } else { 1 };
            }
            at += 1;
            Kind::Value
        } else if byte.is_ascii_alphanumeric() || byte == b'_' {
            while bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_' {
                at += 1;
            }
            match byte.is_ascii_digit() {
                true => Kind::Value,
                false => Kind::Word,
            }
        } else {
            at += text[at..].chars().next().map_or(1, char::len_utf8);
            Kind::Sign
        };
        let text = &text[from..at];
        tokens.push(Token {
            kind,
            text,
            at: from,
        });
    }
    (tokens, files)
}

const TYPES: [&str; 4] = ["struct", "class", "union", "enum"];

/// The names that this piece gives to something, and what that is. `None` for what no C function
/// needs, such as a template.
fn meaning<'a>(tokens: &[Token<'a>], body: bool) -> Option<(What, Vec<&'a str>)> {
    let is = |at: usize, text: &str| tokens.get(at).is_some_and(|token| token.text == text);
    let has = |text| tokens.iter().any(|token| token.text == text);
    if is(0, "template") || is(0, "namespace") || is(0, "using") {
        return None;
    }
    // `void *operator new[](size_t)`
    let before = tokens
        .iter()
        .take_while(|token| !["(", "{"].contains(&token.text));
    if before.into_iter().any(|token| token.text == "operator") {
        return None;
    }
    let mut names = Vec::new();
    let mut depth = 0;
    // Of a type: its name, and those of the values of an enum.
    let first = tokens
        .iter()
        .position(|token| TYPES.contains(&token.text))
        .filter(|at| tokens[..*at].iter().all(|token| token.kind == Kind::Word));
    let opens = tokens.iter().position(|token| token.text == "{");
    let call = tokens.iter().position(|token| token.text == "(");
    // `struct X {`, `struct {` or `struct X : Y {`, and not `struct X x = {` or `struct X f() {`.
    let defines = first.is_some_and(|at| is(at + 1, "{") || is(at + 2, "{") || is(at + 2, ":"));
    if let (Some(at), true) = (first, defines) {
        if tokens[at + 1].kind == Kind::Word {
            names.push(tokens[at + 1].text);
        }
        if tokens[at].text == "enum" {
            let mut fresh = true;
            for token in &tokens[opens? + 1..] {
                match token.text {
                    "}" => break,
                    "," => fresh = true,
                    text if fresh && token.kind == Kind::Word => {
                        names.push(text);
                        fresh = false;
                    }
                    _ => {}
                }
            }
        }
    }
    if let (Some(at), 3) = (first, tokens.len()) {
        return Some((What::Announced, vec![tokens[at + 1].text]));
    }
    // What is declared stands before one of these signs, outside of all braces.
    let mut declared = Vec::new();
    let mut value = false;
    for (at, token) in tokens.iter().enumerate() {
        let next = tokens.get(at + 1).map_or("", |next| next.text);
        match token.text {
            "{" => depth += 1,
            "}" => depth -= 1,
            "=" if depth == 0 => value = true,
            "," if depth == 0 => value = false,
            _ if depth > 0 || value || token.kind != Kind::Word => {}
            // In `typedef void (*name)(int)` only what stands behind the star is one.
            _ if next == "(" && is(at + 2, "*") => {}
            _ if next == ")" && !is(at - 1, "*") => {}
            text if ["(", "[", ";", ",", "=", ")"].contains(&next) => declared.push(text),
            _ => {}
        }
        // The rest are parameters and the body.
        if next == "(" && depth == 0 && !is(at + 2, "*") && token.kind == Kind::Word {
            break;
        }
    }
    names.extend(&declared);
    let what = if is(0, "typedef") {
        What::Type
    } else if body {
        What::Function
    } else if call.is_some_and(|call| !is(call + 1, "*"))
        && !defines
        && !tokens[..call?].iter().any(|token| token.text == "=")
    {
        What::Declared
    } else if declared.is_empty() || (defines && is(tokens.len() - 2, "}")) {
        What::Type
    } else if is(0, "extern") && !has("=") {
        What::Elsewhere
    } else if has("const") {
        What::Constant
    } else {
        What::Variable
    };
    Some((what, names))
}

/// Whether the brace behind these tokens is that of a function, `int f(int a = 1) {`, or of a namespace,
/// and not that of a type or of a value, `int a[] = {`.
fn begins_a_body(tokens: &[Token<'_>]) -> bool {
    let mut inside = 0;
    let mut calls = false;
    for token in tokens {
        match token.text {
            "(" => {
                calls = true;
                inside += 1;
            }
            ")" => inside -= 1,
            "=" if inside == 0 => return false,
            _ => {}
        }
    }
    calls
        || tokens
            .first()
            .is_some_and(|token| token.text == "namespace")
}

fn pieces(text: &str) -> Vec<Piece<'_>> {
    let (tokens, files) = tokens(text);
    let mut pieces = Vec::new();
    let mut from = 0;
    let mut depth = 0;
    let mut body = false;
    // How deep in `extern "C" {` we are, which says nothing about what is in it.
    let mut open = 0;
    let mut at = 0;
    while at < tokens.len() {
        let token = tokens[at];
        let begins = at == from;
        if begins && token.text == "extern" && tokens[at + 1].kind == Kind::Value {
            let block = tokens[at + 2].text == "{";
            open += usize::from(block);
            at += if block { 3 } else { 2 };
            from = at;
            continue;
        } else if begins && token.text == "}" && open > 0 {
            open -= 1;
            at += 1;
            from = at;
            continue;
        }
        let mut ends = false;
        match token.text {
            "{" | "(" | "[" => {
                if depth == 0 && token.text == "{" {
                    body = begins_a_body(&tokens[from..at]);
                }
                depth += 1;
            }
            "}" | ")" | "]" => {
                depth -= 1;
                ends = depth == 0 && token.text == "}" && body;
            }
            ";" => ends = depth == 0,
            _ => {}
        }
        at += 1;
        if !ends {
            continue;
        }
        let own = &tokens[from..at];
        let begin = own[0].at;
        if let Some((what, names)) = meaning(own, body) {
            let file = files.partition_point(|(file, _)| *file <= begin);
            pieces.push(Piece {
                what,
                names,
                tokens: own.to_vec(),
                text: &text[begin..token.at + token.text.len()],
                file: file.checked_sub(1).map_or("", |file| files[file].1),
            });
        }
        (from, body) = (at, false);
    }
    pieces
}

/// Whether a function has a variable that stays from one call to the next.
fn keeps(function: &Piece<'_>) -> bool {
    let body = function.tokens.iter().skip_while(|token| token.text != "{");
    let words: Vec<_> = body.map(|token| token.text).collect();
    let mut two = words.windows(2);
    two.any(|two| two[0] == "static" && two[1] != "const")
}

/// How C reads a number out of a class with `operator int() const`: by a function of this name.
fn as_int(class: &str) -> String {
    format!("{class}_as_int")
}

/// The body of `operator int() const` in this class.
fn number_in<'p, 'a>(piece: &'p Piece<'a>) -> Option<&'p [Token<'a>]> {
    let bodies = methods(piece).into_iter().map(|(_, body)| body);
    let is_it = |body: &Range<usize>| {
        words(&piece.tokens[..body.start]).ends_with(&["operator", "int", "(", ")", "const"])
    };
    bodies.filter(is_it).map(|body| &piece.tokens[body]).next()
}

/// What stands before the `.` or `->` at `at`: where `a(b)[c]->d` begins. What has no name before its
/// brackets, `(a)->d`, begins with them, as a cast can stand there.
fn begins_at(tokens: &[Token<'_>], mut at: usize) -> usize {
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    let opens = |closing: usize| {
        let mut depth = 0;
        (0..=closing).rev().find(|at| {
            depth += match text(*at) {
                ")" | "]" => 1,
                "(" | "[" => -1,
                _ => 0,
            };
            depth == 0
        })
    };
    while at > 0 {
        let mut begins = at - 1;
        if [")", "]"].contains(&text(begins)) {
            let Some(open) = opens(begins) else {
                return begins;
            };
            if text(begins) == "]" {
                at = open;
                continue;
            }
            let calls = open > 0
                && tokens[open - 1].kind == Kind::Word
                && !["return", "if", "while", "for", "switch", "sizeof", "else"]
                    .contains(&text(open - 1));
            if !calls {
                return open;
            }
            begins = open - 1;
        }
        at = match begins {
            1.. if text(begins - 1) == "." => begins - 1,
            2.. if text(begins - 2) == "-" && text(begins - 1) == ">" => begins - 2,
            _ => return begins,
        };
    }
    at
}

/// A function in which each member that is such a class is read by [`as_int`]. FIELDS says for each of
/// these members which class it is.
fn with_numbers(function: &str, fields: &BTreeMap<&str, &str>) -> String {
    let (tokens, _) = tokens(function);
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    // By the place in the text. What begins at the same one is written in this order.
    let mut added: Vec<(usize, String)> = Vec::new();
    let mut at = 1;
    while at < tokens.len() {
        let access = match text(at - 1) {
            "." => Some(at - 1),
            ">" if at > 1 && text(at - 2) == "-" => Some(at - 2),
            _ => None,
        };
        let class = fields.get(text(at));
        if let (Some(access), Some(class)) = (access, class) {
            if text(at + 1) == "." {
                // A member of the class itself, which only its friends name.
                at += 3;
                continue;
            }
            let begins = begins_at(&tokens, access);
            added.push((tokens[begins].at, format!("{}(&", as_int(class))));
            added.push((tokens[at].at + tokens[at].text.len(), ")".to_owned()));
        }
        at += 1;
    }
    added.sort_by_key(|(at, _)| *at);
    let (mut out, mut from) = (String::new(), 0);
    for (at, what) in added {
        out += &function[from..at];
        out += &what;
        from = at;
    }
    out + &function[from..]
}

/// How C calls a function of a class.
fn as_call(class: &str, method: &str) -> String {
    format!("{class}_{method}")
}

/// A function in which `a.b(c)` is `B_b(&a, c)` where METHODS says that `b` is of the class `B`, and
/// `a->b(c)` is `B_b(a, c)`. Which of them it calls comes to USED.
fn with_calls<'a>(
    function: &str,
    methods: &BTreeMap<&'a str, &'a str>,
    used: &mut BTreeSet<(&'a str, &'a str)>,
) -> String {
    let (tokens, _) = tokens(function);
    let text = |at: usize| tokens.get(at).map_or("", |token| token.text);
    // What goes, and what comes in its place. In `a.b().c()` that of `c` comes first at `a`.
    let mut changed: Vec<(Range<usize>, String)> = Vec::new();
    for at in (2..tokens.len()).rev() {
        let (access, taken) = match text(at - 1) {
            "." => (at - 1, "&"),
            ">" if text(at - 2) == "-" => (at - 2, ""),
            _ => continue,
        };
        let Some((method, class)) = methods.get_key_value(text(at)) else {
            continue;
        };
        if text(at + 1) != "(" {
            continue;
        }
        used.insert((class, method));
        let begins = tokens[begins_at(&tokens, access)].at;
        changed.push((
            begins..begins,
            format!("{}({taken}", as_call(class, method)),
        ));
        let arguments = if text(at + 2) == ")" { "" } else { ", " };
        changed.push((
            tokens[access].at..tokens[at + 1].at + 1,
            arguments.to_owned(),
        ));
    }
    changed.sort_by_key(|(old, _)| old.start);
    let (mut out, mut from) = (String::new(), 0);
    for (old, new) in changed {
        out += &function[from..old.start];
        out += &new;
        from = old.end;
    }
    out + &function[from..]
}

/// What stands before the body of a method, `long Value()`, as C has it: with whose it is.
fn before_the_body(class: &str, name: &str, before: &[Token<'_>]) -> Option<String> {
    let opens = before.iter().rposition(|token| token.text == name)? + 1;
    let closes = before.iter().rposition(|token| token.text == ")")?;
    let begins = before[..opens]
        .iter()
        .rposition(|token| [";", "}", "{", ":"].contains(&token.text))?;
    let comma = if closes == opens + 1 { "" } else { ", " };
    Some(format!(
        "OF_A_CLASS {} {}(struct {class} *self{comma}{})",
        words(&before[begins + 1..opens - 1]).join(" "),
        as_call(class, name),
        words(&before[opens + 1..closes]).join(" "),
    ))
}

/// A function without `throw()`, which in C++ says that nothing is thrown.
fn without_throw(function: &str) -> String {
    let (tokens, _) = tokens(function);
    let words = words(&tokens);
    match words
        .windows(3)
        .position(|three| three == ["throw", "(", ")"])
    {
        Some(at) => format!(
            "{}{}",
            &function[..tokens[at].at],
            &function[tokens[at + 2].at + 1..]
        ),
        None => function.to_owned(),
    }
}

/// A function in which `static_cast<T>(a)`, as in every `assert`, is `(T)(a)`.
fn with_casts(function: &str) -> String {
    let (tokens, _) = tokens(function);
    let (mut out, mut from) = (String::new(), 0);
    for (at, token) in tokens.iter().enumerate() {
        if token.text != "static_cast" {
            continue;
        }
        let begins = at + 1;
        let Some(length) = tokens[begins..].iter().position(|token| token.text == ">") else {
            continue;
        };
        let ends = &tokens[begins + length];
        out += &function[from..token.at];
        out += &format!("({})", &function[tokens[begins].at + 1..ends.at]);
        from = ends.at + 1;
    }
    out + &function[from..]
}

/// The body of a function of this class as that of one in C: a member is one of `self`.
fn of_self(piece: &Piece<'_>, body: &[Token<'_>]) -> String {
    let members: BTreeSet<&str> = members(piece).into_iter().map(|(_, name)| name).collect();
    let begin = piece.tokens[0].at;
    let mut out = String::new();
    for (at, token) in body.iter().enumerate() {
        let is_of_another = at > 0 && [".", ">"].contains(&body[at - 1].text);
        if members.contains(token.text) && !is_of_another {
            out += "self->";
        }
        // With what is between this one and the next.
        let ends = body
            .get(at + 1)
            .map_or(token.at + token.text.len(), |next| next.at);
        out += &piece.text[token.at - begin..ends - begin];
    }
    out
}

/// The members of a type, each with the word before it, which is its type if that is one word.
fn members<'a>(piece: &Piece<'a>) -> Vec<(&'a str, &'a str)> {
    let bodies = methods(piece);
    let is_outside = |at: &usize| !bodies.iter().any(|(_, body)| body.contains(at));
    let tokens = &piece.tokens;
    let ends = |at: &usize| [";", ",", "["].contains(&tokens[at + 1].text);
    let is_word = |at: usize| tokens[at].kind == Kind::Word;
    let names = (1..tokens.len() - 1).filter(|at| is_word(*at) && ends(at) && is_outside(at));
    names
        .map(|at| (tokens[at - 1].text, tokens[at].text))
        .collect()
}

/// How a piece uses a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// As a type of which it is enough to know that there is one: a member that is a pointer needs no
    /// more.
    Pointer,
    /// As the name of a member, or as a type or the size of one.
    Member,
    Call,
    Value,
}

impl Use {
    /// Whether what has this name can be meant. Members and parameters often have the name of a
    /// function, too. One that is missed is no danger: then the compiler does not know the name.
    fn can_be(self, what: What) -> bool {
        match what {
            What::Type | What::Announced | What::Constant => true,
            What::Function | What::Declared => self == Use::Call,
            What::Variable | What::Elsewhere => self != Use::Member,
        }
    }
}

/// The functions that are written out inside of a type: the name of each, and the tokens of its body.
/// A constructor has the name of its class, and an operator has none here.
fn methods<'a>(piece: &Piece<'a>) -> Vec<(Option<&'a str>, Range<usize>)> {
    let mut methods = Vec::new();
    if piece.what != What::Type {
        return methods;
    }
    let text = |at: usize| piece.tokens.get(at).map_or("", |token| token.text);
    let mut name = None;
    let (mut begins, mut inside) = (0, 0);
    for (at, token) in piece.tokens.iter().enumerate() {
        match token.text {
            "{" if inside > 0 || [")", "const"].contains(&text(at - 1)) => {
                if inside == 0 {
                    begins = at;
                }
                inside += 1;
            }
            "}" if inside > 0 => {
                inside -= 1;
                if inside == 0 {
                    methods.push((name, begins..at + 1));
                    name = None;
                }
            }
            "(" if inside == 0 && name.is_none() && at > 0 => {
                let named = piece.tokens[at - 1].kind == Kind::Word && text(at - 2) != "operator";
                name = named.then(|| text(at - 1));
            }
            ";" if inside == 0 => name = None,
            _ => {}
        }
    }
    methods
}

/// All that may be called where these tokens are, and each class of which something may come about there,
/// which calls its constructor. In `X *a` and `extern struct X a` nothing does.
fn may_call<'a>(tokens: &[Token<'a>]) -> Vec<&'a str> {
    let text = |at: Option<usize>| {
        at.and_then(|at| tokens.get(at))
            .map_or("", |token| token.text)
    };
    let is_elsewhere = |at: usize| {
        let before = at.checked_sub(1 + usize::from(TYPES.contains(&text(at.checked_sub(1)))));
        text(before) == "extern"
    };
    (0..tokens.len())
        .filter(|at| !["*", "&"].contains(&text(Some(at + 1))) && !is_elsewhere(*at))
        .map(|at| tokens[at].text)
        .collect()
}

/// What this piece uses. Of a type, only what the functions in it do that somebody calls.
fn needs<'a>(piece: &Piece<'a>, called: &BTreeSet<&str>) -> Vec<(&'a str, Use)> {
    let mut needs = Vec::new();
    let methods = methods(piece);
    if piece.what == What::Announced {
        return needs;
    }
    for (at, token) in piece.tokens.iter().enumerate() {
        let method = methods.iter().find(|(_, body)| body.contains(&at));
        if method.is_some_and(|(name, _)| name.is_some_and(|name| !called.contains(name))) {
            continue;
        }
        let before = at.checked_sub(1).map_or("", |at| piece.tokens[at].text);
        let next = piece.tokens.get(at + 1).map_or("", |next| next.text);
        // `a->b` are two signs.
        let member = before == "." || (before == ">" && at > 1 && piece.tokens[at - 2].text == "-");
        if token.kind == Kind::Word && !member {
            let used = match (method.is_some() || piece.what == What::Function, next) {
                (true, "(") => Use::Call,
                (true, _) => Use::Value,
                (false, "*" | "&") => Use::Pointer,
                (false, _) if piece.what == What::Type => Use::Member,
                (false, _) => Use::Value,
            };
            needs.push((token.text, used));
        }
    }
    needs
}

/// All pieces that those from OWN need, and for each the one that named it first.
struct Needed<'a> {
    pieces: BTreeSet<usize>,
    by: BTreeMap<usize, usize>,
    /// Types of which it is enough to know that there is one.
    announced: BTreeSet<(&'a str, &'a str)>,
}

fn close<'a>(
    pieces: &[Piece<'a>],
    named: &BTreeMap<&str, Vec<usize>>,
    own: &BTreeSet<usize>,
    called: &BTreeSet<&str>,
) -> Needed<'a> {
    let mut needed = Needed {
        pieces: own.clone(),
        by: BTreeMap::new(),
        announced: BTreeSet::new(),
    };
    let mut left: Vec<usize> = own.iter().copied().collect();
    while let Some(at) = left.pop() {
        for (name, used) in needs(&pieces[at], called) {
            for other in named.get(name).into_iter().flatten() {
                let piece = &pieces[*other];
                let first = piece.tokens[0].text;
                if !used.can_be(piece.what) {
                    continue;
                }
                let is_struct = piece.what == What::Announced
                    || (piece.what == What::Type && first != "typedef" && piece.names[0] == name);
                if used == Use::Pointer && is_struct {
                    needed.announced.insert((first, name));
                } else if needed.pieces.insert(*other) {
                    needed.by.insert(*other, at);
                    left.push(*other);
                }
            }
        }
    }
    needed
}

fn words<'a>(tokens: &[Token<'a>]) -> Vec<&'a str> {
    tokens.iter().map(|token| token.text).collect()
}

/// The piece as C has it: a class is a struct without its functions.
fn in_c(piece: &Piece<'_>) -> String {
    let mut out = String::new();
    let begin = piece.tokens[0].at;
    let of = |tokens: &[Token<'_>]| -> String {
        let (Some(first), Some(last)) = (tokens.first(), tokens.last()) else {
            return String::new();
        };
        piece.text[first.at - begin..last.at + last.text.len() - begin].to_owned()
    };
    if [What::Function, What::Declared].contains(&piece.what) {
        // C has no `int a = 1` among the parameters. A call without that one does not compile.
        let mut inside = 0;
        let mut from = 0;
        for (at, token) in piece.tokens.iter().enumerate() {
            match token.text {
                "{" if inside == 0 => break,
                "(" => inside += 1,
                "=" if inside == 1 => {
                    out += &of(&piece.tokens[from..at]);
                    from = piece.tokens.len();
                }
                "," | ")" => {
                    if from == piece.tokens.len() && inside == 1 {
                        from = at;
                    }
                    inside -= i32::from(token.text == ")");
                }
                _ => {}
            }
        }
        return out + &of(&piece.tokens[from..]);
    }
    if piece.what == What::Announced {
        return piece.text.replacen("class", "struct", 1);
    }
    let class = |token: &Token<'_>| ["struct", "class"].contains(&token.text);
    let opens = piece.tokens.iter().position(|token| token.text == "{");
    let (What::Type, Some(opens), Some(class)) =
        (piece.what, opens, piece.tokens.iter().position(class))
    else {
        return piece.text.to_owned();
    };
    out += &of(&piece.tokens[..class]);
    out += " struct ";
    out += &of(&piece.tokens[class + 1..=opens]);
    let mut from = opens + 1;
    let mut depth = 0;
    let mut is_function = false;
    for at in opens + 1..piece.tokens.len() {
        let next = piece.tokens.get(at + 1).map_or("", |next| next.text);
        let mut ends = false;
        match piece.tokens[at].text {
            "(" if depth == 0 && next != "*" => {
                is_function = true;
                depth += 1;
            }
            "{" | "(" | "[" => depth += 1,
            "}" if depth == 0 => {
                out += "\n";
                out += &of(&piece.tokens[at..]);
                break;
            }
            "}" | ")" | "]" => {
                depth -= 1;
                ends = depth == 0 && is_function && piece.tokens[at].text == "}";
            }
            ";" => ends = depth == 0,
            ":" if ["public", "private", "protected"].contains(&piece.tokens[at - 1].text) => {
                from = at + 1;
            }
            _ => {}
        }
        if ends {
            // A lone `;` is what stands behind a function.
            // What all of a class share is no part of any of them.
            if !is_function && at > from && piece.tokens[from].text != "static" {
                out += "\n    ";
                out += &of(&piece.tokens[from..=at]);
            }
            (from, is_function) = (at + 1, false);
        }
    }
    out
}

fn cut(text: &str, own: &str) -> Result<String, String> {
    let pieces = pieces(text);
    let mut named: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, piece) in pieces.iter().enumerate() {
        for name in &piece.names {
            named.entry(name).or_default().push(at);
        }
    }
    let from_own: BTreeSet<usize> = (0..pieces.len())
        .filter(|at| pieces[*at].file == own)
        .collect();
    if from_own.is_empty() {
        return Err(format!("nothing in the text is from {own}"));
    }
    let said: BTreeSet<&str> = from_own
        .iter()
        .flat_map(|at| words(&pieces[*at].tokens))
        .collect();
    // Whatever is named in a function that is needed may be called there.
    let mut called = BTreeSet::new();
    let needed = loop {
        let needed = close(&pieces, &named, &from_own, &called);
        let mut now = BTreeSet::new();
        for piece in needed.pieces.iter().map(|at| &pieces[*at]) {
            let comes_about = piece.names.iter().any(|name| called.contains(name));
            match piece.what {
                What::Function | What::Variable | What::Constant => {
                    now.extend(may_call(&piece.tokens));
                }
                // And with it whatever it has.
                What::Type if comes_about => {
                    now.extend(members(piece).into_iter().map(|(class, _)| class));
                }
                _ => {}
            }
            for (name, body) in methods(piece) {
                if name.is_none_or(|name| called.contains(name)) {
                    now.extend(may_call(&piece.tokens[body]));
                }
            }
        }
        if now == called {
            break needed;
        }
        called = now;
    };
    let Needed {
        pieces: wanted,
        by,
        announced,
    } = needed;
    let mut wrong = Vec::new();
    for at in &wanted {
        let piece = &pieces[*at];
        let has = |what: &[What]| {
            let all = piece.names.iter().flat_map(|name| &named[name]);
            all.into_iter().any(|at| what.contains(&pieces[*at].what))
        };
        let name = piece.names.first().unwrap_or(&"");
        let file = piece.file.rsplit('/').next().unwrap_or("");
        let mut way = String::new();
        let mut from = by.get(at);
        while let Some(at) = from {
            way += &format!(", for {}", pieces[*at].names.first().unwrap_or(&""));
            from = by.get(at);
        }
        match piece.what {
            // Kani's own, such as a function of which it knows only that it is one.
            What::Declared if name.starts_with("__CPROVER_") => {}
            What::Declared if !has(&[What::Function]) => {
                wrong.push(format!(
                    "{name}: a function without a body, from {file}{way}"
                ));
            }
            What::Elsewhere if !has(&[What::Constant, What::Variable]) => {
                wrong.push(format!(
                    "{name}: a variable of another file, from {file}{way}"
                ));
            }
            What::Function if keeps(piece) => {
                wrong.push(format!(
                    "{name}: has a static variable, so it matters what was before{way}"
                ));
            }
            What::Variable if !said.contains(name) => {
                wrong.push(format!(
                    "{name}: can change, and {own} does not say to what{way}"
                ));
            }
            _ => {}
        }
    }
    if !wrong.is_empty() {
        return Err(wrong.join("\n"));
    }
    // In C++ the name of a type is enough, without `struct`.
    let mut types: BTreeSet<&str> = announced.iter().map(|(_, name)| *name).collect();
    for piece in wanted.iter().map(|at| &pieces[*at]) {
        let mut tokens = piece.tokens.windows(3);
        if piece.what == What::Type
            && let Some([_, name, _]) = tokens
                .find(|three| ["struct", "class"].contains(&three[0].text) && three[2].text == "{")
        {
            types.insert(name.text);
        }
    }
    let mut out = String::from("#include <stdbool.h>\n");
    // What NULL is to g++.
    out += "#ifndef __cplusplus\n#define __null 0\n#endif\n";
    // What stands inside of a class is `inline` without saying so.
    out += "#ifdef __cplusplus\n#define OF_A_CLASS inline\n#else\n#define OF_A_CLASS\n#endif\n";
    for name in types {
        out += &format!("typedef struct {name} {name};\n");
    }
    let types = || {
        let wanted = wanted.iter().map(|at| &pieces[*at]);
        wanted.filter(|piece| piece.what == What::Type)
    };
    let numbers: BTreeMap<&str, &[Token<'_>]> = types()
        .filter_map(|piece| Some((*piece.names.first()?, number_in(piece)?)))
        .collect();
    let fields: BTreeMap<&str, &str> = types()
        .flat_map(members)
        .filter(|(class, _)| numbers.contains_key(class))
        .map(|(class, field)| (field, class))
        .collect();
    // Of each function that a class has, and that may be called, which class it is of, and its body.
    let mut bodies = BTreeMap::new();
    let mut of_two = BTreeSet::new();
    for piece in types() {
        for (name, body) in methods(piece) {
            let is_called = |name: &&str| called.contains(name) && !piece.names.contains(name);
            let Some(name) = name.filter(is_called) else {
                continue;
            };
            if bodies.insert(name, (piece, body)).is_some() {
                of_two.insert(name);
            }
        }
    }
    // Which one is meant needs the types of all that is called. So far no pair does.
    bodies.retain(|name, _| !of_two.contains(name));
    let classes: BTreeMap<&str, &str> = bodies
        .iter()
        .map(|(name, (piece, _))| (*name, piece.names[0]))
        .collect();
    let mut used = BTreeSet::new();
    let functions: BTreeMap<usize, String> = wanted
        .iter()
        .filter(|at| pieces[**at].what == What::Function)
        .map(|at| {
            let text = with_numbers(&with_casts(&in_c(&pieces[*at])), &fields);
            (*at, with_calls(&text, &classes, &mut used))
        })
        .collect();
    // They call each other, too.
    let mut in_classes: BTreeMap<(&str, &str), String> = BTreeMap::new();
    while let Some(one) = used.iter().find(|one| !in_classes.contains_key(one)) {
        let one = *one;
        let (piece, body) = &bodies[one.1];
        let before = before_the_body(one.0, one.1, &piece.tokens[..body.start])
            .ok_or_else(|| format!("{}::{}: cannot be read", one.0, one.1))?;
        let body = of_self(piece, &piece.tokens[body.clone()]);
        let text = with_numbers(&format!("{before}\n{body}"), &fields);
        in_classes.insert(one, with_calls(&text, &classes, &mut used));
    }
    for at in &wanted {
        let piece = &pieces[*at];
        let text = functions.get(at).cloned();
        let text = text.unwrap_or_else(|| in_c(piece));
        let text = match piece.what {
            What::Function | What::Declared => without_throw(&text),
            _ => text,
        };
        out += &format!("\n// {}\n{text}\n", piece.file);
        let class = piece.names.first().filter(|_| piece.what == What::Type);
        let Some(class) = class else {
            continue;
        };
        if let Some(body) = numbers.get(class) {
            let body = of_self(piece, body);
            let name = as_int(class);
            out += &format!("\nint {name}(const struct {class} *self)\n{body}\n");
        }
        for (_, text) in in_classes.iter().filter(|((of, _), _)| of == class) {
            out += &format!("\n{text}\n");
        }
    }
    Ok(out)
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [expanded, own] = &arguments[..] else {
        eprintln!("usage: cut EXPANDED OWN");
        return ExitCode::FAILURE;
    };
    let text = match std::fs::read(expanded) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{expanded}: {error}");
            return ExitCode::FAILURE;
        }
    };
    match cut(&String::from_utf8_lossy(&text), own) {
        Ok(cut) => {
            print!("{cut}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
