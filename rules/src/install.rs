//! How a save takes the place of the last one.
//!
//! The process can be killed at any moment, and the machine can lose power. Those are two promises,
//! and [`install`] keeps both: after either, NAME is the last save or the new one, with all its
//! bytes, and [`Installed`] says that it is the new one. After a kill, what a system call has done is
//! done. After a loss of power only what was flushed is sure, so the bytes are flushed before the
//! file is NAME, and the folder before anybody hears of it. `spec/install.spock` has the model.
//!
//! A save that is in a file already, such as one that a server left when it was killed, goes the same
//! way: whoever has read and checked its bytes installs those. To flush that file and give it the name
//! would not do. A flush of it can have failed before, and then the system may have lost what it could
//! not write, and say that the next flush went well. So a file is flushed once, by whoever wrote it.
//!
//! What this does not do: keep two of these for one character apart, and tell a disk that lies. The
//! first is up to whoever has the [`Disk`].

/// The files of one character: NAME, which a login reads, and a new file beside it, which no login
/// reads. For a server that is NAME.tmp.
pub trait Disk {
    type Error;

    /// The new file is there, and empty. One that was there is taken away and not emptied: after a
    /// loss of power it can be the same file as NAME, under another name.
    fn create(&mut self) -> Result<(), Self::Error>;

    /// All of these bytes are in the new file. After an error there may be some of them.
    fn write(&mut self, save: &[u8]) -> Result<(), Self::Error>;

    /// The bytes of the new file have reached the disk.
    fn flush(&mut self) -> Result<(), Self::Error>;

    /// The new file is NAME, in one step for whoever looks. After an error it may be so all the same.
    fn swap(&mut self) -> Result<(), Self::Error>;

    /// Which file is NAME has reached the disk.
    fn flush_folder(&mut self) -> Result<(), Self::Error>;
}

/// The new save is NAME, also after a loss of power. Nobody else can say so:
///
/// ```compile_fail,E0603
/// let installed = rules::install::Installed(());
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Installed(());

/// The new save is not surely in place, and what has to be done about it is up to whoever has it.
///
/// Up to [`Step::Flush`] NAME is the last save, as it was. After that it is one of the two, with all
/// its bytes. In either case the way out is [`install`] again, from the beginning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failed<E> {
    pub step: Step,
    pub why: E,
}

/// What a [`Disk`] does, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Create,
    Write,
    Flush,
    Swap,
    FlushFolder,
}

/// Puts a new save in the place of the last one.
pub fn install<D: Disk>(disk: &mut D, save: &[u8]) -> Result<Installed, Failed<D::Error>> {
    match stage(disk, save) {
        Ok(()) => finish(disk),
        Err(why) => Err(why),
    }
}

/// Write the temporary file without disturbing either named generation.
fn stage<D: Disk>(disk: &mut D, save: &[u8]) -> Result<(), Failed<D::Error>> {
    if let Err(why) = disk.create() {
        return Err(Failed {
            step: Step::Create,
            why,
        });
    }
    if let Err(why) = disk.write(save) {
        return Err(Failed {
            step: Step::Write,
            why,
        });
    }
    Ok(())
}

fn finish<D: Disk>(disk: &mut D) -> Result<Installed, Failed<D::Error>> {
    if let Err(why) = disk.flush() {
        return Err(Failed {
            step: Step::Flush,
            why,
        });
    }
    if let Err(why) = disk.swap() {
        return Err(Failed {
            step: Step::Swap,
            why,
        });
    }
    if let Err(why) = disk.flush_folder() {
        return Err(Failed {
            step: Step::FlushFolder,
            why,
        });
    }
    Ok(Installed(()))
}

/// Which installation did not finish, and how far it got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeptError<E> {
    Previous(Failed<E>),
    Current(Failed<E>),
}

/// A builder's previous file must still have a name after either operation.
/// The caller has read the current file under the same lock, and keeps that lock.
/// The temporary files must be distinct. Until the new bytes are written, even
/// the older backup must stay as it was.
pub fn keeping_previous<D: Disk>(
    current: &mut D,
    bytes: &[u8],
    previous: &mut D,
    was: &[u8],
) -> Result<Installed, KeptError<D::Error>> {
    if let Err(why) = stage(current, bytes) {
        return Err(KeptError::Current(why));
    }
    if let Err(why) = install(previous, was) {
        return Err(KeptError::Previous(why));
    }
    match finish(current) {
        Ok(done) => Ok(done),
        Err(why) => Err(KeptError::Current(why)),
    }
}

