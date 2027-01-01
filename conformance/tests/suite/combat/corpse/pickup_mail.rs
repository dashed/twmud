//! Recovery handoff when one player image carries both a corpse pickup and
//! collected mail: the pickup receipt passes its exact link to the collection
//! receipt while a mailbox pin guards against replacement or premature removal.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use conformance::corpse::{COPY, Ours};
use conformance::playable::{item, plain_character};
use conformance::scratch;
use game::save::FileName;
use machine::install::{Place, ready};
use tw::runtime::{DirLock, recover_saves};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Cut {
    Draft,
    BeforePin,
    Staged,
    Published,
    Cleaned,
    Sealed,
    LastLink,
    Offered,
    MailGone,
    Unpinned,
    Retired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    None,
    ReplaceMail,
    ReplacePlayer,
    BadPlayer,
    ForeignPlayer,
    OldCollection,
    OldPickup,
    OrphanPin,
    NoPin,
    OtherName,
    OtherReceipt,
    NoLetter,
    CompetingSave,
}

pub(super) fn images() -> [Vec<u8>; 4] {
    let mut ours = Ours::default();
    let corpse = ours.new_corpse(1, "Propben", "a ring");
    ours.is_kept(corpse).unwrap();
    let body = ours.copy().unwrap().clone();
    let mut player = plain_character("propann");
    player.objects.clear();
    let old = player.encode();
    let mut chart = item(2, -1);
    chart.short = b"a chart".to_vec();
    let mut ring = item(1, -1);
    ring.short = b"a ring".to_vec();
    player.objects = vec![ring, chart];
    let new = player.encode();
    let read = game::save::read(&new).unwrap().exact().unwrap();
    let (_, _, chart) = read.save().items.iter().last().unwrap();
    let mut letter = savefile::mail::add(&[], b"Propben", b"Propann", 7, chart).unwrap();
    // Complete letters followed by a partial envelope remain collectable.
    letter.push(letter[0]);
    let read = savefile::mail::read(&letter).unwrap();
    assert_eq!(read.letters.len(), 1);
    assert!(read.has_half);
    [old, new, body, letter]
}

