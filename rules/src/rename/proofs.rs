use super::*;

/// A link shares the original bytes. An old mailbox at the destination is
/// distinct, even if its contents could look just like our player's mail.
#[derive(Clone, Copy, PartialEq, Eq, Debug, kani::Arbitrary)]
enum Holds {
    Nothing,
    Theirs,
    Stale,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Entry<T = Holds> {
    durable: T,
    current: T,
}

impl<T: Copy + Eq> Entry<T> {
    fn new(holds: T) -> Self {
        Entry {
            durable: holds,
            current: holds,
        }
    }

    fn change(&mut self, holds: T) {
        // Only one outstanding operation per folder entry. A second one
        // without an intervening flush would invalidate this model.
        assert!(self.durable == self.current);
        self.current = holds;
    }

    fn interrupt(&mut self, power: bool) {
        if power {
            if kani::any() {
                self.current = self.durable;
            }
            self.durable = self.current;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Files {
    record: Entry<Option<Pending<u8>>>,
    old_save: Entry,
    new_save: Entry,
    old_mail: Entry,
    new_mail: Entry,
}

impl Files {
    fn before(plan: Intent) -> Files {
        use Holds::*;
        Files {
            record: Entry::new(None),
            old_save: Entry::new(Theirs),
            new_save: Entry::new(Nothing),
            old_mail: Entry::new(if plan.letters { Theirs } else { Nothing }),
            new_mail: Entry::new(if plan.stale { Stale } else { Nothing }),
        }
    }

    fn after(plan: Intent) -> Files {
        use Holds::*;
        Files {
            record: Entry::new(None),
            old_save: Entry::new(Nothing),
            new_save: Entry::new(Theirs),
            old_mail: Entry::new(Nothing),
            new_mail: Entry::new(if plan.letters { Theirs } else { Nothing }),
        }
    }

    fn entry(&mut self, file: File, side: Side) -> &mut Entry {
        match (file, side) {
            (File::Save, Side::Former) => &mut self.old_save,
            (File::Save, Side::Latter) => &mut self.new_save,
            (File::Mail, Side::Former) => &mut self.old_mail,
            (File::Mail, Side::Latter) => &mut self.new_mail,
        }
    }
}

struct Drive {
    plan: Intent,
    files: Files,
    left: u8,
}

impl Drive {
    /// Interrupt on either side of any operation. The next boot can
    /// itself lose power before it even reads the intent.
    fn runs(&mut self) -> Result<(), ()> {
        self.left = self.left.checked_sub(1).ok_or(())?;
        Ok(())
    }

    fn check(&self, said: Option<Name>) {
        use Holds::*;
        let f = self.files;
        assert!(f.old_save.current == Theirs || f.new_save.current == Theirs);
        if self.plan.letters {
            assert!(f.old_mail.current == Theirs || f.new_mail.current == Theirs);
        }
        if let Some(pending) = f.record.current {
            assert!(pending.from == 1 && pending.to == 2 && pending.mail == self.plan);
        }
        let original = f == Files::before(self.plan);
        let renamed = f == Files::after(self.plan);
        if f.record.current.is_none() {
            // The final unlink itself may be unflushed. Everything else is exact.
            let plain = Files {
                record: Entry::new(None),
                ..f
            };
            assert!(plain == Files::before(self.plan) || plain == Files::after(self.plan));
        }
        match said {
            Some(Name::Former) => assert!(original),
            Some(Name::Latter) => assert!(renamed),
            None => (),
        }
    }

    fn interrupt(&mut self) {
        let power = kani::any();
        self.files.record.interrupt(power);
        self.files.old_save.interrupt(power);
        self.files.new_save.interrupt(power);
        self.files.old_mail.interrupt(power);
        self.files.new_mail.interrupt(power);
    }
}

fn pair(from: Entry, to: Entry) -> Pair {
    use Holds::*;
    match (from.current, to.current) {
        (Nothing, Nothing) => Pair::Neither,
        (Theirs, Nothing) => Pair::Old,
        (Nothing, _) => Pair::New,
        (Theirs, Theirs) => Pair::Same,
        (Theirs, Stale) => Pair::Separate,
        (Stale, _) => unreachable!(),
    }
}

impl Locked for Drive {
    type Key = u8;
    type Error = ();

    fn names(&self) -> (&u8, &u8) {
        (&1, &2)
    }

    fn marked(&mut self) -> Result<Option<Pending<u8>>, ()> {
        self.runs()?;
        self.files.record.durable = self.files.record.current;
        Ok(self.files.record.current)
    }

    fn begin(&mut self, plan: &Pending<u8>) -> Result<(), ()> {
        assert!(plan.mail == self.plan && plan.from == 1 && plan.to == 2);
        assert!(self.files.record.current.is_none());
        self.runs()?;
        self.files.record.change(Some(*plan));
        self.runs()?;
        self.files.record.durable = Some(*plan);
        self.runs()
    }

    fn end(&mut self) -> Result<(), ()> {
        self.runs()?;
        self.files.record.change(None);
        self.runs()?;
        self.files.record.durable = None;
        self.runs()
    }

    fn found(&mut self) -> Result<Found, ()> {
        self.runs()?;
        let f = self.files;
        Ok(Found {
            save: pair(f.old_save, f.new_save),
            mail: pair(f.old_mail, f.new_mail),
        })
    }

    fn link(&mut self, file: File) -> Result<(), ()> {
        self.runs()?;
        let source = self.files.entry(file, Side::Former).current;
        let destination = self.files.entry(file, Side::Latter);
        assert_eq!(source, Holds::Theirs);
        assert_eq!(destination.current, Holds::Nothing);
        destination.change(source);
        self.runs()
    }

    fn flush(&mut self, file: File, side: Side) -> Result<(), ()> {
        self.runs()?;
        let entry = self.files.entry(file, side);
        entry.durable = entry.current;
        self.runs()
    }

    fn remove(&mut self, file: File, side: Side) -> Result<(), ()> {
        self.runs()?;
        let entry = self.files.entry(file, side);
        assert_ne!(entry.current, Holds::Nothing);
        if side == Side::Latter {
            assert_eq!(entry.current, Holds::Stale);
        }
        entry.change(Holds::Nothing);
        self.flush(file, side)
    }
}

impl Files {
    /// What another boot may find. At most one entry is between a
    /// change and its flush. Both names of a file hold the very same
    /// bytes during a move. Old mail at the chosen name is distinct.
    fn recoverable(self, request: Pending<u8>) -> bool {
        use Holds::*;
        let mine = Entry::new(Theirs);
        let empty = Entry::new(Nothing);
        let adding = Entry {
            durable: Nothing,
            current: Theirs,
        };
        let removing = Entry {
            durable: Theirs,
            current: Nothing,
        };
        let clearing = Entry {
            durable: Stale,
            current: Nothing,
        };

        let plan = request.mail;
        let letters = if plan.letters { mine } else { empty };
        let stale = if plan.stale { Entry::new(Stale) } else { empty };
        let original = self.old_mail == letters && self.new_mail == stale;
        let moved = self.old_mail == empty && self.new_mail == letters;
        let mark = Some(request);

        // Only the mark can be unsettled at either complete name.
        if (self.old_save == mine && self.new_save == empty && original)
            || (self.old_save == empty && self.new_save == mine && moved)
        {
            return (self.record.current.is_none() || self.record.current == mark)
                && (self.record.durable.is_none() || self.record.durable == mark);
        }
        if self.record != Entry::new(mark) {
            return false;
        }
        if self.new_save == adding {
            return self.old_save == mine && original;
        }
        if self.old_save == removing {
            return self.new_save == mine && moved;
        }

        // All changes to the mail are between two durable save names.
        self.old_save == mine
            && self.new_save == mine
            && (original
                || moved
                || (self.old_mail == letters
                    && (self.new_mail == empty || (plan.stale && self.new_mail == clearing)))
                || (plan.letters && self.old_mail == mine && self.new_mail == adding)
                || (plan.letters
                    && (self.old_mail == mine || self.old_mail == removing)
                    && self.new_mail == mine))
    }
}

/// A failure may follow a successful operation. Check both the state a
/// process leaves behind and what survives independent directory losses.
/// Every quiet attempt must finish. A name already settled cannot change.
fn check_cut(
    disk: &mut Drive,
    request: Pending<u8>,
    answer: Result<Name, Halt<()>>,
    quiet: bool,
    settled: Option<Files>,
) {
    if let Err(error) = &answer {
        assert!(!quiet && *error == Halt::Io(()));
    }
    let said = answer.ok();
    let check = |drive: &Drive| {
        drive.check(said);
        assert!(drive.files.recoverable(request));
        if let Some(expected) = settled {
            assert!(drive.files == expected);
        }
    };
    check(disk);
    disk.interrupt();
    check(disk);
}

/// Base case. The real command can fail at any before or after edge.
#[kani::proof]
#[kani::unwind(6)]
fn the_first_cut_can_always_be_resumed() {
    let plan: Intent = kani::any();
    let request = Pending {
        from: 1,
        to: 2,
        mail: plan,
    };
    let mut disk = Drive {
        plan,
        files: Files::before(plan),
        left: kani::any(),
    };
    let quiet = disk.left == u8::MAX;
    let answer = request.change(&mut disk);
    assert_ne!(answer, Ok(Name::Former));
    kani::cover!(answer == Ok(Name::Latter) && plan.letters && plan.stale);
    kani::cover!(answer.is_err() && disk.files.new_save.current != disk.files.new_save.durable);
    kani::cover!(answer.is_err() && disk.files.record.current != disk.files.record.durable);
    check_cut(&mut disk, request, answer, quiet, None);
}

/// Induction step. Start at any recoverable boundary. A cut leaves
/// another such boundary, including on the second and every later boot.
#[kani::proof]
#[kani::unwind(6)]
fn the_letters_follow_the_only_name() {
    let plan: Intent = kani::any();
    let request = Pending {
        from: 1,
        to: 2,
        mail: plan,
    };
    let entry = || Entry {
        durable: kani::any(),
        current: kani::any(),
    };
    let files = Files {
        record: Entry {
            durable: kani::any::<bool>().then_some(request),
            current: kani::any::<bool>().then_some(request),
        },
        old_save: entry(),
        new_save: entry(),
        old_mail: entry(),
        new_mail: entry(),
    };
    kani::assume(files.recoverable(request));
    let settled = (files == Files::before(plan) || files == Files::after(plan)).then_some(files);
    let mut disk = Drive {
        plan,
        files,
        left: kani::any(),
    };
    let quiet = disk.left == u8::MAX;
    let answer = request.resume(&mut disk);
    kani::cover!(quiet && answer == Ok(Name::Former) && plan.letters && plan.stale);
    kani::cover!(
        quiet && answer == Ok(Name::Latter) && files.new_save.current != files.new_save.durable
    );
    kani::cover!(
        quiet && answer == Ok(Name::Latter) && files.old_save.current != files.old_save.durable
    );
    kani::cover!(quiet && files.new_mail.current != files.new_mail.durable);
    kani::cover!(quiet && files.old_mail.current != files.old_mail.durable);
    kani::cover!(quiet && files.record.current.is_none() && files.record.durable.is_some());
    kani::cover!(answer.is_err() && disk.files.record.current != disk.files.record.durable);
    check_cut(&mut disk, request, answer, quiet, settled);
}

/// Retain the joint witnesses on the real command, a failed boot and
/// a quiet boot. The two proofs above already cover every cut position.
#[kani::proof]
#[kani::unwind(6)]
fn two_cuts_and_a_quiet_boot() {
    let plan = Intent {
        letters: kani::any(),
        stale: true,
    };
    let request = Pending {
        from: 1,
        to: 2,
        mail: plan,
    };
    // Right after publishing the record, or after flushing the new name.
    let mut disk = Drive {
        plan,
        files: Files::before(plan),
        left: if kani::any() { 3 } else { 8 },
    };
    let said = request.change(&mut disk).ok();
    assert!(said.is_none());
    disk.check(said);
    disk.interrupt();
    disk.check(said);
    disk.left = 1;
    let first = request.resume(&mut disk).ok();
    assert!(first.is_none());
    disk.check(first);
    disk.interrupt();
    disk.check(first);
    disk.left = u8::MAX;
    let last = request.resume(&mut disk).unwrap();
    disk.check(Some(last));
    disk.interrupt();
    disk.check(Some(last));
    kani::cover!(last == Name::Former && plan.letters && plan.stale);
    kani::cover!(last == Name::Latter && plan.letters && plan.stale);
    kani::cover!(last == Name::Latter && !plan.letters && plan.stale);
    kani::cover!(last == Name::Latter && said.is_none() && first.is_none());
}

#[kani::proof]
fn only_a_complete_name_can_be_used() {
    use Next::*;
    use Pair::*;
    let (intent, save, letters): (Intent, Pair, Pair) = kani::any();
    let action = intent.next(save, letters);
    let initial = Found {
        save,
        mail: letters,
    };
    let request = Pending::for_move(1_u8, 2, initial);
    assert!(request.is_some() == (save == Old && letters != Same));
    if let Some(request) = request {
        assert!(request.choose(initial) == KeepOld);
        assert!(request.from == 1 && request.to == 2);
    }
    assert!(Pending::for_move(1_u8, 1, initial).is_none());
    kani::cover!(action == KeepOld);
    kani::cover!(action == KeepNew && intent.letters);
    kani::cover!(action == RemoveStale && !intent.letters);
    kani::cover!(action == RemoveStale && intent.letters);
    kani::cover!(action == LinkLetters);
    kani::cover!(action == RemoveOldLetters);
    kani::cover!(action == RemoveOldSave);
    kani::cover!(action == Stop);
    if matches!(save, Neither | Separate) {
        assert_eq!(action, Stop);
    }
    let mail_follows = if intent.letters {
        letters == New
    } else {
        letters == Neither
    };
    match action {
        KeepOld => {
            assert_eq!(save, Old);
            assert_ne!(letters, Same);
            assert_eq!(intent.letters, matches!(letters, Old | Separate));
            assert_eq!(intent.stale, matches!(letters, New | Separate));
        }
        KeepNew => {
            assert!(save == New && mail_follows);
        }
        RemoveOldSave => {
            assert!(save == Same && mail_follows);
        }
        RemoveStale => {
            assert!(intent.stale && save == Same);
            assert_eq!(letters, if intent.letters { Separate } else { New });
        }
        LinkLetters => assert!(intent.letters && save == Same && letters == Old),
        RemoveOldLetters => assert!(intent.letters && save == Same && letters == Same),
        Stop => {}
    }
}

/// With somebody else's record in place the caller may check it, but
/// must neither inspect the player files nor make any change.
struct Other(Option<Pending<u8>>);

impl Locked for Other {
    type Key = u8;
    type Error = ();

    fn names(&self) -> (&u8, &u8) {
        (&1, &2)
    }

    fn marked(&mut self) -> Result<Option<Pending<u8>>, ()> {
        Ok(self.0)
    }

    fn begin(&mut self, _: &Pending<u8>) -> Result<(), ()> {
        panic!("replaced another change")
    }

    fn end(&mut self) -> Result<(), ()> {
        panic!("removed another change")
    }

    fn found(&mut self) -> Result<Found, ()> {
        panic!("inspected the wrong pair")
    }

    fn link(&mut self, _: File) -> Result<(), ()> {
        panic!("linked the wrong pair")
    }

    fn flush(&mut self, _: File, _: Side) -> Result<(), ()> {
        panic!("published the wrong pair")
    }

    fn remove(&mut self, _: File, _: Side) -> Result<(), ()> {
        panic!("removed the wrong file")
    }
}

/// Two different pairs can have the same mail. Even for the same pair,
/// the plan on disk must say exactly what was agreed for that mail.
#[kani::proof]
#[kani::unwind(6)]
fn a_different_move_cannot_be_finished() {
    let pending = Pending {
        from: 1_u8,
        to: 2,
        mail: kani::any(),
    };
    let other = Pending {
        from: kani::any(),
        to: kani::any(),
        mail: kani::any(),
    };
    kani::assume(other != pending);
    let same_names = (other.from, other.to) == (pending.from, pending.to);
    let mut disk = Other(Some(other));
    kani::cover!(other.from == 1 && other.to == 3 && pending.mail == other.mail);
    kani::cover!(other.from == 2 && other.to == 1);
    kani::cover!(same_names && other.mail.letters == pending.mail.letters);
    kani::cover!(same_names && other.mail.stale == pending.mail.stale);
    assert!(pending.resume(&mut disk) == Err(Halt::OtherRecord));
    assert!(pending.change(&mut disk) == Err(Halt::OtherRecord));
    if !same_names {
        assert!(other.resume(&mut disk) == Err(Halt::OtherRecord));
        // Even a free record slot cannot authorize a different pair.
        let mut clear = Other(None);
        assert!(other.resume(&mut clear) == Err(Halt::OtherRecord));
        assert!(other.change(&mut clear) == Err(Halt::OtherRecord));
        assert!(clear.0.is_none());
    }
    assert!(disk.0 == Some(other));
}
