//! Which of a character's files becomes their save when `tw` starts, and what becomes of the others.
//!
//! A server that is killed, or that crashes, leaves more than NAME. [`plan`] is the rule at the top
//! of `spec/save.spock`, and nothing else decides it. Its steps are done in the order of the fields
//! of [`Plan`]. A kill after any of them leaves files that the next start finishes.

/// What a file holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Absent,
    /// A save that checks as exact.
    Exact,
    /// A save that was cut off at the end, and nothing else, which can be mended.
    Cut,
    /// Anything else.
    Damaged,
}

/// One of the files that a server writes while nothing is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy {
    pub found: Found,
    /// Whether the crash save was written later than this one.
    pub older_than_crash: bool,
}

/// A character's files as a start finds them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Files {
    /// NAME, the only one that a login reads.
    pub live: Copy,
    /// NAME.tmp: the new save, on its way to be NAME.
    pub tmp: Copy,
    /// NAME.bak: the last one, which only a server without the patches leaves.
    pub bak: Copy,
    /// What the C++ server saved as it crashed. It can be readable and wrong.
    pub crash: Found,
    /// The copy of a god's save in `gods.d`.
    pub gods: Found,
    /// Whether there is a NAME.mended: `tw` was killed while it made a new file for NAME.
    pub mended: bool,
}

/// Which save becomes NAME, because NAME is not readable. NAME moves to the backups first. The bytes of
/// the save are [installed](crate::install), and then the file that they were in goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restored {
    /// NAME stays, or none of them is readable.
    Nothing,
    Tmp,
    Bak,
}

/// What becomes of a file that is not NAME in the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leftover {
    /// There is none, or it became NAME before.
    Gone,
    /// It moves to the backups.
    SetAside,
    Deleted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrashSave {
    Gone,
    SetAside,
    /// NAME is copied to the backups, and then the crash save becomes NAME, as [`Restored`] says.
    Used,
}

/// What becomes of the character's save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// NAME is a readable save that the server made: its own, or one that was put back.
    Readable,
    /// NAME was cut off. It is copied to the backups, unless the same file is there, and then what
    /// is left of it is mended and becomes NAME.
    Mended,
    /// NAME was cut off, and `gods.d` has a readable copy. That is copied to the backups, since a
    /// login of the god would write over it, and the owner has to choose.
    LeftForOwner,
    /// NAME stays unreadable, or is missing: no copy was readable.
    Unreadable,
    /// No file but a crash save, or none: the player has deleted the character.
    Deleted,
}

/// What is done with the files, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub restored: Restored,
    pub bak: Leftover,
    pub crash: CrashSave,
    pub tmp: Leftover,
    pub outcome: Outcome,
    /// NAME.mended moves to the backups, because no other one was made: nothing became NAME.
    pub mended_aside: bool,
}