/// A file that is to go, and what is in it with it.
pub trait Removal {
    type Error;

    /// The file is not there any more, for whoever looks. If it was not there, that is done. After an error
    /// it may be so all the same.
    fn unlink(&mut self) -> Result<(), Self::Error>;

    /// That has reached the disk: its folder is flushed.
    fn flush_unlinked(&mut self) -> Result<(), Self::Error>;
}

pub mod authority;
pub mod collection;
pub mod handover;

/// A reported failure can follow a successful swap. Only the identity
/// of the file just written confirms it. Keep the original error if
/// either identity is unavailable.
pub fn after_swap<I: Eq, E>(
    attempted: Result<(), E>,
    proposed: Option<I>,
    visible: impl FnOnce() -> Option<I>,
) -> Result<(), E> {
    match (attempted, proposed) {
        (Err(why), Some(file)) => match visible() {
            Some(seen) if file == seen => Ok(()),
            _ => Err(why),
        },
        (result, _) => result,
    }
}

/// Only the owner of the unlink can report how far it got.
#[derive(Debug, PartialEq, Eq)]
pub enum RemovalError<E> {
    /// The unlink was not confirmed. It may have happened.
    Unconfirmed(E),
    /// The file is gone from view. A loss of power can still bring it back.
    AfterUnlink(E),
}

impl<E> RemovalError<E> {
    pub fn cause(self) -> E {
        match self {
            Self::Unconfirmed(why) | Self::AfterUnlink(why) => why,
        }
    }
}

