//! Two file maps in memory, sharing bytes only through a link. The slot for the
//! unfinished change is separate from both. Power loss is in spec/rename.spock.

use std::collections::BTreeMap;
use std::sync::Arc;

use game::save::FileName;
use game::session::{Name, NotRenamed};
use rules::rename::{File, Found, Halt, Locked, Name as Owner, Pair, Pending, Side};

pub(super) type Files = BTreeMap<FileName, Arc<[u8]>>;

#[derive(Default)]
pub(super) struct Store {
    pub saves: Files,
    pub letters: Files,
    record: Option<Pending<FileName>>,
}

pub(super) fn letter(to: &FileName, number: u16) -> Arc<[u8]> {
    let item = game::save::Item {
        number,
        kind: 9,
        wear: 1,
        weight: 1,
        name: game::save::LongText::cut(b"golden ring").0,
        short_description: game::save::LongText::cut(b"the golden ring").0,
        ..game::save::Item::default()
    };
    game::mail::file::add(&[], b"Propsender", to.as_str().as_bytes(), 0, &item)
        .unwrap()
        .into()
}

struct Chosen<'a> {
    store: &'a mut Store,
    old: &'a FileName,
    new: &'a FileName,
    interrupt: bool,
}

impl Store {
    pub fn change(
        &mut self,
        old: &FileName,
        new: &FileName,
        interrupt: bool,
    ) -> Result<(), NotRenamed<()>> {
        assert_ne!(old, new, "capital letters move no file");
        assert!(self.record.is_none());
        if self.saves.contains_key(new) {
            return Err(NotRenamed::Taken);
        }
        let save = Arc::clone(&self.saves[old]);
        let mail = self.letters.get(old).cloned();
        let mut disk = Chosen {
            store: self,
            old,
            new,
            interrupt,
        };
        let request = Pending::for_move(old.clone(), new.clone(), disk.found().unwrap()).unwrap();
        let outcome = request.change(&mut disk);
        if interrupt {
            assert_eq!(outcome, Err(Halt::Io(())));
            // A new process has only its record. The two saves share their bytes
            // and neither is in use until the record has been settled.
            assert!(Arc::ptr_eq(&self.saves[old], &self.saves[new]));
            assert_eq!(self.recover(), Some(Owner::Latter));
        } else {
            assert_eq!(outcome, Ok(Owner::Latter));
        }
        assert_eq!(self.recover(), None);
        assert!(!self.saves.contains_key(old) && !self.letters.contains_key(old));
        assert!(Arc::ptr_eq(&self.saves[new], &save));
        assert_eq!(self.letters.get(new), mail.as_ref());

        // The next ordinary save has yet to happen. A read already knows
        // their new name from the file, even though its bytes are unchanged.
        let (original, _) = game::save::read(&self.saves[new]).unwrap().accept_losses();
        let name = Name::saved(new.as_str().as_bytes().to_vec());
        let (moved, was) = original.out_of(&name);
        assert!(was.is_some());
        let inside = &moved.save().character.names;
        assert!(inside.name.as_bytes().eq_ignore_ascii_case(name.as_bytes()));
        assert_eq!(inside.name, inside.short_description);
        Ok(())
    }

    fn recover(&mut self) -> Option<Owner> {
        let pending = self.record.clone()?;
        let mut disk = Chosen {
            store: self,
            old: &pending.from,
            new: &pending.to,
            interrupt: false,
        };
        Some(pending.resume(&mut disk).unwrap())
    }
}

impl Chosen<'_> {
    fn files(&mut self, file: File) -> &mut Files {
        match file {
            File::Save => &mut self.store.saves,
            File::Mail => &mut self.store.letters,
        }
    }

    fn pair(&self, files: &Files) -> Pair {
        match (files.get(self.old), files.get(self.new)) {
            (None, None) => Pair::Neither,
            (Some(_), None) => Pair::Old,
            (None, Some(_)) => Pair::New,
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => Pair::Same,
            _ => Pair::Separate,
        }
    }
}

impl Locked for Chosen<'_> {
    type Key = FileName;
    type Error = ();

    fn names(&self) -> (&FileName, &FileName) {
        (self.old, self.new)
    }
    fn marked(&mut self) -> Result<Option<Pending<FileName>>, ()> {
        Ok(self.store.record.clone())
    }
    fn begin(&mut self, plan: &Pending<FileName>) -> Result<(), ()> {
        assert!(self.store.record.replace(plan.clone()).is_none());
        Ok(())
    }
    fn end(&mut self) -> Result<(), ()> {
        assert!(self.store.record.take().is_some());
        Ok(())
    }
    fn found(&mut self) -> Result<Found, ()> {
        Ok(Found {
            save: self.pair(&self.store.saves),
            mail: self.pair(&self.store.letters),
        })
    }
    fn link(&mut self, file: File) -> Result<(), ()> {
        let (old, new) = (self.old, self.new);
        let files = self.files(file);
        let same = Arc::clone(&files[old]);
        assert!(files.insert(new.clone(), same).is_none());
        if self.interrupt && file == File::Save {
            return Err(());
        }
        Ok(())
    }
    fn flush(&mut self, _: File, _: Side) -> Result<(), ()> {
        Ok(())
    }
    fn remove(&mut self, file: File, side: Side) -> Result<(), ()> {
        let name = match side {
            Side::Former => self.old,
            Side::Latter => self.new,
        };
        assert!(self.files(file).remove(name).is_some());
        Ok(())
    }
}