fn check(root: &Path, cut: Cut, change: Change, [old, new, body, letter]: &[Vec<u8>; 4]) {
    use Change::*;
    use Cut::*;
    let _locked = DirLock::acquire(root).unwrap();
    let lib = root.join("lib");
    let name = FileName::of(b"propann").unwrap();
    let player = Place::of_player(&lib, name.as_str()).name;
    let ben = Place::of_player(&lib, "propben").name;
    fs::create_dir_all(ben.parent().unwrap()).unwrap();
    let unrelated = plain_character("propben").encode();
    fs::write(&ben, &unrelated).unwrap();
    let mail = lib.join(name.mail());
    let corpse = lib.join(COPY);
    let home = lib.join("players.d");
    fs::create_dir_all(player.parent().unwrap()).unwrap();
    fs::create_dir_all(mail.parent().unwrap()).unwrap();
    let pin = home.join(".collected-mail");
    let owner = home.join(".owner");
    let draft = home.join(".giving-collect-empty-propann");
    let sealed = home.join(".giving-done-collect-empty-propann");
    let offered = home.join(".receiving-pickup-propann");
    let residual = home.join(".residual");
    let remove = home.join(".deleting");
    let taking = player.with_extension("taking");
    let before = cut < Published;
    fs::write(&player, old).unwrap();
    fs::write(&mail, letter).unwrap();
    fs::write(&corpse, body).unwrap();
    fs::write(&draft, new).unwrap();
    if cut >= BeforePin {
        fs::hard_link(&draft, &taking).unwrap();
        fs::hard_link(&corpse, &owner).unwrap();
        fs::write(&residual, []).unwrap();
        fs::hard_link(&residual, &remove).unwrap();
    }
    if cut >= Staged {
        fs::hard_link(&mail, &pin).unwrap();
    }
    if cut >= Published {
        fs::rename(&taking, &player).unwrap();
    }
    if cut >= Cleaned {
        fs::remove_file(&corpse).unwrap();
    }
    if cut >= Sealed {
        fs::rename(&draft, &sealed).unwrap();
    }
    if cut >= LastLink {
        for path in [&owner, &remove, &residual] {
            fs::remove_file(path).unwrap();
        }
    }
    if cut >= Offered {
        fs::rename(&sealed, &offered).unwrap();
    }
    if cut >= MailGone {
        fs::remove_file(&mail).unwrap();
    }
    if cut >= Unpinned {
        fs::remove_file(&pin).unwrap();
    }
    if cut >= Retired {
        fs::remove_file(&offered).unwrap();
    }
    let received = if cut < Sealed {
        &draft
    } else if cut < Offered {
        &sealed
    } else {
        &offered
    };
    if !before && cut < Retired {
        assert_eq!(
            fs::metadata(received).unwrap().ino(),
            fs::metadata(&player).unwrap().ino()
        );
    }
    if change != None {
        let older = home.join(".giving-empty-propann");
        let other = home.join(".receiving-pickup-propben");
        let extra = home.join(".receiving-propann");
        let misplaced = player.with_extension("bak");
        match change {
            ReplaceMail => {
                fs::remove_file(&mail).unwrap();
                fs::write(&mail, letter).unwrap();
                assert_ne!(
                    fs::metadata(&mail).unwrap().ino(),
                    fs::metadata(&pin).unwrap().ino()
                );
            }
            ReplacePlayer => {
                fs::remove_file(&player).unwrap();
                fs::write(&player, new).unwrap();
                assert_ne!(
                    fs::metadata(&player).unwrap().ino(),
                    fs::metadata(received).unwrap().ino()
                );
            }
            BadPlayer => fs::write(&player, b"partial").unwrap(),
            ForeignPlayer => fs::write(&player, &unrelated).unwrap(),
            OldCollection => fs::rename(received, &extra).unwrap(),
            OldPickup => fs::rename(received, &older).unwrap(),
            OrphanPin => fs::remove_file(received).unwrap(),
            NoPin => fs::remove_file(&pin).unwrap(),
            OtherName => fs::rename(received, &other).unwrap(),
            OtherReceipt => fs::write(&extra, old).unwrap(),
            NoLetter => fs::write(&mail, &letter[..1]).unwrap(),
            CompetingSave => fs::write(&misplaced, old).unwrap(),
            None => unreachable!(),
        }
        let watch = || {
            [
                &player, &mail, &corpse, &pin, &owner, &residual, &remove, &taking, &draft,
                &sealed, &offered, &extra, &other, &misplaced, &ben, &older,
            ]
            .map(|path| {
                if path.try_exists().unwrap() {
                    Some((fs::metadata(path).unwrap().ino(), fs::read(path).unwrap()))
                } else {
                    Option::None
                }
            })
        };
        let expected = watch();
        for _ in 0..2 {
            assert!(recover_saves(root).is_err(), "admitted {cut:?} {change:?}");
            assert!(ready(&lib).is_err(), "released {cut:?} {change:?}");
            assert_eq!(watch(), expected, "altered {cut:?} {change:?}");
        }
        return;
    }
    for _ in 0..2 {
        let _ = recover_saves(root).unwrap();
        ready(&lib).unwrap();
        assert_eq!(&fs::read(&player).unwrap(), if before { old } else { new });
        assert_eq!(fs::read(&ben).unwrap(), unrelated);
        assert_eq!(corpse.try_exists().unwrap(), before, "{cut:?} corpse");
        assert_eq!(mail.try_exists().unwrap(), before, "{cut:?} mail");
        if before {
            assert_eq!(&fs::read(&corpse).unwrap(), body);
            assert_eq!(&fs::read(&mail).unwrap(), letter);
        }
        for path in [
            &draft, &sealed, &offered, &pin, &owner, &residual, &remove, &taking,
        ] {
            assert!(!path.try_exists().unwrap(), "unfinished {cut:?} {path:?}");
        }
    }
}