/// No loss of power brings it back on success. A failure at either
/// step is retried in order, even after the name has disappeared.
pub fn remove<R: Removal>(file: &mut R) -> Result<(), RemovalError<R::Error>> {
    if let Err(why) = file.unlink() {
        return Err(RemovalError::Unconfirmed(why));
    }
    file.flush_unlinked().map_err(RemovalError::AfterUnlink)
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::recovery::{Copy, Files, Found, Outcome, Restored, plan};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Save {
        None,
        Last,
        /// In the file that the server made.
        New,
        /// The same bytes, in the file that `tw` made.
        Copy,
    }

    #[derive(Clone, Copy)]
    struct File {
        /// Whether it is there under its own name, and not as NAME.
        there: bool,
        /// Whether it has all its bytes, for whoever looks and on the disk.
        whole: bool,
        flushed: bool,
    }

    /// A program that is killed at any moment, on a disk of which any operation can fail.
    struct Machine {
        /// How many operations there are before the kill.
        left: u8,
        killed: bool,
        /// What NAME is, for whoever looks, and whether it is that on the disk.
        name: Save,
        name_is_sure: bool,
        /// NAME.tmp, and what `tw` makes. Nobody reads that before it is NAME.
        new: File,
        copy: File,
        /// Whether `tw` runs, and makes the new file.
        is_tw: bool,
    }

    impl Machine {
        fn new(name: Save) -> Machine {
            let any = || File {
                there: kani::any(),
                whole: kani::any(),
                flushed: false,
            };
            Machine {
                left: kani::any(),
                killed: false,
                name,
                name_is_sure: true,
                new: any(),
                copy: any(),
                is_tw: false,
            }
        }

        fn making(&mut self) -> &mut File {
            if self.is_tw {
                &mut self.copy
            } else {
                &mut self.new
            }
        }

        /// Whether the next operation happens, and what the program hears of it.
        fn operation(&mut self) -> (bool, Result<(), ()>) {
            if self.killed {
                (false, Err(()))
            } else if self.left == 0 {
                self.killed = true;
                (kani::any(), Err(()))
            } else {
                self.left -= 1;
                if kani::any() {
                    (true, Ok(()))
                } else {
                    (kani::any(), Err(()))
                }
            }
        }

        /// The files as the next start of `tw` finds them, after a kill or a loss of power.
        fn stops(&mut self, before: Save) -> Files {
            let power_is_lost: bool = kani::any();
            if power_is_lost {
                if !self.name_is_sure && kani::any() {
                    // The old name comes back, and with it the new file beside it.
                    self.name = before;
                    self.making().there = true;
                }
                for file in [&mut self.new, &mut self.copy] {
                    file.whole = file.flushed || file.whole && kani::any();
                    file.flushed = file.whole;
                }
                self.name_is_sure = true;
            }
            let found = |file: File| {
                if file.whole {
                    Found::Exact
                } else if kani::any() {
                    Found::Cut
                } else {
                    Found::Damaged
                }
            };
            let copy = |found| Copy {
                found,
                older_than_crash: kani::any(),
            };
            Files {
                live: copy(match self.name {
                    Save::None => Found::Absent,
                    Save::Last => Found::Exact,
                    Save::New => found(self.new),
                    Save::Copy => found(self.copy),
                }),
                tmp: copy(if self.new.there {
                    found(self.new)
                } else {
                    Found::Absent
                }),
                bak: copy(Found::Absent),
                crash: Found::Absent,
                gods: Found::Absent,
                mended: self.copy.there,
            }
        }
    }

    impl Disk for Machine {
        type Error = ();

        fn create(&mut self) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                *self.making() = File {
                    there: true,
                    whole: false,
                    flushed: false,
                };
            }
            says
        }

        fn write(&mut self, _: &[u8]) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                self.making().whole = says.is_ok() || kani::any();
            }
            says
        }

        fn flush(&mut self) -> Result<(), ()> {
            let (_, says) = self.operation();
            let file = self.making();
            file.flushed = says.is_ok() && file.whole;
            says
        }

        fn swap(&mut self) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                self.making().there = false;
                self.name = if self.is_tw { Save::Copy } else { Save::New };
                self.name_is_sure = false;
            }
            says
        }

        fn flush_folder(&mut self) -> Result<(), ()> {
            let (_, says) = self.operation();
            self.name_is_sure |= says.is_ok();
            says
        }
    }

    #[kani::proof]
    fn a_replacement_waits_for_the_previous_file_to_be_safe() {
        let mut current = Machine::new(Save::Last);
        let mut previous = Machine::new(Save::Last);
        let result = keeping_previous(&mut current, b"now", &mut previous, b"then");
        let kept = previous.name == Save::New && previous.name_is_sure && previous.new.flushed;
        if current.name == Save::New {
            assert!(kept && current.new.flushed);
        }
        match result {
            Err(KeptError::Previous(_)) => {
                assert!(current.name == Save::Last && current.name_is_sure);
            }
            Err(KeptError::Current(Failed {
                step: Step::Create | Step::Write,
                ..
            })) => {
                assert!(current.name == Save::Last && current.name_is_sure);
                assert!(previous.name == Save::Last && previous.name_is_sure);
                kani::cover!(true, "neither generation disturbed");
            }
            Err(KeptError::Current(_)) => assert!(kept),
            Ok(_) => assert!(kept && current.name == Save::New && current.name_is_sure),
        }
        kani::cover!(result.is_ok(), "both files complete");
        kani::cover!(
            current.name == Save::New && result.is_err(),
            "a late failure"
        );
        kani::cover!(previous.name == Save::New && !kept, "uncertain backup");
    }

    #[kani::proof]
    #[kani::should_panic]
    fn replacing_before_the_previous_file_is_sure_is_noticed() {
        let mut current = Machine::new(Save::Last);
        let mut previous = Machine::new(Save::Last);
        let _ = install(&mut current, b"now");
        let _ = install(&mut previous, b"then");
        let kept = previous.name == Save::New && previous.name_is_sure;
        kani::cover!(
            current.name == Save::New && !kept,
            "the previous file was lost"
        );
        assert!(current.name != Save::New || kept);
    }

    impl Removal for Machine {
        type Error = ();

        fn unlink(&mut self) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens && self.name != Save::None {
                self.name = Save::None;
                self.name_is_sure = false;
            }
            says
        }

        fn flush_unlinked(&mut self) -> Result<(), ()> {
            self.flush_folder()
        }
    }

    /// Whoever hears that a file is gone, the first time or when they try again, does not see it again.
    fn stays_away(mut removes: impl FnMut(&mut Machine) -> bool) {
        let mut machine = Machine::new(Save::Last);
        let at_once = removes(&mut machine);
        let told = at_once || removes(&mut machine);
        machine.stops(Save::Last);
        assert!(!told || machine.name == Save::None);
        kani::cover!(at_once, "it is gone");
        kani::cover!(told && !at_once, "it is gone when somebody tries again");
        kani::cover!(!told && machine.name == Save::Last, "it is there still");
        kani::cover!(!told && machine.name == Save::None, "nobody was told");
    }

    #[kani::proof]
    fn only_the_proposed_file_confirms_a_swap() {
        let before: Option<(u8, u8)> = kani::any();
        let after: Option<(u8, u8)> = kani::any();
        let attempt: Result<(), u8> = if kani::any() {
            Ok(())
        } else {
            Err(kani::any())
        };
        let mut looked = false;
        let result = after_swap(attempt, before, || {
            looked = true;
            after
        });
        let same = match (before, after) {
            (Some((dev, ino)), Some((disk, file))) => dev == disk && ino == file,
            _ => false,
        };
        assert!(looked == (attempt.is_err() && before.is_some()));
        assert!(result == if same { Ok(()) } else { attempt });
        kani::cover!(attempt.is_err() && result.is_ok());
        kani::cover!(attempt.is_ok() && !looked);
        kani::cover!(result.is_err() && before.is_none() && after.is_none());
        kani::cover!(result.is_err() && looked && after.is_some());
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn what_is_removed_stays_away() {
        stays_away(|file| remove(file).is_ok());
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::should_panic]
    fn whoever_does_not_flush_the_folder_is_noticed() {
        stays_away(|file| file.unlink().is_ok());
    }

    /// Whatever `saves` does, it is stopped, `tw` starts, is stopped as well, and starts again.
    /// `saves` gives whether it said that the save is in place.
    fn survives(saves: impl FnOnce(&mut Machine) -> bool) {
        let before = if kani::any() { Save::Last } else { Save::None };
        let mut machine = Machine::new(before);
        let told = saves(&mut machine);
        let stopped = machine.killed;
        let mut told_by_tw = false;
        for _ in 0..2 {
            let files = machine.stops(before);
            let plan = plan(&files);
            assert!(machine.name != Save::New || machine.new.whole);
            assert!(machine.name != Save::Copy || machine.copy.whole);
            if told {
                assert!(machine.name == Save::New);
            }
            if told_by_tw {
                assert!(machine.name == Save::Copy);
            }
            if machine.name == Save::None {
                assert!(before == Save::None);
                assert!(plan.outcome != Outcome::Readable || plan.restored == Restored::Tmp);
            } else {
                assert!(plan.restored == Restored::Nothing && plan.outcome == Outcome::Readable);
            }
            if plan.restored == Restored::Tmp {
                (machine.left, machine.killed) = (kani::any(), false);
                machine.is_tw = true;
                told_by_tw = install(&mut machine, &[1]).is_ok();
                // Whatever became of that: the file that `tw` has read is there as it was.
                assert!(machine.new.there && machine.new.whole);
            }
        }
        kani::cover!(told && before == Save::Last, "the next save");
        kani::cover!(told && before == Save::None, "the first save");
        kani::cover!(told_by_tw, "the first save, by tw");
        kani::cover!(
            stopped && machine.name == Save::Last,
            "killed, and the last save is there"
        );
        kani::cover!(
            stopped && machine.name == Save::New,
            "killed, and the new save is there"
        );
        kani::cover!(!stopped && !told && machine.name == Save::Last, "it failed");
        kani::cover!(!told && machine.name == Save::None, "no save");
    }

    #[kani::proof]
    #[kani::unwind(3)]
    fn a_whole_save_is_there_whenever_it_stops() {
        survives(|disk| install(disk, &[1]).is_ok());
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::should_panic]
    fn a_swap_before_the_flush_is_noticed() {
        survives(|disk| {
            let written = disk.create().is_ok() && disk.write(&[1]).is_ok();
            let swapped = written && disk.swap().is_ok() && disk.flush().is_ok();
            swapped && disk.flush_folder().is_ok()
        });
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::should_panic]
    fn whoever_tells_before_the_folder_is_flushed_is_noticed() {
        survives(|disk| {
            let written = disk.create().is_ok() && disk.write(&[1]).is_ok();
            written && disk.flush().is_ok() && disk.swap().is_ok()
        });
    }
}
