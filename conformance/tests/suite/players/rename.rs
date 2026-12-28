//! A second, empty library for our player's files. Every file in it
//! belongs to this one case. Power loss is in spec/rename.spock.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use conformance::disk::Folder;
use game::save::FileName;
use game::session::{Name, NotRenamed};
use machine::install::rename::{self, Answer};
use rules::rename::Name as Owner;
use tw::runtime::{Recovery, recover_saves};

pub(super) fn letter(to: &FileName, number: u16) -> Vec<u8> {
    let item = game::save::Item {
        number,
        kind: 9,
        wear: 1,
        weight: 1,
        name: game::save::LongText::cut(b"golden ring").0,
        short_description: game::save::LongText::cut(b"the golden ring").0,
        ..game::save::Item::default()
    };
    game::mail::file::add(&[], b"Propsender", to.as_str().as_bytes(), 0, &item).unwrap()
}

pub(super) fn contents(file: &Path) -> Option<Vec<u8>> {
    match fs::read(file) {
        Ok(bytes) => Some(bytes),
        Err(why) if why.kind() == ErrorKind::NotFound => None,
        Err(why) => panic!("{}: {why}", file.display()),
    }
}

pub(super) fn change(
    ours: &Folder,
    old: &FileName,
    new: &FileName,
    interrupt: bool,
) -> Result<(), NotRenamed<()>> {
    assert_ne!(old, new, "capital letters move no file");
    let lib = &ours.0;
    let root = lib.parent().unwrap();
    let from = ours.save(old).name;
    let to = ours.save(new).name;
    let before = || {
        [
            contents(&from),
            contents(&to),
            contents(&lib.join(old.mail())),
            contents(&lib.join(new.mail())),
        ]
    };
    let [save, other, mail, stale] = before();
    assert!(save.is_some());
    if other.is_none() && mail.is_some() && stale.is_none() {
        // An absent save keeps the system reason for the god's log.
        let absent = FileName::of(b"PropAbsent").unwrap();
        let moved = rename::change(lib, &absent, new).unwrap();
        assert!(
            matches!(moved, Answer::Kept(why) if why.kind() == ErrorKind::NotFound
            && why.raw_os_error().is_some())
        );
        // Only this case's empty destination for letters is unavailable.
        let target = lib.join(new.mail());
        let folder = target.parent().unwrap();
        let original = before();
        fs::remove_dir(folder).unwrap();
        let moved = rename::change(lib, old, new).unwrap();
        assert!(matches!(moved, Answer::Kept(why) if why.kind() == ErrorKind::NotFound));
        machine::install::ready(lib).unwrap();
        assert_eq!(before(), original);
        fs::create_dir(folder).unwrap();
        crate::cover(true, "the folder is missing");
    }
    if interrupt && other.is_none() {
        // A restart knows only this flat record and what files are there.
        let record = lib.join(".name-change");
        let mut bytes = [0; 34];
        bytes[0] = 1;
        bytes[1] = u8::from(mail.is_some()) | (u8::from(stale.is_some()) << 1);
        for (start, name) in [(2, old), (18, new)] {
            let word = name.as_str().as_bytes();
            bytes[start..start + word.len()].copy_from_slice(word);
        }
        let unchanged = before();
        fs::write(lib.join(".name-change.tmp"), &bytes[..4]).unwrap();
        machine::install::ready(lib).unwrap();
        assert_eq!(recover_saves(root).unwrap(), Recovery::default());
        fs::write(&record, &bytes[..33]).unwrap();
        assert!(recover_saves(root).is_err());
        assert_eq!(before(), unchanged);
        // Killed just before the first link. The old name remains theirs.
        fs::write(&record, bytes).unwrap();
        assert!(machine::install::ready(lib).is_err());
        assert_eq!(
            recover_saves(root).unwrap().change_of_name,
            Some(Owner::Former)
        );
        assert_eq!(before(), unchanged);
        machine::install::ready(lib).unwrap();
        // Equal contents are not evidence of shared ownership.
        fs::write(&record, bytes).unwrap();
        fs::copy(&from, &to).unwrap();
        let separate = before();
        assert!(recover_saves(root).is_err());
        assert_eq!(before(), separate);
        assert!(machine::install::ready(lib).is_err());
        fs::remove_file(&to).unwrap();
        // Killed just after linking, before touching either mailbox.
        fs::hard_link(&from, &to).unwrap();
        assert_eq!(
            recover_saves(root).unwrap().change_of_name,
            Some(Owner::Latter)
        );
    } else {
        match rename::change(lib, old, new).unwrap() {
            Answer::Taken => {
                assert!(other.is_some());
                assert_eq!(before(), [save, other, mail, stale]);
                return Err(NotRenamed::Taken);
            }
            Answer::Changed(None) => assert!(other.is_none()),
            Answer::Changed(Some(why)) | Answer::Kept(why) => panic!("{why}"),
        }
    }
    machine::install::ready(lib).unwrap();
    assert_eq!(recover_saves(root).unwrap(), Recovery::default());
    assert_eq!(before(), [None, save, None, mail]);

    // The next ordinary save has yet to happen. A read already knows
    // their new name from the file, even though its bytes are unchanged.
    let bytes = fs::read(to).unwrap();
    let (original, _) = game::save::read(&bytes).unwrap().accept_losses();
    let name = Name::saved(new.as_str().as_bytes().to_vec());
    let (moved, was) = original.out_of(&name);
    assert!(was.is_some());
    let inside = &moved.save().character.names;
    assert!(inside.name.as_bytes().eq_ignore_ascii_case(name.as_bytes()));
    assert_eq!(inside.name, inside.short_description);
    Ok(())
}
