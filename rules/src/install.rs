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

/// A file that is to go, and what is in it with it.
pub trait Removal {
    type Error;

    /// The file is not there any more, for whoever looks. If it was not there, that is done. After an error
    /// it may be so all the same.
    fn unlink(&mut self) -> Result<(), Self::Error>;

    /// That has reached the disk: its folder is flushed.
    fn flush_unlinked(&mut self) -> Result<(), Self::Error>;
}

/// The file is gone, and no loss of power brings it back. After an error nobody knows whether it is there,
/// and the way out is this again.
pub fn remove<R: Removal>(file: &mut R) -> Result<(), R::Error> {
    match file.unlink() {
        Ok(()) => file.flush_unlinked(),
        Err(why) => Err(why),
    }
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