/// The rule for one character. "Readable" is [`Found::Exact`].
///
/// 1. If NAME is not readable, NAME.tmp becomes NAME, or else NAME.bak, if it is. Any NAME.bak that
///    is left moves to the backups: it may be the last good save, if NAME is what a server without
///    the patches wrote as it crashed.
/// 2. The crash save becomes NAME if it is readable, if there is a NAME, and if that is older or not
///    readable. Without a NAME the player has deleted the character, who stays deleted.
/// 3. A readable NAME.tmp moves to the backups. Another is deleted, but only beside a readable NAME.
/// 4. If NAME was cut off, and nothing better was found, it is mended.
#[must_use]
pub fn plan(files: &Files) -> Plan {
    let restored = match (files.live.found, files.tmp.found, files.bak.found) {
        (Found::Exact, _, _) => Restored::Nothing,
        (_, Found::Exact, _) => Restored::Tmp,
        (_, _, Found::Exact) => Restored::Bak,
        _ => Restored::Nothing,
    };
    let (live, tmp, bak) = match restored {
        Restored::Nothing => (files.live, files.tmp.found, files.bak.found),
        Restored::Tmp => (files.tmp, Found::Absent, files.bak.found),
        Restored::Bak => (files.bak, files.tmp.found, Found::Absent),
    };
    let bak = match bak {
        Found::Absent => Leftover::Gone,
        _ => Leftover::SetAside,
    };
    let crash = match (files.crash, live.found) {
        (Found::Absent, _) => CrashSave::Gone,
        (Found::Exact, Found::Exact) if live.older_than_crash => CrashSave::Used,
        (Found::Exact, Found::Cut | Found::Damaged) => CrashSave::Used,
        _ => CrashSave::SetAside,
    };
    let live = match crash {
        CrashSave::Used => Found::Exact,
        _ => live.found,
    };
    let tmp = match (tmp, live) {
        (Found::Absent, _) => Leftover::Gone,
        (Found::Cut | Found::Damaged, Found::Exact) => Leftover::Deleted,
        _ => Leftover::SetAside,
    };
    let outcome = match (live, files.gods) {
        (Found::Exact, _) => Outcome::Readable,
        (Found::Cut, Found::Exact) => Outcome::LeftForOwner,
        (Found::Cut, _) => Outcome::Mended,
        _ => match (files.live.found, files.tmp.found, files.bak.found) {
            (Found::Absent, Found::Absent, Found::Absent) => Outcome::Deleted,
            _ => Outcome::Unreadable,
        },
    };
    // Then a new NAME.mended has taken the place of one that was there, and is NAME.
    let made = matches!(
        (restored, crash, outcome),
        (Restored::Tmp | Restored::Bak, _, _) | (_, CrashSave::Used, _) | (_, _, Outcome::Mended)
    );
    Plan {
        restored,
        bak,
        crash,
        tmp,
        outcome,
        mended_aside: files.mended && !made,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn any_found() -> Found {
        match kani::any::<u8>() % 4 {
            0 => Found::Absent,
            1 => Found::Exact,
            2 => Found::Cut,
            _ => Found::Damaged,
        }
    }

    fn any_copy() -> Copy {
        Copy {
            found: any_found(),
            older_than_crash: kani::any(),
        }
    }

    fn any_files() -> Files {
        Files {
            live: any_copy(),
            tmp: any_copy(),
            bak: any_copy(),
            crash: any_found(),
            gods: any_found(),
            mended: kani::any(),
        }
    }

    /// What NAME holds when the plan is done, but for the mending.
    fn name_after(files: &Files, plan: &Plan) -> Found {
        match (plan.crash, plan.restored) {
            (CrashSave::Used, _) => files.crash,
            (_, Restored::Nothing) => files.live.found,
            (_, Restored::Tmp) => files.tmp.found,
            (_, Restored::Bak) => files.bak.found,
        }
    }

    fn was_deleted(files: &Files) -> bool {
        files.live.found == Found::Absent
            && files.tmp.found == Found::Absent
            && files.bak.found == Found::Absent
    }

    fn a_crash_save_needs_its_character(files: &Files, plan: &Plan) {
        assert!((plan.outcome == Outcome::Deleted) == was_deleted(files));
        if was_deleted(files) {
            assert!(name_after(files, plan) == Found::Absent);
        }
    }

    #[kani::proof]
    fn a_readable_save_becomes_name() {
        let files = any_files();
        let plan = plan(&files);
        let own = files.live.found == Found::Exact
            || files.tmp.found == Found::Exact
            || files.bak.found == Found::Exact;
        let crash = files.crash == Found::Exact && files.live.found != Found::Absent;
        let after = name_after(&files, &plan);
        assert!((after == Found::Exact) == (own || crash));
        assert!((plan.outcome == Outcome::Readable) == (after == Found::Exact));
        kani::cover!(own && plan.crash == CrashSave::Used, "a newer crash save");
        kani::cover!(!own && crash, "only the crash save is readable");
        kani::cover!(!own && !crash, "none is readable");
    }

    #[kani::proof]
    fn who_was_deleted_stays_deleted() {
        let files = any_files();
        a_crash_save_needs_its_character(&files, &plan(&files));
        kani::cover!(
            was_deleted(&files) && files.crash == Found::Exact,
            "a crash save of somebody who was deleted"
        );
        kani::cover!(!was_deleted(&files), "somebody who was not");
    }

    /// Whoever takes every readable crash save brings back who was deleted.
    #[kani::proof]
    #[kani::should_panic]
    fn a_crash_save_that_is_always_used_is_noticed() {
        let files = any_files();
        let mut plan = plan(&files);
        if files.crash == Found::Exact {
            plan.crash = CrashSave::Used;
        }
        kani::cover!(
            was_deleted(&files) && plan.crash == CrashSave::Used,
            "somebody who was deleted comes back"
        );
        a_crash_save_needs_its_character(&files, &plan);
    }

    #[kani::proof]
    fn no_readable_save_is_thrown_away() {
        let files = any_files();
        let plan = plan(&files);
        assert!(plan.bak != Leftover::Deleted);
        if plan.tmp == Leftover::Deleted {
            assert!(files.tmp.found != Found::Exact);
            assert!(name_after(&files, &plan) == Found::Exact);
        }
        // And nothing stays behind that the next start would take for something else.
        let no_tmp = files.tmp.found == Found::Absent || plan.restored == Restored::Tmp;
        let no_bak = files.bak.found == Found::Absent || plan.restored == Restored::Bak;
        assert!((plan.tmp == Leftover::Gone) == no_tmp);
        assert!((plan.bak == Leftover::Gone) == no_bak);
        assert!((plan.crash == CrashSave::Gone) == (files.crash == Found::Absent));
        let is_new = plan.restored != Restored::Nothing
            || plan.crash == CrashSave::Used
            || plan.outcome == Outcome::Mended;
        assert!(plan.mended_aside == (files.mended && !is_new));
        kani::cover!(plan.tmp == Leftover::Deleted, "half a save goes");
        kani::cover!(plan.tmp == Leftover::SetAside, "one that is kept");
    }

    #[kani::proof]
    fn only_what_is_past_saving_is_mended() {
        let files = any_files();
        let plan = plan(&files);
        let cut = name_after(&files, &plan) == Found::Cut;
        let gods = files.gods == Found::Exact;
        assert!((plan.outcome == Outcome::Mended) == (cut && !gods));
        assert!((plan.outcome == Outcome::LeftForOwner) == (cut && gods));
        kani::cover!(cut && gods, "for the owner to choose");
        kani::cover!(cut && !gods, "to be mended");
    }

    /// [`install`](crate::install::install) was stopped somewhere: NAME is the last save, or there
    /// has never been one, and NAME.tmp can be anything.
    #[kani::proof]
    fn a_stopped_save_leaves_the_old_one_or_the_new() {
        let mut files = any_files();
        kani::assume(matches!(files.live.found, Found::Absent | Found::Exact));
        files.bak.found = Found::Absent;
        files.crash = Found::Absent;
        let plan = plan(&files);
        let after = name_after(&files, &plan);
        if files.live.found == Found::Exact {
            assert!(plan.restored == Restored::Nothing && plan.outcome == Outcome::Readable);
        } else {
            assert!((after == Found::Exact) == (files.tmp.found == Found::Exact));
            assert!(after == Found::Exact || after == Found::Absent);
        }
        kani::cover!(plan.restored == Restored::Tmp, "the first save is whole");
        kani::cover!(plan.outcome == Outcome::Unreadable, "it is not");
    }
}
