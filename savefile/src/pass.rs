//! One way through a save, for the reader and for the writer.
//!
//! A type of the [record](super::record) says once which parts it has, in the order of the file.
//! The [`Reader`](super::read::Reader) and the [`Writer`](super::write::Writer) both go through
//! them in that order, and all that the two do differently is [`Pass::bytes`] and [`Pass::run`]:
//! one gets the bytes from the file and the other puts them there. So the two cannot disagree
//! about the place or the width of anything.

use super::note::Change;
use super::text::{Bounded, LongText, Private, ShortText};

/// The reader or the writer.
pub(super) trait Pass {
    /// Why it cannot go on.
    type Stop;
    /// A place in the save, for whoever has to report it.
    type Mark: Copy;

    /// Says what comes next, for whoever has to report it.
    fn next(&mut self, field: &'static str);

    /// Says which item or alias comes next, counted from 0.
    fn nth(&mut self, n: usize);

    /// So many bytes as there are here: they are filled, or written.
    fn bytes(&mut self, bytes: &mut [u8]) -> Result<(), Self::Stop>;

    /// `length` bytes: `text` is replaced by them, or is what is written and has that length.
    fn run(&mut self, length: usize, text: &mut Vec<u8>) -> Result<(), Self::Stop>;

    /// The place of what comes next.
    fn here(&self) -> Self::Mark;

    /// The value that begins at `mark` is not kept as it was read.
    fn change(&mut self, mark: Self::Mark, change: Change);

    /// The file says at `mark` that there are less than none of something.
    fn below_none(&mut self, mark: Self::Mark, count: i32) -> Self::Stop;
}

/// Something that a save has.
pub(super) trait Part {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop>;
}

/// The next field of something, unless one before it could not go on.
pub(super) fn then<T: Part, P: Pass>(
    so_far: Result<(), P::Stop>,
    field: &'static str,
    part: &mut T,
    through: &mut P,
) -> Result<(), P::Stop> {
    match so_far {
        Ok(()) => {
            through.next(field);
            part.pass(through)
        }
        Err(stop) => Err(stop),
    }
}

/// These fields of `$it`, one after the other. Each four are a function of their own: the time that
/// Aeneas needs to read a function grows with the square of the fields in it.
macro_rules! fields {
    ($it:ident, $through:ident, $of:ident: $a:ident $b:ident $c:ident $d:ident $($more:ident)+) => {{
        fn rest<P: Pass>(it: &mut $of, through: &mut P) -> Result<(), P::Stop> {
            fields!(it, through, $of: $($more)+)
        }
        match fields!($it, $through, $of: $a $b $c $d) {
            Ok(()) => rest($it, $through),
            Err(stop) => Err(stop),
        }
    }};
    ($it:ident, $through:ident, $of:ident: $($field:ident)+) => {{
        let so_far = Ok(());
        $(let so_far = then(so_far, stringify!($field), &mut $it.$field, $through);)+
        so_far
    }};
}
pub(super) use fields;

/// Declares a struct with its fields in the order of the file, and so also how it is read and
/// written. With `place`, the file has the [`Place`](super::record::Place) of an item between
/// the fields before it and those after it.
macro_rules! record {
    ($(#[$doc:meta])* $vis:vis struct $name:ident {
        $($(#[$about:meta])* pub $field:ident: $type:ty,)*
    }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        $vis struct $name { $($(#[$about])* pub $field: $type,)* }

        impl Part for $name {
            fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
                fields!(self, through, $name: $($field)*)
            }
        }
    };
    ($(#[$doc:meta])* $vis:vis struct $name:ident {
        $($(#[$about:meta])* pub $field:ident: $type:ty,)*
        place,
        $($(#[$after_about:meta])* pub $after:ident: $after_type:ty,)*
    }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        $vis struct $name {
            $($(#[$about])* pub $field: $type,)*
            $($(#[$after_about])* pub $after: $after_type,)*
        }

        impl $name {
            /// Says where the place is.
            pub(super) fn pass_with<P: Pass>(
                &mut self,
                place: &mut Place,
                through: &mut P,
            ) -> Result<P::Mark, P::Stop> {
                fields!(self, through, $name: $($field)*)?;
                through.next("place");
                let mark = through.here();
                place.pass(through)?;
                fields!(self, through, $name: $($after)*)?;
                Ok(mark)
            }
        }
    };
}
pub(super) use record;

/// Numbers have their lowest byte first, as the machines of the C++ server do.
macro_rules! numbers {
    ($($number:ty)*) => {$(
        impl Part for $number {
            fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
                let mut bytes = self.to_le_bytes();
                through.bytes(&mut bytes)?;
                *self = <$number>::from_le_bytes(bytes);
                Ok(())
            }
        }
    )*};
}
numbers!(u8 i8 u16 i16 u32 i32);

/// Every byte but 0 is a yes, and 1 is written.
impl Part for bool {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mark = through.here();
        let mut byte = u8::from(*self);
        byte.pass(through)?;
        *self = byte != 0;
        if byte > 1 {
            through.change(mark, Change::OddYes { byte });
        }
        Ok(())
    }
}

/// Many of the same, one after the other.
pub(super) trait List {
    /// The one at `n`, counted from 0. Those before it have passed.
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop>;
}

/// So many of them, up to one that cannot go on.
pub(super) fn pass_all<L: List, P: Pass>(
    list: &mut L,
    count: usize,
    through: &mut P,
) -> Result<(), P::Stop> {
    let mut so_far = Ok(());
    let mut n = 0;
    while n < count && so_far.is_ok() {
        so_far = list.pass_nth(n, through);
        n += 1;
    }
    so_far
}

impl<T: Part, const N: usize> List for [T; N] {
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop> {
        self[n].pass(through)
    }
}

impl<T: Part, const N: usize> Part for [T; N] {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        pass_all(self, N, through)
    }
}

/// One that comes after the last is new. Those before `n` are there.
impl<T: Part + Default> List for Vec<T> {
    fn pass_nth<P: Pass>(&mut self, n: usize, through: &mut P) -> Result<(), P::Stop> {
        if n == self.len() {
            self.push(T::default());
        }
        self[n].pass(through)
    }
}

/// The byte before a long text whose length has two bytes of its own.
const LENGTH_FOLLOWS: u8 = 255;

/// The byte before a long text of so many bytes.
pub(super) fn length_byte(length: usize) -> u8 {
    if length < LENGTH_FOLLOWS as usize {
        length as u8
    } else {
        LENGTH_FOLLOWS
    }
}

impl Part for ShortText {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut length = length_byte(self.as_bytes().len());
        length.pass(through)?;
        bounded(self, length.into(), through)
    }
}

impl Part for LongText {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        let mut first = length_byte(self.as_bytes().len());
        first.pass(through)?;
        let mut length = u16::from(first);
        if first == LENGTH_FOLLOWS {
            length = self.as_bytes().len() as u16; // At most LongText::MOST.
            length.pass(through)?;
        }
        bounded(self, length.into(), through)
    }
}

fn bounded<const MOST: usize, P: Pass>(
    it: &mut Bounded<MOST>,
    length: usize,
    through: &mut P,
) -> Result<(), P::Stop> {
    let mark = through.here();
    let mut bytes = it.as_bytes().to_vec();
    through.run(length, &mut bytes)?;
    let (kept, lost) = Bounded::cut(&bytes);
    if lost > 0 {
        through.change(mark, Change::TextCut { lost });
    }
    *it = kept;
    Ok(())
}

impl Part for Private {
    fn pass<P: Pass>(&mut self, through: &mut P) -> Result<(), P::Stop> {
        self.0.pass(through)
    }
}