#[test]
fn the_same_player_receipt_finishes_both_transfers() {
    use Change::*;
    use Cut::*;
    let parent = scratch("pickup-mail");
    let data = images();
    let run = |cut, change| {
        let folder = parent.join(format!("{cut:?}-{change:?}"));
        check(&folder, cut, change, &data);
    };
    for cut in [
        Draft, BeforePin, Staged, Published, Cleaned, Sealed, LastLink, Offered, MailGone,
        Unpinned, Retired,
    ] {
        run(cut, None);
    }
    for cut in [Published, LastLink, Offered] {
        for change in [
            ReplaceMail,
            ReplacePlayer,
            NoPin,
            BadPlayer,
            OtherReceipt,
            CompetingSave,
        ] {
            run(cut, change);
        }
    }
    run(Published, OldPickup);
    run(Offered, OldCollection);
    run(Offered, OrphanPin);
    run(Offered, ForeignPlayer);
    run(Offered, OtherName);
    run(Staged, NoLetter);
    use Work::*;
    for work in [
        Receive,
        Half,
        Changed,
        Restart,
        RefusePickup,
        RefuseSource,
        RefuseMail,
    ] {
        transfer(&parent.join(format!("{work:?}")), work, &data);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Work {
    Receive,
    Half,
    Changed,
    Restart,
    RefusePickup,
    RefuseSource,
    RefuseMail,
}

pub(super) fn partial() -> (Vec<u8>, Vec<u8>) {
    let mut world = Ours::default();
    let body = world.new_corpse(1, "Propben", "a ring");
    let _ = world.new_corpse(1, "Propcid", "a sword");
    world.takes(world.one("a sword"), game::world::live::Place::Inside(body));
    world.is_kept(body).unwrap();
    let previous = world.copy().unwrap().clone();
    world.takes(world.one("a ring"), world.room(2));
    world.is_kept(body).unwrap();
    (previous, world.copy().unwrap().clone())
}

fn transfer(root: &Path, work: Work, [old, new, ring, letter]: &[Vec<u8>; 4]) {
    use Work::*;
    use machine::install::collection::settle_pickup;
    use machine::install::handover::{Blocked, Body, Completion, save_with_corpse};
    use rules::install::collection::Owner;
    use std::os::unix::fs::PermissionsExt;

    let _locked = DirLock::acquire(root).unwrap();
    let lib = root.join("lib");
    let name = FileName::of(b"propann").unwrap();
    let player = Place::of_player(&lib, name.as_str()).name;
    let mail = lib.join(name.mail());
    let corpse = lib.join(COPY);
    let home = lib.join("players.d");
    fs::create_dir_all(player.parent().unwrap()).unwrap();
    fs::create_dir_all(mail.parent().unwrap()).unwrap();
    fs::write(&player, old).unwrap();
    fs::write(&mail, letter).unwrap();
    let (previous, remaining) = if work == Half {
        let (before, after) = partial();
        (before, Some(after))
    } else {
        (ring.clone(), None)
    };
    fs::write(&corpse, &previous).unwrap();
    let mut proposed = letter.clone();
    if work == Changed {
        // Even a differing trailing byte cannot authorize the other file.
        *proposed.last_mut().unwrap() ^= 1;
    }
    let body = Body::Collecting {
        previous: &previous,
        remaining: remaining.as_deref(),
        letters: &proposed,
    };
    let chmod =
        |dir: &Path, mode| fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
    let denied = match work {
        RefusePickup => Some(player.parent().unwrap()),
        RefuseSource => Some(lib.as_path()),
        _ => None,
    };
    if let Some(dir) = denied {
        chmod(dir, 0o555);
    }
    let took = save_with_corpse(&lib, &name, new, body);
    if let Some(dir) = denied {
        chmod(dir, 0o755);
    }
    let published = !matches!(work, Changed | RefusePickup);
    let pin = home.join(".collected-mail");
    let incoming = home.join(".receiving-pickup-propann");
    if work == RefuseSource {
        assert!(
            matches!(took, Err(Blocked::Pending(_))),
            "an unfinished pickup is not a successor"
        );
        assert!(
            home.join(".giving-collect-empty-propann")
                .try_exists()
                .unwrap()
        );
        assert!(!incoming.try_exists().unwrap());
        assert_eq!(&fs::read(&mail).unwrap(), letter);
        assert_eq!(&fs::read(&player).unwrap(), new);
        assert_eq!(fs::read(&corpse).unwrap(), previous);
        assert!(ready(&lib).is_err());
    } else {
        let Completion::Settled(done) = took.unwrap() else {
            panic!("no owed role during receive")
        };
        if published {
            assert_eq!(done.owner, Owner::Transferred);
            assert!(done.prepared.is_none() && done.first.is_none());
            assert!(ready(&lib).is_err());
            assert_eq!(
                fs::metadata(&mail).unwrap().ino(),
                fs::metadata(&pin).unwrap().ino()
            );
            assert_eq!(
                fs::metadata(&player).unwrap().ino(),
                fs::metadata(&incoming).unwrap().ino()
            );
            assert_eq!(&fs::read(&player).unwrap(), new);
            assert_eq!(&fs::read(&mail).unwrap(), letter);
            if work != Restart {
                let folder = mail.parent().unwrap();
                if work == RefuseMail {
                    chmod(folder, 0o555);
                }
                let done = settle_pickup(&lib, &name);
                if work == RefuseMail {
                    chmod(folder, 0o755);
                    let (first, last) = done.unwrap_err();
                    assert!(matches!(
                        first,
                        rules::install::collection::Unfinished::Action(_)
                    ));
                    assert!(matches!(
                        last,
                        rules::install::collection::Unfinished::Action(_)
                    ));
                    assert!(ready(&lib).is_err());
                    assert!(incoming.try_exists().unwrap() && pin.try_exists().unwrap());
                } else {
                    assert_eq!(done.unwrap().0, Owner::Transferred);
                    ready(&lib).unwrap();
                }
            }
        } else {
            assert_eq!(done.owner, Owner::Previous);
            assert!(done.prepared.is_some());
            ready(&lib).unwrap();
        }
    }
    for _ in 0..2 {
        let _ = recover_saves(root).unwrap();
        ready(&lib).unwrap();
        assert_eq!(
            &fs::read(&player).unwrap(),
            if published { new } else { old }
        );
        assert!(!pin.try_exists().unwrap() && !incoming.try_exists().unwrap());
        assert_eq!(mail.try_exists().unwrap(), !published);
        if !published {
            assert_eq!(&fs::read(&mail).unwrap(), letter);
            assert_eq!(fs::read(&corpse).unwrap(), previous);
        } else if let Some(rest) = &remaining {
            assert_eq!(&fs::read(&corpse).unwrap(), rest);
        } else {
            assert!(!corpse.try_exists().unwrap());
        }
    }
}
