//! How a save takes the place of the last one.
//!
//! The process can be killed at any moment, and the machine can lose power. Those are two promises,
//! and [`install`] keeps both: after either, NAME is the last save or the new one, with all its
//! bytes, and [`Installed`] says that it is the new one. After a kill, what a system call has done is
//! done. After a loss of power only what was flushed is sure, so the bytes are flushed before the
//! file is NAME, and the folder before anybody hears of it. `spec/install.spock` has the model.
//!
//! What this does not do: keep two of these for one character apart, and tell a disk that lies. The
//! first is up to whoever has the [`Disk`].

/// The files of one character: NAME, which a login reads, and NAME.tmp beside it, which nobody
/// reads.
pub trait Disk {
    type Error;

    /// There is a new and empty NAME.tmp. One that was there is taken away and not emptied: after a
    /// loss of power it can be the same file as NAME, under another name.
    fn create(&mut self) -> Result<(), Self::Error>;

    /// All of these bytes are in NAME.tmp. After an error there may be some of them.
    fn write(&mut self, save: &[u8]) -> Result<(), Self::Error>;

    /// The bytes of NAME.tmp have reached the disk.
    fn flush(&mut self) -> Result<(), Self::Error>;

    /// NAME.tmp is NAME, in one step for whoever looks. After an error it may be so all the same.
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
/// its bytes. In either case the way out is [`install`] again, from the beginning: a system may say
/// that a second flush of the same file went well, although it has lost what it could not write.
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
    put_in_place(disk)
}

/// The same for a save that is written already, such as one that a server left when it was killed.
/// Nobody knows whether its bytes have reached the disk.
pub fn put_in_place<D: Disk>(disk: &mut D) -> Result<Installed, Failed<D::Error>> {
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

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::recovery::{Copy, Files, Found, Outcome, Restored, plan};

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Save {
        None,
        Last,
        New,
    }

    /// A program that is killed at any moment, on a disk of which any operation can fail.
    struct Machine {
        /// How many operations there are before the kill.
        left: u8,
        killed: bool,
        /// What NAME is, for whoever looks, and whether it is that on the disk.
        name: Save,
        name_is_sure: bool,
        /// Whether NAME.tmp is there.
        tmp: bool,
        /// Whether the file of the new save has all its bytes, for whoever looks and on the disk.
        whole: bool,
        flushed: bool,
    }

    impl Machine {
        fn new(name: Save) -> Machine {
            Machine {
                left: kani::any(),
                killed: false,
                name,
                name_is_sure: true,
                tmp: kani::any(),
                whole: kani::any(),
                flushed: false,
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
                    // The old name comes back, and with it NAME.tmp.
                    self.name = before;
                    self.tmp = true;
                }
                self.whole = self.flushed || self.whole && kani::any();
                self.flushed = self.whole;
                self.name_is_sure = true;
            }
            let new = if self.whole {
                Found::Exact
            } else if kani::any() {
                Found::Cut
            } else {
                Found::Damaged
            };
            let copy = |found| Copy {
                found,
                older_than_crash: kani::any(),
            };
            Files {
                live: copy(match self.name {
                    Save::None => Found::Absent,
                    Save::Last => Found::Exact,
                    Save::New => new,
                }),
                tmp: copy(if self.tmp { new } else { Found::Absent }),
                bak: copy(Found::Absent),
                crash: Found::Absent,
                gods: Found::Absent,
                mended: kani::any(),
            }
        }
    }

    impl Disk for Machine {
        type Error = ();

        fn create(&mut self) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                (self.tmp, self.whole, self.flushed) = (true, false, false);
            }
            says
        }

        fn write(&mut self, _: &[u8]) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                self.whole = says.is_ok() || kani::any();
            }
            says
        }

        fn flush(&mut self) -> Result<(), ()> {
            let (_, says) = self.operation();
            self.flushed = says.is_ok() && self.whole;
            says
        }

        fn swap(&mut self) -> Result<(), ()> {
            let (happens, says) = self.operation();
            if happens {
                (self.name, self.name_is_sure, self.tmp) = (Save::New, false, false);
            }
            says
        }

        fn flush_folder(&mut self) -> Result<(), ()> {
            let (_, says) = self.operation();
            self.name_is_sure |= says.is_ok();
            says
        }
    }

    /// Whatever `saves` does, it is stopped, `tw` starts, is stopped as well, and starts again.
    /// `saves` gives whether it said that the save is in place.
    fn survives(saves: impl FnOnce(&mut Machine) -> bool) {
        let before = if kani::any() { Save::Last } else { Save::None };
        let mut machine = Machine::new(before);
        let told = saves(&mut machine);
        let stopped = machine.killed;
        for _ in 0..2 {
            let files = machine.stops(before);
            let plan = plan(&files);
            assert!(machine.name != Save::New || machine.whole);
            if told {
                assert!(machine.name == Save::New);
            }
            if machine.name == Save::None {
                assert!(before == Save::None);
                assert!(plan.outcome != Outcome::Readable || plan.restored == Restored::Tmp);
            } else {
                assert!(plan.restored == Restored::Nothing && plan.outcome == Outcome::Readable);
            }
            if plan.restored == Restored::Tmp {
                (machine.left, machine.killed) = (kani::any(), false);
                let _ = put_in_place(&mut machine);
            }
        }
        kani::cover!(told && before == Save::Last, "the next save");
        kani::cover!(told && before == Save::None, "the first save");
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
