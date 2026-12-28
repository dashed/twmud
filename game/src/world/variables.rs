//! What a variable of the newer language can hold, and how two values are put together:
//! `Variable` in `varfunc.h`.

use crate::moment::{Here, Holds, Moment};

/// The most of a text: as much as a line that somebody types. The rest is left out.
pub const LONGEST_TEXT: usize = 1023;

/// A value. Characters, items and rooms can be nobody and nothing, which is not the same as no
/// value: a program can compare `GetChar("nosuch")` with a character, but not with a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<C, I, R> {
    None,
    Number(i64),
    Text(Text),
    Character(Option<C>),
    Item(Option<I>),
    Room(Option<R>),
}

/// The bytes of a text, never more than [`LONGEST_TEXT`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text(Vec<u8>);

impl Text {
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}

impl From<Vec<u8>> for Text {
    fn from(mut text: Vec<u8>) -> Text {
        text.truncate(LONGEST_TEXT);
        Text(text)
    }
}

impl From<&[u8]> for Text {
    fn from(text: &[u8]) -> Text {
        Text(text[..text.len().min(LONGEST_TEXT)].to_vec())
    }
}

/// What a value is. The numbers are those that `VarType` gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    None = -1,
    Number = 0,
    Text = 1,
    Character = 2,
    Item = 3,
    Room = 4,
}

/// What can be written between two values, or before `=`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operator {
    Plus,
    Minus,
    Times,
    Divided,
    /// `%`: what is left after a division.
    Left,
    Equal,
    Unlike,
    Above,
    AtLeast,
    Below,
    AtMost,
    /// `&&`. What follows is not looked at if the first is not true, and the first is then the
    /// result.
    Both,
    /// `||`, the same if the first is true.
    Either,
    Bits(Bits),
    /// Anything else. The value stays what it was.
    Unknown(Vec<u8>),
}

/// Operators that take a number for 64 bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bits {
    And,
    Or,
    OneOf,
    /// `~`: those of the first that the second does not have.
    Without,
    /// Numbers above 63 count as what is left when 64 is taken away as often as it goes.
    Up,
    Down,
}

/// Every operator, as it is written.
pub const OPERATORS: [(&str, Operator); 19] = [
    ("+", Operator::Plus),
    ("-", Operator::Minus),
    ("*", Operator::Times),
    ("/", Operator::Divided),
    ("%", Operator::Left),
    ("==", Operator::Equal),
    ("!=", Operator::Unlike),
    (">", Operator::Above),
    (">=", Operator::AtLeast),
    ("<", Operator::Below),
    ("<=", Operator::AtMost),
    ("&&", Operator::Both),
    ("||", Operator::Either),
    ("&", Operator::Bits(Bits::And)),
    ("|", Operator::Bits(Bits::Or)),
    ("^", Operator::Bits(Bits::OneOf)),
    ("~", Operator::Bits(Bits::Without)),
    ("<<", Operator::Bits(Bits::Up)),
    (">>", Operator::Bits(Bits::Down)),
];

/// How a variable gets a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Assignment {
    /// `=`
    Set,
    /// `+=` and the like, for a variable that has a value.
    Change(Operator),
    /// `~=`: all bits of the new value turned around, whatever the old one was.
    Turned,
    Unknown(Vec<u8>),
}

/// Those that stand before `=` in an assignment that changes a variable.
const CHANGES: [&str; 10] = ["+", "-", "*", "/", "%", "&", "|", "^", "<<", ">>"];

impl Operator {
    pub fn named(name: &[u8]) -> Operator {
        let mut all = OPERATORS.iter();
        let found = all.find(|(written, _)| written.as_bytes() == name);
        found.map_or_else(|| Operator::Unknown(name.to_vec()), |(_, o)| o.clone())
    }

    /// Whether the value before it is the result, and what follows is not looked at.
    pub(crate) fn is_decided_by(&self, first: bool) -> bool {
        match self {
            Operator::Both => !first,
            Operator::Either => first,
            _ => false,
        }
    }
}

impl Assignment {
    pub fn named(name: &[u8]) -> Assignment {
        let changes = |name: &&str| CHANGES.contains(name);
        match name {
            b"=" => Assignment::Set,
            b"~=" => Assignment::Turned,
            [name @ .., b'='] if str::from_utf8(name).is_ok_and(|name| changes(&name)) => {
                Assignment::Change(Operator::named(name))
            }
            _ => Assignment::Unknown(name.to_vec()),
        }
    }

    /// Every one that there is, as it is written.
    pub fn all() -> impl Iterator<Item = String> {
        let changes = CHANGES.iter().map(|name| format!("{name}="));
        ["=", "~="].map(String::from).into_iter().chain(changes)
    }
}

/// Why two values do not go together, or what is odd about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mismatch {
    /// Only numbers and texts can be added.
    NoSum(Kind, Kind),
    /// Only values of one kind can be compared.
    NotComparable(Kind, Kind),
    /// The operator is for numbers.
    NoNumbers(Kind, Kind),
    /// The result is 0.
    DividedByZero,
    UnknownOperator(Vec<u8>),
    /// The variable has no value that could change.
    NoValueYet,
}

