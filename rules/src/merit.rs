//! Best-merit ability selection for monsters (`best_ability` in engine.c).
//!
//! Kept in `rules` so Lean proves zero-worth rejection, global maximality, and ordered tie indexing
//! for ability tables of arbitrary length.

/// How good something is to do now, if it is of use at all. The greater one is better.
///
/// Only [`Merit::new`] constructs a `Merit`, so a zero-worth ability can never be represented:
///
/// ```compile_fail,E0451
/// use rules::merit::Merit;
/// let useless = Merit { worth: 0, level: 10 };
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Merit {
    /// Positive (`1..=255`). This counts first.
    worth: u8,
    /// Then that which takes a higher level to learn.
    level: u8,
}

#[cfg(kani)]
impl kani::Arbitrary for Merit {
    fn any() -> Self {
        let worth: u8 = kani::any_where(|w| *w >= 1);
        let level: u8 = kani::any();
        Merit { worth, level }
    }
}

impl Merit {
    /// None if it is of no use (`worth <= 0`).
    pub fn new(worth: i32, level: u8) -> Option<Merit> {
        if worth <= 0 {
            None
        } else if worth >= 255 {
            Some(Merit { worth: 255, level })
        } else {
            Some(Merit {
                worth: worth as u8,
                level,
            })
        }
    }

    pub fn worth(&self) -> u8 {
        self.worth
    }

    pub fn level(&self) -> u8 {
        self.level
    }
}

/// Whether `a` is strictly better than `b` (`worth` first, then `level`).
pub fn is_better(a: Merit, b: Merit) -> bool {
    a.worth > b.worth || (a.worth == b.worth && a.level > b.level)
}

/// Whether `a` and `b` have identical worth and level.
pub fn same_merit(a: Merit, b: Merit) -> bool {
    a.worth == b.worth && a.level == b.level
}

/// The best merit in a non-empty slice.
#[allow(clippy::len_zero)]
fn best_of(merits: &[Merit]) -> Option<Merit> {
    if merits.len() == 0 {
        return None;
    }
    let mut top = merits[0];
    let mut i = 1;
    while i < merits.len() {
        if is_better(merits[i], top) {
            top = merits[i];
        }
        i += 1;
    }
    Some(top)
}

/// How many entries tie for the highest merit in `merits`. Zero iff `merits` is empty.
pub fn best_count(merits: &[Merit]) -> usize {
    let Some(top) = best_of(merits) else {
        return 0;
    };
    let mut count = 0;
    let mut i = 0;
    while i < merits.len() {
        if same_merit(merits[i], top) {
            count += 1;
        }
        i += 1;
    }
    count
}

/// The index of the `nth` (0-based) entry achieving the highest merit, or `None` if `merits` is
/// empty or `nth >= best_count(merits)`.
#[allow(clippy::question_mark)]
pub fn best_at(merits: &[Merit], nth: usize) -> Option<usize> {
    let Some(top) = best_of(merits) else {
        return None;
    };
    let mut seen = 0;
    let mut i = 0;
    while i < merits.len() {
        if same_merit(merits[i], top) {
            if seen == nth {
                return Some(i);
            }
            seen += 1;
        }
        i += 1;
    }
    None
}
