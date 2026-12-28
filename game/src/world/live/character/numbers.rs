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
    fn number(write: impl FnOnce(&mut Notes, Note)) {
        let state: i32 = kani::any();
        let quest: i32 = kani::any();
        let by: i32 = kani::any();
        let mut notes = Notes { state, quest };
        let (s, n) = (i64::from(state), i64::from(by));
        let (note, wide) = match kani::any::<u8>() {
            0 => (Note::State(by), n),
            1 => (Note::Add(by), s + n),
            2 => (Note::Subtract(by), s - n),
            3 => (Note::Multiply(by), s * n),
            4 => (Note::Divide(by), if n == 0 { s } else { s / n }),
            _ => (Note::Quest(by), s),
        };
        write(&mut notes, note);
        let changes_quest = matches!(note, Note::Quest(_));
        assert!(notes.quest == if changes_quest { by } else { quest });
        assert!(notes.state == i32::try_from(wide).unwrap_or(state));
        let too_big = matches!(note, Note::Multiply(_)) && wide > i64::from(i32::MAX);
        kani::cover!(too_big, "too big");
        kani::cover!(matches!(note, Note::Divide(0)), "no divisor");
        let impossible = matches!(note, Note::Divide(-1)) && state == i32::MIN;
        kani::cover!(impossible, "no quotient");
        kani::cover!(changes_quest && quest != notes.quest, "another quest");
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
}