impl Mismatch {
    /// Whether there is no result at all. Otherwise something counts as one: see
    /// [`Value::join`].
    pub(crate) fn is_failure(&self) -> bool {
        matches!(self, Mismatch::NoNumbers(..))
    }
}

impl<C: Copy + Eq, I: Copy + Eq, R: Copy + Eq> Value<C, I, R> {
    pub fn kind(&self) -> Kind {
        match self {
            Value::None => Kind::None,
            Value::Number(_) => Kind::Number,
            Value::Text(_) => Kind::Text,
            Value::Character(_) => Kind::Character,
            Value::Item(_) => Kind::Item,
            Value::Room(_) => Kind::Room,
        }
    }

    pub fn text(text: impl Into<Text>) -> Self {
        Value::Text(text.into())
    }

    pub fn truth(truth: bool) -> Self {
        Value::Number(truth.into())
    }
}

/// Whom or what a value can be about when a program does something with it: whoever is there at this
/// moment, as whoever has left is nobody then. Text and numbers alone need no such question.
pub trait AtThisMoment: Copy + Eq {}
impl<T: Copy + Eq> AtThisMoment for Here<'_, T> {}
impl AtThisMoment for () {}

impl<C: AtThisMoment, I: AtThisMoment, R: Copy + Eq> Value<C, I, R> {
    /// Whether an `if` takes it for true: a number but 0, a text with a letter in it, and
    /// somebody or something that is there.
    pub(crate) fn is_true(&self) -> bool {
        match self {
            Value::None => false,
            Value::Number(number) => *number != 0,
            Value::Text(text) => !text.bytes().is_empty(),
            Value::Character(character) => character.is_some(),
            Value::Item(item) => item.is_some(),
            Value::Room(room) => room.is_some(),
        }
    }

    /// The text of a number or a text. Nothing else has one.
    fn written(&self) -> Option<Vec<u8>> {
        match self {
            Value::Number(number) => Some(number.to_string().into_bytes()),
            Value::Text(text) => Some(text.bytes().to_vec()),
            _ => None,
        }
    }

    fn plus(&self, other: &Self) -> Result<Self, Mismatch> {
        if let (Value::Number(a), Value::Number(b)) = (self, other) {
            return Ok(Value::Number(a.wrapping_add(*b)));
        }
        match (self.written(), other.written()) {
            (Some(a), Some(b)) => Ok(Value::text([a, b].concat())),
            _ => Err(Mismatch::NoSum(self.kind(), other.kind())),
        }
    }

    /// Texts are the same whether their letters are capital or not.
    fn is_same(&self, other: &Self) -> Result<bool, Mismatch> {
        match (self, other) {
            (Value::Text(a), Value::Text(b)) => Ok(a.bytes().eq_ignore_ascii_case(b.bytes())),
            _ if self.kind() != other.kind() => {
                Err(Mismatch::NotComparable(self.kind(), other.kind()))
            }
            _ => Ok(self == other),
        }
    }

    /// Puts what an operator gives into `result`. If the two do not go together, that keeps
    /// what it has, and only `!=` turns it around: true becomes 0, and anything else 1.
    pub(crate) fn join(
        &self,
        operator: &Operator,
        other: &Self,
        result: &mut Self,
    ) -> Result<(), Mismatch> {
        let truth = match operator {
            Operator::Plus => {
                *result = self.plus(other)?;
                return Ok(());
            }
            Operator::Equal => self.is_same(other)?,
            Operator::Unlike => match self.is_same(other) {
                Ok(same) => !same,
                Err(why) => {
                    *result = Value::truth(!result.is_true());
                    return Err(why);
                }
            },
            // These two take anything for true or false.
            Operator::Both => self.is_true() && other.is_true(),
            Operator::Either => self.is_true() || other.is_true(),
            _ => {
                let (Value::Number(a), Value::Number(b)) = (self, other) else {
                    return Err(Mismatch::NoNumbers(self.kind(), other.kind()));
                };
                return result.calculate(*a, operator, *b);
            }
        };
        *result = Value::truth(truth);
        Ok(())
    }

    /// Becomes the result, or 0 for a division by 0.
    fn calculate(&mut self, a: i64, operator: &Operator, b: i64) -> Result<(), Mismatch> {
        let result = calculate(a, operator, b);
        if let Ok(number) = result {
            *self = Value::Number(number);
        } else if result == Err(Mismatch::DividedByZero) {
            *self = Value::Number(0);
        }
        result.map(drop)
    }

