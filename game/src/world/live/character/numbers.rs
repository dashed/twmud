//! The two numbers a monster may leave with any body for other programs to read.
//! Neither goes into a save. `qnum` is unrelated to the points that quests earn.

use super::{Character, CharacterId, World};

#[derive(Debug, Default)]
pub(super) struct Notes {
    state: i32,
    quest: i32,
}

/// What one command of a monster asks to change.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Note {
    State(i32),
    Add(i32),
    Subtract(i32),
    Multiply(i32),
    Divide(i32),
    Quest(i32),
}

impl Notes {
    pub(super) fn write(&mut self, note: Note) {
        use Note::*;
        let it = self.state;
        let next = match note {
            State(n) => Some(n),
            Add(n) => it.checked_add(n),
            Subtract(n) => it.checked_sub(n),
            Multiply(n) => it.checked_mul(n),
            Divide(n) => it.checked_div(n),
            Quest(n) => {
                self.quest = n;
                return;
            }
        };
        if let Some(next) = next {
            self.state = next;
        }
    }
}

impl Character {
    pub fn program_state(&self) -> i32 {
        self.notes.state
    }

    pub fn quest_number(&self) -> i32 {
        self.notes.quest
    }
}

impl World {
    /// A monster that may use `mpset` has found them.
    pub(crate) fn writes_number(&mut self, who: CharacterId, note: Note) {
        if let Some(one) = self.characters.get_mut(who) {
            one.notes.write(note);
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No choice of either old number or of the command's operand can change the other one.
    fn number(write: impl Fn(&mut Notes, Note)) {
        let state: i32 = kani::any();
        let quest: i32 = kani::any();
        let by: i32 = kani::any();

        kani::cover!(state == i32::MAX && by == 2, "too big");
        kani::cover!(by != quest, "another quest");

        // Apply each command to the same arbitrary pair. A command without
        // a representable answer must leave both numbers alone.
        let check = |note, expected| {
            let mut notes = Notes { state, quest };
            write(&mut notes, note);
            assert!(notes.state == expected);
            assert!(
                notes.quest
                    == if matches!(note, Note::Quest(_)) {
                        by
                    } else {
                        quest
                    }
            );
        };
        check(Note::State(by), by);
        check(Note::Quest(by), state);
        let (s, n) = (i64::from(state), i64::from(by));
        check(Note::Add(by), i32::try_from(s + n).unwrap_or(state));
        check(Note::Subtract(by), i32::try_from(s - n).unwrap_or(state));
        check(Note::Multiply(by), i32::try_from(s * n).unwrap_or(state));
    }

    #[kani::proof]
    fn only_a_number_that_fits() {
        number(Notes::write);
    }

    #[kani::proof]
    #[kani::should_panic]
    fn a_sum_that_wraps_is_noticed() {
        number(|notes, note| match note {
            Note::Add(n) => notes.state = notes.state.wrapping_add(n),
            _ => notes.write(note),
        });
    }

    #[kani::proof]
    #[kani::should_panic]
    fn confusing_the_two_numbers_is_noticed() {
        number(|notes, note| match note {
            Note::Quest(n) => notes.write(Note::State(n)),
            _ => notes.write(note),
        });
    }

    /// There is just one non-zero divisor with an unrepresentable signed quotient.
    #[kani::proof]
    // Z3 can share the division in checked_div and in the comparison.
    #[kani::solver(z3)]
    fn division_keeps_the_old_number_if_needed() {
        let state: i32 = kani::any();
        let quest: i32 = kani::any();
        let by: i32 = kani::any();
        let mut notes = Notes { state, quest };
        notes.write(Note::Divide(by));
        assert!(notes.quest == quest);
        if by == 0 || state == i32::MIN && by == -1 {
            assert!(notes.state == state);
        } else {
            assert!(notes.state == state / by);
        }
        kani::cover!(by == 0, "no divisor");
        kani::cover!(by == -1 && state == i32::MIN, "no quotient");
        kani::cover!(state == -9 && by == 2 && notes.state == -4, "toward zero");
    }
}
