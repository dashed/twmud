//! What the C++ server writes into its log for each thing that is wrong with a program.

use game::program::{Block, Builtin, Kind, Mismatch, Wrong, old};

/// What the server has written.
pub struct Log<'a> {
    pub lines: &'a [String],
    /// How a line ends that says whose program it is.
    pub whose: &'a str,
}

/// A line of the server, with `*` for anything.
fn is_like(pattern: &str, line: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = line.strip_prefix(parts.next().unwrap()) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    let Some((last, middle)) = parts.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        let Some((_, behind)) = rest.split_once(part) else {
            return false;
        };
        rest = behind;
    }
    rest.ends_with(last)
}

impl Log<'_> {
    /// A line of a program that runs: it ends with whose program that is.
    fn has(&self, place: usize, pattern: &str) -> bool {
        let line = self
            .lines
            .get(place)
            .and_then(|line| line.strip_suffix(self.whose));
        line.is_some_and(|line| is_like(pattern, line))
    }

    fn bare(&self, place: usize, pattern: &str) -> bool {
        self.lines
            .get(place)
            .is_some_and(|line| is_like(pattern, line))
    }

    /// How many lines the server has written for this, or none if they are other ones.
    fn all(&self, patterns: &[&str]) -> Option<usize> {
        let mut patterns_ = patterns.iter().enumerate();
        let fits = patterns_.all(|(place, pattern)| self.has(place, pattern));
        fits.then_some(patterns.len())
    }

    fn one_of(&self, patterns: &[&str]) -> Option<usize> {
        patterns
            .iter()
            .any(|pattern| self.has(0, pattern))
            .then_some(1)
    }

    fn one_bare(&self, patterns: &[&str]) -> Option<usize> {
        patterns
            .iter()
            .any(|pattern| self.bare(0, pattern))
            .then_some(1)
    }

    pub fn said(&self, text: &str) -> Option<usize> {
        let line = self.lines.first()?.strip_suffix(self.whose)?;
        (line == text).then_some(1)
    }

    pub fn complains(&self, wrong: &Wrong) -> Option<usize> {
        match wrong {
            Wrong::Nonsense(_) => self.all(&["Illegal syntax: *"]),
            Wrong::Expected(_) => self.one_of(&[
                "No ()'s found for if statement found! (*)",
                "No if code body found! (*)",
                "No else code body found! (*)",
                "No ()'s found for bracketed statement! (*)",
                "No bracketed code body found in *! (*)",
                "No function args found! (*, *)",
                // `[` without a line of its own for the commands
                "'[' expected in GetBtwChars (function *), but instead got '*'",
            ]),
            Wrong::Unbalanced(open, close) => self.all(&[&format!("Mis-matched {open}{close}'s*")]),
            Wrong::Unreadable { .. } => self.all(&[
                "Invalid syntax in evaluate (*): \"*",
                "error caused by \"*\"",
            ]),
            Wrong::NoVariable(_) | Wrong::NoName => {
                self.all(&["No variable name was found in assignment (*)"])
            }
            Wrong::Taken(_) => self.all(&["Illegal attempt to assign a function (*) a value (*)"]),
            Wrong::NothingBehind(_) => self.all(&["Expecting rhs, but got none! (*)"]),
            Wrong::TooMany(_) => self.all(&["Too many arguments for * (*)"]),
            Wrong::TooFew { wanted, got } => {
                let line = format!("Function * expected {wanted} args, and got only {got}");
                self.all(&[&line])
            }
            Wrong::Arguments(builtin) => {
                self.all(&[&format!("'{}' function *argument* (*)", builtin.name())])
            }
            Wrong::Kinds(builtin, kinds) => self.kinds(*builtin, kinds),
            Wrong::BlockArguments(block) => self.all(&[&format!(
                "'{}' function uses *argument* (*)",
                called(*block)
            )]),
            Wrong::BlockKinds(block, kinds) => self.kinds_of_block(*block, kinds),
            Wrong::NoText { .. } => self.all(&["'MakeString' provided w/ illegal syntax:*"]),
            Wrong::HeadKind(place, kind) => self.head(*place, *kind),
            Wrong::Mismatch(why) => self.mismatch(why),
            Wrong::NotNegative(kind) => {
                let line = format!("Wrong type in negation operator: {} (*)", *kind as i32);
                self.all(&[&line])
            }
            Wrong::Nobody => self.all(&["No mob_parent found in literal (*)"]),
            Wrong::NoOwner => self.one_of(&[
                "No parent found in 'GetVar'",
                "Parent not found in 'SetVar'",
            ]),
            Wrong::NamelessVariable => self.all(&["Must supply a variable name in 'SetVar' (*)"]),
            Wrong::NobodyFor(Block::DoAt) => self.all(&["No mob parent found in 'DoAt' function."]),
            Wrong::NobodyFor(Block::DoWith) => self.all(&["'DoWith' supplied w/ NULL mob (*)"]),
            Wrong::NobodyFor(_) => self.all(&["Mob passed in 'ForEachMobInGroup' is NULL (*)"]),
            Wrong::NoRoomFor(Block::DoAt) => self.all(&["Couldn't find room for 'DoAt' function."]),
            Wrong::NoRoomFor(block) => {
                self.all(&[&format!("Room passed in '{}' is NULL (*)", block.name())])
            }
            Wrong::NoDirection(number) => self.one_of(&[
                &format!("Illegal value for door dir in 'GetFlags': {number}"),
                &format!("Illegal value for door dir in 'SetFlags': {number}"),
                "Dir passed in 'ForEachMobInDir' should be from 0-* (*)",
            ]),
            Wrong::NoDoor(number) => {
                self.all(&[&format!("No door there for 'SetFlags': {number}")])
            }
            Wrong::UnknownFlags(name) => {
                let name = String::from_utf8_lossy(name);
                self.all(&[&format!("Illegal value for flag type *, '{name}'")])
            }
            Wrong::UnknownFlagNumber(number) => {
                self.all(&[&format!("Illegal value for flag type *, {number}")])
            }
            Wrong::TooMuchOrLittle { what, asked, gets } => self.all(&[&format!(
                "'SetFlags' gives * {gets} {what} and not {asked} (*)"
            )]),
            Wrong::NoHome(number) => self.all(&[&format!(
                "'SetFlags' leaves the home of *, as room {number} is none (*)"
            )]),
            Wrong::OwnedFlag(name) => self.all(&[&format!(
                "'SetFlags' leaves the flag '{name}' of * as it is (*)"
            )]),
            Wrong::Fixed => self.one_of(&[
                "Cannot set levels yet!",
                "Cannot set max HP's yet!",
                "Cannot set max Mana yet!",
                "Cannot increase experience yet!",
            ]),
            Wrong::UnknownTime => self.all(&[
                "Illegal string for 'GetTime'",
                "Supposed to be Hour, Day, Month, or Year",
            ]),
            Wrong::OnAPlayer => self.all(&["Illegal use of SetName on a player"]),
            Wrong::NegativeLength => self.one_of(&[
                "'Left' length argument was negative! (*)",
                "'Right' length argument was negative! (*)",
            ]),
            Wrong::NegativePart => self.all(&["'Mid' called w/ incorrect args: *, * (*)"]),
            Wrong::BeyondTheEnd => self.all(&["Overflow in 'Mid' function (*)"]),
            Wrong::TooManyRounds => self.all(&["Over 10000 iterations on a while loop! *"]),
            Wrong::TooManySteps => {
                self.one_bare(&["A program and what it started did 100000 steps: they end*"])
            }
            Wrong::TooDeep => self.one_bare(&["40 programs run inside each other: no more*"]),
            Wrong::TooManyLevels => {
                self.one_bare(&["Parts of programs are 100 deep inside each other: no more*"])
            }
            // Only said when a script is read, or in no way of the server.
            Wrong::Head
            | Wrong::Empty
            | Wrong::Odd(_)
            | Wrong::UnknownOperator(_)
            | Wrong::NoConstant(_) => None,
        }
    }

    fn kinds(&self, builtin: Builtin, kinds: &[Kind]) -> Option<usize> {
        // It says another name.
        let name = if builtin == Builtin::Str {
            "Val"
        } else {
            builtin.name()
        };
        let kinds: Vec<String> = kinds
            .iter()
            .map(|kind| (*kind as i32).to_string())
            .collect();
        let line = |separator: &str, count: usize| {
            let kinds = kinds[..count.min(kinds.len())].join(separator);
            format!("'{name}' supplied w/ * type*: {kinds}* (*)")
        };
        // Some lines say only what the first of them are.
        let count = match builtin {
            Builtin::SetVar => 2,
            Builtin::GetFlags if self.has(0, "'GetFlags' supplied w/ wrong types*") => 2,
            Builtin::SetFlags if self.has(0, "'SetFlags' supplied w/ wrong types*") => 3,
            _ => kinds.len(),
        };
        if !self.has(0, &line(", ", count)) && !self.has(0, &line(" ", count)) {
            return None;
        }
        let without = [
            "'GetFlags' supplied w/ wrong types*",
            "'SetFlags' supplied w/ wrong types*",
        ];
        let explains = SAYS_WHAT_IT_WANTS.contains(&builtin)
            && !without.iter().any(|pattern| self.has(0, pattern));
        if !explains {
            return Some(1);
        }
        self.has(1, "Should be*").then_some(2)
    }

    fn kinds_of_block(&self, block: Block, kinds: &[Kind]) -> Option<usize> {
        let kinds: Vec<String> = kinds
            .iter()
            .map(|kind| (*kind as i32).to_string())
            .collect();
        let name = block.name();
        let line = format!(
            "'{name}' supplied w/ illegal type*: {}* (*)",
            kinds.join(", ")
        );
        if !self.has(0, &line) {
            return None;
        }
        if matches!(block, Block::DoAt | Block::DoWith | Block::MakeString) {
            return Some(1);
        }
        self.has(1, "Should be: *").then_some(2)
    }

    fn head(&self, place: usize, kind: Kind) -> Option<usize> {
        let (kind, place) = (kind as i32, place + 1);
        let lines = [
            format!("* - Wrong argument type in *_prog: {kind} (arg {place})"),
            format!("* - *rgument type in *_prog: {kind}"),
            format!("Mob * - Error in greet_prog / all_greet_prog - wrong type of arg: {kind}"),
            format!("Mob * - Error in reading weather prog. Wrong argument type: {kind}"),
            format!("Mob * - Invalid type in fight_prog: {kind}"),
            format!("Obj * - Invalid argument type in fight_prog: {kind} (*)"),
            format!("Mob * - Improper type for object name in give_prog: {kind} (Arg #1)"),
        ];
        if lines.iter().any(|line| self.bare(0, line)) {
            return Some(1);
        }
        let given = "Mob * - Improper type for object name in give_prog: * (Arg #*)";
        (self.bare(0, given) && self.bare(1, "Syntax: *") && self.bare(2, "Given: *")).then_some(3)
    }

    fn mismatch(&self, why: &Mismatch) -> Option<usize> {
        match why {
            Mismatch::NoSum(..) => self.one_bare(&["Improper types in Variable Add"]),
            Mismatch::NotComparable(a, b) => {
                let (a, b) = (*a as i32, *b as i32);
                self.one_bare(&[&format!(
                    "Incompatible types in Variable Compare: * - {a}, * - {b}"
                )])
            }
            Mismatch::NoNumbers(a, b) => {
                let (a, b) = (*a as i32, *b as i32);
                self.one_bare(&[
                    &format!(
                        "Operators are only allowed with integer-type variables (*, {{{a},{b}}}, '*')"
                    ),
                    "MathAssign called with *, and * was not numeric!",
                ])
            }
            Mismatch::DividedByZero => self.one_bare(&["Division by 0"]),
            Mismatch::UnknownOperator(name) => {
                let name = String::from_utf8_lossy(name);
                self.one_bare(&[
                    &format!("Unknown operator in math (*): {name}"),
                    &format!("Unknown operator in math assign (*): {name}"),
                ])
            }
            Mismatch::NoValueYet => {
                self.one_bare(&["MathAssign called with *, and * had NULL data"])
            }
        }
    }

    /// In the older language.
    pub fn complains_of_old(&self, wrong: &old::Wrong) -> Option<usize> {
        let of_numbers = "MPERR: Improper MOBprog operator (in mprog_veval)*";
        if matches!(wrong, old::Wrong::NoOperator(_)) && self.bare(0, of_numbers) {
            return self.bare(1, "lhs= *, opr = *, rhs= *").then_some(2);
        }
        self.one_bare(match wrong {
            old::Wrong::NoCheck => &["MPERR: Mob: * null ifchck"],
            old::Wrong::NoParentheses => &["MPERR: Mob: * ifchck syntax error"],
            old::Wrong::NoValue => &["MPERR: Mob: * ifchck operator without value"],
            old::Wrong::Letter(_) => &[
                "MPERR: Mob: * bad argument to '*'",
                "Illegal letter in isfollowing",
            ],
            old::Wrong::NoOperator(_) => &["MPERR: Improper MOBprog operator (in mprog_*)*"],
            old::Wrong::NoCommand => &["MPERR: Mob: * no commands after IF/OR"],
            old::Wrong::NoEnd => &[
                "MPERR: Mob: * missing endif after else",
                "MPERR: Mob: * missing endif",
                "MPERR: Mob:* missing endif in else section",
            ],
            old::Wrong::NoElse => &[
                "MPERR: Mob: * missing else or endif",
                "MPERR: Mob: * missing an else or endif",
            ],
            old::Wrong::SecondElse => &["MPERR: Mob: * found else in an else section"],
            old::Wrong::Variable(_) => &["MPERR: Mob: * bad $var"],
            old::Wrong::UnknownCheck(_) => &["MPERR: Mob: * unknown ifchck *"],
            old::Wrong::TooManyLevels => {
                &["Parts of programs are 100 deep inside each other: no more*"]
            }
            old::Wrong::LongCheck => &["MPERR: Mob: * ifchck too long"],
            old::Wrong::Stray(_) | old::Wrong::NoSpell(_) | old::Wrong::LongCommand => return None,
        })
    }
}

/// It has one name for its arguments and another one for the rest.
fn called(block: Block) -> &'static str {
    match block {
        Block::ForEachMobInGroup => "ForEachMobInRoom",
        block => block.name(),
    }
}

/// Those that say in a second line what they take.
const SAYS_WHAT_IT_WANTS: [Builtin; 26] = [
    Builtin::Dice,
    Builtin::GetChar,
    Builtin::GetCharInRoom,
    Builtin::GetFlags,
    Builtin::GetObj,
    Builtin::GetObjEquip,
    Builtin::GetTime,
    Builtin::GetVar,
    Builtin::HasObj,
    Builtin::LoadObjOnChar,
    Builtin::Number,
    Builtin::SendToChar,
    Builtin::SendCharToRoom,
    Builtin::SendToRoom,
    Builtin::SendToRoomExcept,
    Builtin::SendToRoomExceptTwo,
    Builtin::SetDesc,
    Builtin::SetFlags,
    Builtin::SetHuntChar,
    Builtin::SetHuntObj,
    Builtin::SetHuntRoom,
    Builtin::SetLong,
    Builtin::SetName,
    Builtin::SetShort,
    Builtin::SetVar,
    Builtin::SetWaitState,
];