    /// Gives a variable a new value. If something is wrong, it keeps the old one, but a division
    /// by 0 gives 0.
    pub(crate) fn assign(&mut self, how: &Assignment, new: &Self) -> Result<(), Mismatch> {
        if *how == Assignment::Set {
            *self = new.clone();
            return Ok(());
        }
        if *self == Value::None {
            return Err(Mismatch::NoValueYet);
        }
        if *how == Assignment::Change(Operator::Plus) {
            *self = self.plus(new)?;
            return Ok(());
        }
        let (Value::Number(a), Value::Number(b)) = (&*self, new) else {
            return Err(Mismatch::NoNumbers(self.kind(), new.kind()));
        };
        let (a, b) = (*a, *b);
        match how {
            Assignment::Change(operator) => return self.calculate(a, operator, b),
            Assignment::Unknown(name) => return Err(Mismatch::UnknownOperator(name.clone())),
            Assignment::Turned => *self = Value::Number(!b),
            Assignment::Set => *self = Value::Number(b),
        }
        Ok(())
    }
}

impl<C: Copy + Eq, I: Copy + Eq, R: Copy + Eq> Value<C, I, R> {
    /// The value now: whoever has left is nobody.
    pub(crate) fn now<'moment, W>(
        self,
        world: &W,
        moment: &'moment Moment,
    ) -> Value<Here<'moment, C>, Here<'moment, I>, R>
    where
        W: Holds<C> + Holds<I> + ?Sized,
    {
        match self {
            Value::None => Value::None,
            Value::Number(number) => Value::Number(number),
            Value::Text(text) => Value::Text(text),
            Value::Character(who) => Value::Character(who.and_then(|who| moment.here(world, who))),
            Value::Item(item) => Value::Item(item.and_then(|item| moment.here(world, item))),
            Value::Room(room) => Value::Room(room),
        }
    }
}

impl<C: Copy + Eq, I: Copy + Eq, R: Copy + Eq> Value<Here<'_, C>, Here<'_, I>, R> {
    /// To keep it for later.
    pub(crate) fn kept(self) -> Value<C, I, R> {
        match self {
            Value::None => Value::None,
            Value::Number(number) => Value::Number(number),
            Value::Text(text) => Value::Text(text),
            Value::Character(who) => Value::Character(who.map(Here::id)),
            Value::Item(item) => Value::Item(item.map(Here::id)),
            Value::Room(room) => Value::Room(room),
        }
    }
}

/// Numbers have 64 bits, and what goes over their end comes back at the other.
fn calculate(a: i64, operator: &Operator, b: i64) -> Result<i64, Mismatch> {
    Ok(match operator {
        Operator::Plus => a.wrapping_add(b),
        Operator::Minus => a.wrapping_sub(b),
        Operator::Times => a.wrapping_mul(b),
        Operator::Divided | Operator::Left if b == 0 => return Err(Mismatch::DividedByZero),
        Operator::Divided => a.wrapping_div(b),
        Operator::Left => a.wrapping_rem(b),
        Operator::Equal => (a == b).into(),
        Operator::Unlike => (a != b).into(),
        Operator::Above => (a > b).into(),
        Operator::AtLeast => (a >= b).into(),
        Operator::Below => (a < b).into(),
        Operator::AtMost => (a <= b).into(),
        Operator::Both => (a != 0 && b != 0).into(),
        Operator::Either => (a != 0 || b != 0).into(),
        Operator::Bits(bits) => match bits {
            Bits::And => a & b,
            Bits::Or => a | b,
            Bits::OneOf => a ^ b,
            Bits::Without => a & !b,
            Bits::Up => a.wrapping_shl(b as u32),
            Bits::Down => a.wrapping_shr(b as u32),
        },
        Operator::Unknown(name) => return Err(Mismatch::UnknownOperator(name.clone())),
    })
}

/// Whose program it is, or whose variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Owner<C, I, R> {
    Character(C),
    Item(I),
    Room(R),
}

/// Names of variables and functions in varfunc.h have 255 bytes including the terminator.
pub(super) const LONGEST_NAME: usize = 254;

/// The name that a variable gets, of which the end may be missing.
pub(crate) fn variable_name(name: &[u8]) -> Vec<u8> {
    name[..name.len().min(LONGEST_NAME)].to_vec()
}

/// The variables that programs have left with somebody or something. The latest is the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variables<C, I, R>(Vec<(Vec<u8>, Value<C, I, R>)>);

impl<C, I, R> Default for Variables<C, I, R> {
    fn default() -> Self {
        Variables(Vec::new())
    }
}

impl<C, I, R> Variables<C, I, R> {
    /// Capital letters make no difference.
    pub fn get(&self, name: &[u8]) -> Option<&Value<C, I, R>> {
        let mut variables = self.0.iter();
        let found = variables.find(|(other, _)| other.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value)
    }

    /// Changes the one with this name, or adds one.
    pub fn set(&mut self, name: &[u8], value: Value<C, I, R>) {
        let mut variables = self.0.iter_mut();
        match variables.find(|(other, _)| other.eq_ignore_ascii_case(name)) {
            Some((_, old)) => *old = value,
            None => self.0.insert(0, (variable_name(name), value)),
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (&[u8], &Value<C, I, R>)> {
        self.0.iter().map(|(name, value)| (&name[..], value))
    }
}
