//! The copy of a player's corpse, for a server that crashes. When it starts again, all that was in the
//! corpse comes back, or nothing: whatever somebody has of it already does not come twice. The server in Rust
//! has the same file all the time, and the same comes out of it.

use std::path::PathBuf;

use conformance::combat::number::{ACT_ISNPC, ITEM_ARMOR, ITEM_CONTAINER};
use conformance::combat::{Seen, Server, What};
use conformance::corpse::{COPY, Ours, Within};
use conformance::disk::Fault;
use conformance::scratch;
use ephyra::Source;
use game::world::live::{ItemId, Place};

use super::program;
use crate::{cover, reaches};

/// What becomes of a corpse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fate {
    Lies,
    /// Somebody takes something out of it: of all that was in it, or in the bag in it, this.
    Loses(usize),
    /// Its time is over, and all falls to the ground.
    Dissolves,
    /// It is gone, with all that is in it.
    Ends,
}

/// A player who dies with so many things. The rent of each is another one.
#[derive(Clone, Copy, Debug)]
struct Death {
    things: usize,
    /// The first of these is a bag, and all others are in it.
    has_bag: bool,
    fate: Fate,
    /// It comes before the next death.
    at_once: bool,
}

fn fate(g: &mut Source, things: usize) -> Fate {
    match g.int(0..=4) {
        0 | 1 => Fate::Lies,
        2 if things > 0 => Fate::Loses(g.int(0..things)),
        3 => Fate::Dissolves,
        _ => Fate::Ends,
    }
}

fn death(g: &mut Source) -> Death {
    let things = g.int(0..=4_usize);
    Death {
        things,
        has_bag: g.bool(),
        fate: fate(g, things),
        at_once: g.bool(),
    }
}

/// One or two die, and the server starts again. The other fate is that of the corpse which came back.
fn crash(g: &mut Source) -> (Vec<Death>, Fate) {
    let deaths = g.int(1..=2);
    let deaths: Vec<Death> = (0..deaths).map(|_| death(g)).collect();
    let things = deaths[deaths.len() - 1].things;
    (deaths, fate(g, things))
}

/// Somebody who takes things, in a room of their own. The dead come after them.
const TAKER: usize = 0;
const ROOM: usize = 1;
/// A corpse comes here if the room of the death is not there any more.
const MORGUE: usize = 31;

fn within(seen: &Seen, what: What) -> Within {
    let thing = seen.thing(what);
    let items = thing.items.iter().map(|item| within(seen, *item));
    Within {
        short: thing.short.clone(),
        of: thing.of.clone(),
        rent: thing.rent,
        items: items.collect(),
    }
}

/// Something becomes of the corpse in both servers. The things are those that were in it.
fn meets(both: &mut Both, fate: Fate, corpse: What, things: &[What]) {
    let seen = both.cpp.does("see").seen;
    let called = |what: What| &seen.thing(what).short;
    let ours = &mut both.ours;
    match fate {
        Fate::Lies => return,
        Fate::Loses(which) => {
            ours.takes(ours.one(called(things[which])), ours.room(TAKER));
            both.cpp
                .does(format_args!("take {} {TAKER}", things[which]))
        }
        Fate::Dissolves => {
            ours.dissolves(ours.one(called(corpse)));
            both.cpp.does(format_args!("dissolve {corpse}"))
        }
        Fate::Ends => {
            ours.ends(ours.one(called(corpse)));
            both.cpp.does(format_args!("end {corpse}"))
        }
    };
    both.have_the_same_copy();
}

/// The C++ server, which writes into a folder, and the one in Rust.
struct Both {
    cpp: Server,
    folder: PathBuf,
    ours: Ours,
}

impl Both {
    fn copy(&self) -> Option<Vec<u8>> {
        std::fs::read(self.folder.join(COPY)).ok()
    }

    fn have_the_same_copy(&self) {
        assert_eq!(self.ours.copy(), self.copy().as_ref());
    }

    /// Both start with this copy. The corpse that lies there then, first in the C++ server. Nothing lies
    /// beside it in either, and the copy is there still.
    fn start_with(&mut self, copy: &[u8]) -> [Option<Within>; 2] {
        self.start_in(copy, None)
    }

    fn start_in(&mut self, copy: &[u8], room: Option<usize>) -> [Option<Within>; 2] {
        std::fs::write(self.folder.join(COPY), copy).unwrap();
        self.cpp.set("new");
        for _ in 0..=MORGUE {
            self.cpp.set("room 0 0");
        }
        let seen = self.cpp.does("restart").seen;
        let is_in_nothing = |what: &What| {
            let thing = seen.items[*what].as_ref();
            thing.is_some_and(|thing| thing.within.is_none())
        };
        let theirs: Vec<What> = (0..seen.items.len()).filter(is_in_nothing).collect();
        assert!(theirs.len() < 2, "beside the corpse: {theirs:?}");

        self.ours.files.all.insert(COPY.into(), copy.to_vec());
        let corpse = self.ours.comes_back().ok().flatten();
        let world = &self.ours.world;
        let is_in_nothing = |item: &ItemId| !matches!(world.place(*item), Some(Place::Inside(_)));
        let ours: Vec<ItemId> = world.items().map(|(item, _)| item).collect();
        let ours: Vec<ItemId> = ours.into_iter().filter(is_in_nothing).collect();
        assert_eq!(ours, Vec::from_iter(corpse));
        if let Some(room) = room {
            assert!(seen.rooms[room].items.contains(&theirs[0]));
            assert_eq!(world.place(corpse.unwrap()), Some(self.ours.room(room)));
        }

        assert_eq!(self.copy().as_deref(), Some(copy));
        self.have_the_same_copy();
        [
            theirs.first().map(|corpse| within(&seen, *corpse)),
            corpse.map(|corpse| self.ours.within(corpse)),
        ]
    }
}

fn both(name: &str) -> Both {
    let mut both = Both {
        cpp: Server::new(program()),
        folder: scratch(name),
        ours: Ours::default(),
    };
    let folder = both.folder.display();
    both.cpp.set(format_args!("folder {folder}"));
    both
}

/// The server crashes and starts again: which corpses come back, all in the room of the death. The
/// people and things of before are still there in the C++ server, which nothing here looks at. The one in
/// Rust says the same.
fn restart(both: &mut Both) -> Option<(What, Within)> {
    let known = both.cpp.does("see").seen.items.len();
    let seen = both.cpp.does("restart").seen;
    let new = |room: usize| {
        let items = seen.rooms[room].items.iter();
        items.copied().filter(move |item| *item >= known)
    };
    assert_eq!(new(0).count(), 0);
    let came = new(ROOM).map(|item| (item, within(&seen, item)));
    let came: Vec<_> = came.collect();
    assert!(came.len() < 2, "{came:?}");
    let came = came.into_iter().next();

    let ours = both.ours.restarts().map(|(room, corpse)| {
        assert_eq!(room, ROOM);
        both.ours.within(corpse)
    });
    assert_eq!(ours.as_ref(), came.as_ref().map(|(_, it)| it));
    both.have_the_same_copy();
    came
}

const WHOLE: &str = "a corpse comes back with all that was in it";
const EMPTY: &str = "an empty corpse comes back";
const TAKEN: &str = "somebody has taken something out of it";
const FROM_A_BAG: &str = "somebody has taken something out of a bag in it";
const DISSOLVED: &str = "it has dissolved";
const ENDED: &str = "it is gone";
const OTHER_ONE: &str = "something becomes of the corpse of another one";
const AFTER: &str = "somebody has taken something out of what came back";
const TWICE: &str = "it comes back after a second crash";

#[test]
fn nothing_comes_back_twice() {
    let outcomes = [
        WHOLE, EMPTY, TAKEN, FROM_A_BAG, DISSOLVED, ENDED, OTHER_ONE, AFTER, TWICE,
    ];
    let mut both = both("corpse");
    let folder = both.folder.clone();
    reaches(&outcomes, 400, crash, |(deaths, fate_after)| {
        let _ = std::fs::remove_file(folder.join(COPY));
        both.ours = Ours::default();
        let server = &mut both.cpp;
        for request in ["new", "room 0 0", "room 0 0", "character 0"] {
            server.set(request);
        }
        server.set(format_args!("be {TAKER} body {ACT_ISNPC}"));
        let mut corpses: Vec<(What, Vec<What>)> = Vec::new();
        for (number, death) in deaths.iter().enumerate() {
            let who = number + 1;
            let server = &mut both.cpp;
            server.set(format_args!("character {ROOM}"));
            let first = server.does("see").seen.items.len();
            let things: Vec<What> = (first..first + death.things).collect();
            for (place, thing) in things.iter().enumerate() {
                let is_bag = death.has_bag && place == 0;
                let kind = if is_bag { ITEM_CONTAINER } else { ITEM_ARMOR };
                let rent = 10 * thing + 5;
                server.set(format_args!("item {kind} 100 0 0 0 0 {rent} 1"));
                if death.has_bag && place > 0 {
                    server.set(format_args!("put {thing} {first}"));
                } else {
                    server.set(format_args!("carry {thing} {who}"));
                }
            }
            let died = server.does(format_args!("die {who}"));
            let saved = died.parts("corpse_saved");
            assert_eq!(saved.len(), 1, "{died:?}");
            let corpse = saved[0][0] as What;
            corpses.push((corpse, things));
            // Ours has the corpse out of this file, and writes the same.
            both.ours.dies(&both.copy().expect("a copy"));
            both.have_the_same_copy();
            if death.at_once {
                let (corpse, things) = &corpses[number];
                meets(&mut both, death.fate, *corpse, things);
            }
        }
        let last = deaths.len() - 1;
        // As it was when the copy was made.
        let seen = both.cpp.does("see").seen;
        let lies = deaths[last].fate == Fate::Lies;
        let copied = lies.then(|| within(&seen, corpses[last].0).sorted());
        for (death, (corpse, things)) in deaths.iter().zip(&corpses) {
            if !death.at_once {
                meets(&mut both, death.fate, *corpse, things);
            }
        }

        let came = restart(&mut both);
        let whole = came.clone().map(|(_, it)| it.sorted());
        assert_eq!(whole, copied);
        // After the next crash the same comes again, or nothing.
        if let Some((corpse, _)) = &came {
            let seen = both.cpp.does("see").seen;
            let things = &seen.thing(*corpse).items;
            let inside = things.iter().flat_map(|thing| &seen.thing(*thing).items);
            let things: Vec<What> = things.iter().chain(inside).copied().collect();
            meets(&mut both, fate_after, *corpse, &things);
        }
        let again = restart(&mut both);
        let expected = copied.filter(|_| fate_after == Fate::Lies);
        assert_eq!(again.map(|(_, it)| it.sorted()), expected);

        let fate = deaths[last].fate;
        let from_a_bag = matches!(fate, Fate::Loses(which) if which > 0) && deaths[last].has_bag;
        cover(fate == Fate::Lies && deaths[last].things > 0, WHOLE);
        cover(fate == Fate::Lies && deaths[last].things == 0, EMPTY);
        cover(matches!(fate, Fate::Loses(_)), TAKEN);
        cover(from_a_bag, FROM_A_BAG);
        cover(fate == Fate::Dissolves, DISSOLVED);
        cover(fate == Fate::Ends, ENDED);
        cover(
            fate == Fate::Lies && matches!(fate_after, Fate::Loses(_)),
            AFTER,
        );
        cover(fate == Fate::Lies && fate_after == Fate::Lies, TWICE);
        let is_late = |death: &Death| death.fate != Fate::Lies && !death.at_once;
        cover(
            fate == Fate::Lies && last > 0 && is_late(&deaths[0]),
            OTHER_ONE,
        );
    });
    use conformance::inventory::behavior::{Observation, shows_behaviors};
    const TEST: &str = "combat::corpse::nothing_comes_back_twice";
    shows_behaviors(
        TEST,
        &[
            Observation::paired(
                "save",
                "corpses",
                TEST,
                "save:corpse_write",
                "corpse_save",
                "corpse_files_matched",
                "corpse_files_matched",
            ),
            Observation::paired(
                "save",
                "corpses, read",
                TEST,
                "save:corpse_read",
                "corpse_reload",
                "corpse_files_matched",
                "corpse_files_matched",
            ),
        ],
    );
    std::fs::remove_dir_all(folder).unwrap();
}

/// When a new copy cannot be written, the last one counts still, as in the C++ server (compat/0280): it goes
/// when something leaves the corpse of that one, and not before. If only a loss of power can bring the last
/// one back, the new one counts.
#[test]
fn a_copy_that_is_not_written_changes_nothing() {
    interrupted_copy();
    the_actual_items_of_each_save();
    for (fault, is_there) in [
        (Fault::Fails(COPY.into()), false),
        (Fault::IsNotFlushed(COPY.into()), true),
    ] {
        let mut ours = Ours::default();
        let ann = ours.new_corpse(ROOM, "Ann", "a ring");
        ours.is_kept(ann).unwrap();
        let of_ann = ours.copy().cloned().unwrap();
        let ben = ours.new_corpse(ROOM, "Ben", "a sword");
        ours.files.fault = Some(fault);
        ours.is_kept(ben).unwrap_err();
        ours.files.fault = None;
        assert_eq!(ours.copy() != Some(&of_ann), is_there);

        let (counts, other) = if is_there {
            ("a sword", "a ring")
        } else {
            ("a ring", "a sword")
        };
        ours.takes(ours.one(other), ours.room(TAKER));
        assert!(ours.copy().is_some(), "{other} is not in the copy");
        let whole = ours.restarts();
        let (_, corpse) = whole.expect("it lies there again");
        assert_eq!(ours.within(corpse).items[0].short, counts);
        ours.takes(ours.one(counts), ours.room(TAKER));
        assert_eq!(ours.copy(), None, "somebody has {counts}");
        assert_eq!(ours.restarts(), None);
    }
}

mod custody;
mod order;
mod pickup_mail;
mod prepared;

struct Transfers {
    ring: Vec<u8>,
    full: Vec<u8>,
    rest: Vec<u8>,
    has: Vec<u8>,
    paid: Vec<u8>,
    bare: Vec<u8>,
    other: Vec<u8>,
}

fn transfers() -> Transfers {
    use conformance::playable::{item, plain_character};
    use game::player::away;

    let mut ours = Ours::default();
    let body = ours.new_corpse(ROOM, "Ann", "a ring");
    ours.is_kept(body).unwrap();
    let ring = ours.copy().unwrap().clone();
    let _ = ours.new_corpse(ROOM, "Ben", "a sword");
    ours.takes(ours.one("a sword"), Place::Inside(body));
    ours.is_kept(body).unwrap();
    let full = ours.copy().unwrap().clone();
    ours.takes(ours.one("a ring"), ours.room(TAKER));
    ours.is_kept(body).unwrap();
    let rest = ours.copy().unwrap().clone();
    let player = |name: &str, owns, mana| {
        let mut person = plain_character(name);
        person.points.mana = mana;
        if owns {
            let mut ring = item(1, -1);
            ring.short = b"a ring".to_vec();
            person.objects.push(ring);
        }
        let save = game::save::read(&person.encode())
            .unwrap()
            .accept_losses()
            .0;
        away::write(&ours.world, save).unwrap().to_bytes().unwrap()
    };
    let has = player("Ann", true, 11);
    let paid = player("Ann", true, 7);
    let bare = player("Ann", false, 11);
    let other = player("Ben", false, 7);
    assert_ne!(has, paid);
    Transfers {
        ring,
        full,
        rest,
        has,
        paid,
        bare,
        other,
    }
}

/// Recreate interruptions between directory updates. Recover through
/// the same gate the launcher uses before starting either game.
fn interrupted_copy() {
    use std::fs;

    use machine::install::{Place as File, ready};
    use tw::runtime::recover_saves;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum At {
        Preparing,
        Linked,
        Published,
        Both,
        Retiring,
        LastReceipt,
        TooEarly,
        ChangedTarget,
        Abandoned,
        Truncated,
        LostLink,
        OtherSave,
        OtherSource,
        Waiting,
        NextPrepared,
        NextPublished,
        NextConfirmed,
        ThirdGeneration,
        OtherPlayer,
    }
    use At::*;

    let Transfers {
        ring,
        full,
        rest,
        has,
        paid,
        bare,
        other,
    } = transfers();
    let rest = &rest;
    for (tag, before, after) in [
        ("death", None, Some(&ring)),
        ("taking", Some(&full), Some(rest)),
        ("empty", Some(&ring), None),
    ] {
        let dying = tag == "death";
        let (old, next) = if dying { (&has, &bare) } else { (&bare, &has) };
        let removing = after.is_none();
        let copy = after.map_or(&[][..], Vec::as_slice);
        {
            use machine::install::handover::{Body, Completion, save_with_corpse};
            use rules::install::collection::Owner;
            use rules::name::FileName;

            let root = scratch("pair-of-saves");
            let lib = root.join("lib");
            let main = File::of_player(&lib, "ann").name;
            let file = lib.join(COPY);
            let name = FileName::of(b"Ann").unwrap();
            fs::create_dir_all(main.parent().unwrap()).unwrap();
            fs::write(&main, old).unwrap();
            if let Some(image) = before {
                fs::write(&file, image).unwrap();
                // Another generation, even of this corpse, must not
                // lose something because of an old transfer.
                let mut elsewhere = savefile::read_corpse(image).unwrap();
                elsewhere.room = 3101;
                let earlier = savefile::write_corpse(&elsewhere).unwrap();
                assert_eq!(earlier.len(), image.len());
                assert_ne!(&earlier, image);
                let obsolete = Body::Loot {
                    previous: &earlier,
                    remaining: None,
                };
                let Completion::Settled(refused) =
                    save_with_corpse(&lib, &name, next, obsolete).unwrap()
                else {
                    panic!("accepted an obsolete transfer");
                };
                assert_eq!(refused.owner, Owner::Previous);
                assert!(refused.prepared.is_some());
                assert_eq!(&fs::read(&main).unwrap(), old);
                assert_eq!(&fs::read(&file).unwrap(), image);
                ready(&lib).unwrap();
            }
            let change = || match before {
                None => Body::Death(copy),
                Some(image) => Body::Loot {
                    previous: image,
                    remaining: after.map(Vec::as_slice),
                },
            };
            // Ordinary crash recovery could publish any of these later.
            // A transfer must leave such a save intact and keep the old pair.
            fs::create_dir(lib.join("panic.d")).unwrap();
            for candidate in [
                main.with_extension("tmp"),
                main.with_extension("bak"),
                main.with_extension("mended"),
                lib.join("panic.d/ann"),
            ] {
                fs::write(&candidate, old).unwrap();
                let Completion::Settled(refused) =
                    save_with_corpse(&lib, &name, next, change()).unwrap()
                else {
                    panic!("accepted a competing save");
                };
                assert_eq!(refused.owner, Owner::Previous);
                assert!(refused.prepared.is_some());
                ready(&lib).unwrap();
                assert_eq!(&fs::read(&candidate).unwrap(), old);
                assert_eq!(&fs::read(&main).unwrap(), old);
                assert_eq!(file.try_exists().unwrap(), before.is_some());
                if let Some(image) = before {
                    assert_eq!(&fs::read(&file).unwrap(), image);
                }
                fs::remove_file(candidate).unwrap();
            }
            let Completion::Settled(saved) = save_with_corpse(&lib, &name, next, change()).unwrap()
            else {
                panic!("unexpected refusal of cleanup");
            };
            assert_eq!(saved.owner, Owner::Transferred);
            assert!(saved.prepared.is_none() && saved.first.is_none());
            ready(&lib).unwrap();
            let _ = recover_saves(&root).unwrap();
            assert_eq!(&fs::read(&main).unwrap(), next);
            assert_eq!(file.try_exists().unwrap(), after.is_some());
            if let Some(image) = after {
                assert_eq!(&fs::read(&file).unwrap(), image);
            }
            fs::remove_dir_all(root).unwrap();
        }
        let (to, from) = if dying {
            (copy, next.as_slice())
        } else {
            (next.as_slice(), copy)
        };
        for cut in [
            Preparing,
            Linked,
            Published,
            Both,
            Retiring,
            LastReceipt,
            TooEarly,
            ChangedTarget,
            Abandoned,
            Truncated,
            LostLink,
            OtherSave,
            OtherSource,
            Waiting,
            NextPrepared,
            NextPublished,
            NextConfirmed,
            ThirdGeneration,
            OtherPlayer,
        ] {
            let owing = matches!(
                cut,
                Waiting
                    | NextPrepared
                    | NextPublished
                    | NextConfirmed
                    | ThirdGeneration
                    | OtherPlayer
            );
            if dying && owing {
                continue;
            }
            let root = scratch("retained-copy");
            let lib = root.join("lib");
            let players = lib.join("players.d");
            let main = File::of_player(&lib, "ann").name;
            let file = lib.join(COPY);
            let (source, target) = if dying {
                (&main, &file)
            } else {
                (&file, &main)
            };
            fs::create_dir_all(main.parent().unwrap()).unwrap();
            fs::write(&main, old).unwrap();
            if let Some(copy) = before {
                fs::write(&file, copy).unwrap();
            }
            let active = players.join(format!(".giving-{tag}-ann"));
            let done = players.join(format!(".giving-done-{tag}-ann"));
            let owed = players.join(format!(".giving-owed-{tag}-ann"));
            let successor = players.join(".successor");
            let alias = main.with_extension("succeeding");
            let owner = players.join(".owner");
            let staged = players.join(".residual");
            let a = target.with_extension("taking");
            let b = source.with_extension("leaving");
            fs::write(&active, to).unwrap();
            if cut != Preparing {
                fs::hard_link(&active, &a).unwrap();
                fs::hard_link(source, &owner).unwrap();
                fs::write(&staged, from).unwrap();
                fs::hard_link(&staged, &b).unwrap();
            }
            let committed = !matches!(cut, Preparing | Linked | Abandoned);
            if committed {
                fs::rename(&a, target).unwrap();
            }
            if matches!(cut, Both | Retiring | LastReceipt | ChangedTarget) {
                if removing {
                    fs::remove_file(source).unwrap();
                } else {
                    fs::rename(&b, source).unwrap();
                }
            }
            if matches!(cut, Retiring | LastReceipt | ChangedTarget) {
                fs::rename(&active, &done).unwrap();
                fs::remove_file(&owner).unwrap();
            }
            if cut == Abandoned {
                fs::remove_file(&owner).unwrap();
                fs::remove_file(&b).unwrap();
                fs::remove_file(&staged).unwrap();
                fs::remove_file(&a).unwrap();
            }
            if matches!(cut, LastReceipt | ChangedTarget) {
                if removing {
                    fs::remove_file(&b).unwrap();
                }
                fs::remove_file(&staged).unwrap();
            }
            if matches!(cut, TooEarly | ChangedTarget) {
                if cut == TooEarly {
                    // A cleanup-only receipt before the source changed.
                    fs::rename(&active, &done).unwrap();
                } else {
                    // The same bytes elsewhere cannot substitute for a link.
                    let other = players.join("other");
                    fs::copy(target, &other).unwrap();
                    fs::rename(other, target).unwrap();
                }
                let public = fs::read(&main).unwrap();
                let corpse = file.try_exists().unwrap().then(|| fs::read(&file).unwrap());
                assert!(recover_saves(&root).is_err(), "{tag} {cut:?}");
                assert!(ready(&lib).is_err());
                assert!(done.try_exists().unwrap());
                assert_eq!(fs::read(&main).unwrap(), public);
                assert_eq!(
                    file.try_exists().unwrap().then(|| fs::read(&file).unwrap()),
                    corpse
                );
                if cut == TooEarly {
                    assert!(owner.try_exists().unwrap() && staged.try_exists().unwrap());
                    fs::rename(&done, &active).unwrap();
                } else {
                    fs::remove_file(target).unwrap();
                    fs::hard_link(&done, target).unwrap();
                }
            }
            assert!(ready(&lib).is_err());
            if owing {
                fs::rename(&active, &owed).unwrap();
                if cut == Waiting {
                    // The player's new file is proof of this exact pickup.
                    // Another transfer must not replace it before cleanup.
                    use conformance::save::Save;
                    use machine::install::handover::{Body, Target, deliver, save_with_corpse};
                    use rules::name::FileName;

                    let _lock = tw::runtime::DirLock::acquire(&root).unwrap();
                    let ben = File::of_player(&lib, "ben").name;
                    fs::create_dir_all(ben.parent().unwrap()).unwrap();
                    fs::write(&ben, &other).unwrap();
                    let mut gets_it = Save::decode(&other).unwrap();
                    gets_it.objects = Save::decode(&has).unwrap().objects;
                    assert_eq!(gets_it.objects.len(), 1);
                    let giver = FileName::of(b"Ann").unwrap();
                    let recipient = FileName::of(b"Ben").unwrap();
                    let image = gets_it.encode();
                    let gift = deliver(&lib, Target::Player, &giver, &recipient, &bare, &image);
                    let why = gift.expect_err("a gift replaced the receipt for a pickup");
                    let machine::install::handover::Blocked::Checking(why) = why else {
                        panic!("an ordinary handover started while a pickup was pending");
                    };
                    assert_eq!(why.to_string(), "a delivery needs recovery before startup");
                    // Another death has no right to decide who owns an earlier pickup.
                    let death = save_with_corpse(&lib, &giver, &bare, Body::Death(&ring));
                    let why = death.expect_err("an owed pickup was treated as a settled refusal");
                    let machine::install::handover::Blocked::Checking(why) = why else {
                        panic!("a second transfer started while a pickup was pending");
                    };
                    assert_eq!(why.to_string(), "a delivery needs recovery before startup");
                    assert_eq!(fs::read(&ben).unwrap(), other);
                    assert_eq!(fs::read(&main).unwrap(), has);
                    assert_eq!(fs::read(&owed).unwrap(), has);
                    assert_eq!(&fs::read(source).unwrap(), before.unwrap());
                }
                if cut != Waiting {
                    fs::write(&successor, &paid).unwrap();
                    fs::hard_link(&successor, &alias).unwrap();
                }
                if matches!(cut, NextPublished | NextConfirmed | OtherPlayer) {
                    fs::rename(&alias, &main).unwrap();
                }
                if cut == NextConfirmed {
                    fs::rename(&successor, &owed).unwrap();
                }
                if cut == ThirdGeneration {
                    // Neither the old nor the staged inode, despite
                    // having exactly the bytes of a legitimate save.
                    fs::remove_file(&main).unwrap();
                    fs::write(&main, &has).unwrap();
                } else if cut == OtherPlayer {
                    fs::write(&main, &other).unwrap();
                }
                if matches!(cut, ThirdGeneration | OtherPlayer) {
                    assert!(recover_saves(&root).is_err(), "{tag} {cut:?}");
                    assert!(ready(&lib).is_err());
                    assert!(owed.try_exists().unwrap() && successor.try_exists().unwrap());
                    assert_eq!(&fs::read(source).unwrap(), before.unwrap());
                    if cut == ThirdGeneration {
                        fs::remove_file(&main).unwrap();
                        fs::hard_link(&owed, &main).unwrap();
                    } else {
                        fs::write(&main, &paid).unwrap();
                    }
                }
            }
            let person = if dying { &staged } else { &active };
            match cut {
                Truncated => fs::write(&staged, [0]).unwrap(),
                LostLink => fs::remove_file(&b).unwrap(),
                OtherSave => fs::write(person, &other).unwrap(),
                OtherSource => {
                    // Same bytes from a different generation must survive.
                    let newer = players.join("other");
                    fs::copy(source, &newer).unwrap();
                    fs::rename(newer, source).unwrap();
                }
                _ => {}
            }
            if matches!(cut, Truncated | LostLink | OtherSave | OtherSource) {
                let prior = fs::read(source).unwrap();
                assert!(recover_saves(&root).is_err(), "{tag} {cut:?}");
                assert!(ready(&lib).is_err());
                assert_eq!(fs::read(source).unwrap(), prior, "{tag} {cut:?}");
                assert!(owner.try_exists().unwrap() && active.try_exists().unwrap());
                match cut {
                    Truncated => fs::write(&staged, from).unwrap(),
                    LostLink => fs::hard_link(&staged, &b).unwrap(),
                    OtherSave => fs::write(person, next).unwrap(),
                    OtherSource => {
                        fs::remove_file(source).unwrap();
                        fs::hard_link(&owner, source).unwrap();
                    }
                    _ => unreachable!(),
                }
            }
            let expected = if committed { after } else { before };
            let saved = if matches!(cut, NextPublished | NextConfirmed | OtherPlayer) {
                &paid
            } else if committed {
                next
            } else {
                old
            };
            for _ in 0..2 {
                let _ = recover_saves(&root).unwrap();
                ready(&lib).unwrap();
                assert_eq!(&fs::read(&main).unwrap(), saved, "{tag} {cut:?}");
                assert_eq!(
                    file.try_exists().unwrap(),
                    expected.is_some(),
                    "{tag} {cut:?}"
                );
                if let Some(copy) = expected {
                    assert_eq!(&fs::read(&file).unwrap(), copy);
                }
                for name in [
                    &active, &done, &owner, &staged, &a, &b, &owed, &successor, &alias,
                ] {
                    assert!(!name.try_exists().unwrap(), "{tag} {cut:?}");
                }
            }
            fs::remove_dir_all(root).unwrap();
        }
    }
}

/// One person takes a ring from a bag. Another takes the bag with
/// a sword still in it. The order of their saves is independent.
fn the_actual_items_of_each_save() {
    use conformance::arrivals::arrival;
    use conformance::playable::plain_character;
    use conformance::world::{NOW, parts};
    use game::last_corpse::transfer::pickup;
    use game::player::{enter, save};
    use game::random::generators::Generators;
    use game::save::read_corpse;
    use game::world::live::World;
    use serde_json::json;
    use spock_trace::{Spec, Trace};

    let login = |ours: &mut Ours, name: &str| {
        let bytes = plain_character(name).encode();
        let file = game::save::read(&bytes).unwrap().exact().unwrap();
        let mut rolls = Generators::at(NOW);
        enter(
            &mut parts(&mut ours.world, &mut rolls),
            arrival(name.as_bytes()),
            file,
        )
        .who
    };

    let pickup_pack = || {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let body = ours.new_corpse(ROOM, "Dan", "a bag");
        let _ = ours.new_corpse(ROOM, "Other", "a ring");
        let bag = ours.one("a bag");
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Inside(bag));
        ours.is_kept(body).unwrap();
        ours.takes(bag, Place::Carried(ann));
        (ours, ann, bag, ring)
    };
    let prepare = |ours: &mut Ours, who| save(&mut ours.world, who, -2, NOW.0).unwrap().save;
    let path = conformance::mail::save_of("propann");
    let restored = |ours: &mut Ours, expected: &[u8]| {
        for _ in 0..2 {
            assert!(ours.restarts().is_none());
            assert_eq!(ours.files.all[&path].as_slice(), expected);
            let _ = game::save::read(expected).unwrap().exact().unwrap();
        }
    };

    // The disk can disagree even when the actor and all instances agree.
    {
        let (mut ours, ann, _, _) = pickup_pack();
        let old = prepare(&mut ours, ann);
        let original = ours.copy().unwrap().clone();
        let mut copy = read_corpse(&original).unwrap();
        copy.room = if copy.room == 3101 { 3102 } else { 3101 };
        let other = game::save::write_corpse(&copy).unwrap();
        assert_eq!(original.len(), other.len());
        assert_ne!(original, other);
        ours.files.all.insert(COPY.to_owned(), other);
        let before = ours.files.all.clone();
        let failed = old.install(&mut ours.world, &mut ours.files).unwrap_err();
        assert_eq!(failed.why, game::save::Why::Refused("Input/output error"));
        assert_eq!(failed.file, game::save::InFile::Last);
        assert_eq!(ours.files.all, before);
        ours.files.all.insert(COPY.to_owned(), original);
        let fresh = prepare(&mut ours, ann);
        let expected = fresh.to_bytes().unwrap();
        let _ = fresh.install(&mut ours.world, &mut ours.files).unwrap();
        restored(&mut ours, &expected);
    }

    // Only the order of the two siblings changed.
    {
        let (mut ours, ann, bag, ring) = pickup_pack();
        ours.takes(ring, Place::Carried(ann));
        let old = prepare(&mut ours, ann);
        ours.takes(bag, Place::Carried(ann));
        let newer = prepare(&mut ours, ann);
        assert_ne!(old.save().items, newer.save().items);
        let expected = old.to_bytes().unwrap();
        let _ = old.install(&mut ours.world, &mut ours.files).unwrap();
        restored(&mut ours, &expected);
    }

    // The waiting body's gear was worn in the file but comes back carried.
    // The shape's own gear is still worn although the file has it carried.
    {
        use game::save::Holder;
        use game::world::live::Slot;

        let (mut ours, ann, bag, ring) = pickup_pack();
        let kind = ours.world.monster_kinds().iter().next().unwrap().number;
        let shape = ours
            .world
            .new_monster(kind, NOW, &mut conformance::places::Lowest)
            .unwrap();
        let _ = ours.world.take_shape(ann, shape, NOW).unwrap();
        ours.takes(bag, Place::Worn(shape, Slot::Wielded));
        ours.takes(ring, Place::Worn(ann, Slot::Held));
        let fresh = prepare(&mut ours, shape);
        let mut items = fresh.save().items.iter();
        let (_, holder, one) = items.next().unwrap();
        assert_eq!(one.short_description.as_bytes(), b"a ring");
        assert_eq!(holder, Holder::Worn(Slot::Held));
        let (_, holder, two) = items.next().unwrap();
        assert_eq!(two.short_description.as_bytes(), b"a bag");
        assert_eq!(holder, Holder::Carried);
        assert!(items.next().is_none());
        assert_eq!(ours.world.place(ring), Some(Place::Carried(shape)));
        assert_eq!(
            ours.world.place(bag),
            Some(Place::Worn(shape, Slot::Wielded))
        );
        let expected = fresh.to_bytes().unwrap();
        let _ = fresh.install(&mut ours.world, &mut ours.files).unwrap();
        restored(&mut ours, &expected);
    }

    // A change of shape alone must not undo the player's claim.
    {
        let (mut ours, ann, bag, ring) = pickup_pack();
        let earlier = prepare(&mut ours, ann);
        let kind = ours.world.monster_kinds().iter().next().unwrap().number;
        let shape = ours
            .world
            .new_monster(kind, NOW, &mut conformance::places::Lowest)
            .unwrap();
        let _ = ours.world.take_shape(ann, shape, NOW).unwrap();
        assert_eq!(ours.world.place(bag), Some(Place::Carried(shape)));
        assert_eq!(ours.world.place(ring), Some(Place::Inside(bag)));
        let expected = earlier.to_bytes().unwrap();
        let _ = earlier.install(&mut ours.world, &mut ours.files).unwrap();
        restored(&mut ours, &expected);
    }

    // The same instances and the same recipient. A newly packed successor
    // remains legitimate even if the first publication still owes cleanup.
    for owed in [false, true] {
        for moving in [true, false] {
            let (mut ours, ann, _, ring) = pickup_pack();
            if owed {
                ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
                let first = prepare(&mut ours, ann);
                let _ = first.install(&mut ours.world, &mut ours.files).unwrap();
            }
            assert_eq!(ours.files.all.contains_key(&path), owed);
            let before = ours.files.all.clone();
            let old = prepare(&mut ours, ann);
            let claim = pickup(&ours.world, &old).unwrap().unwrap();
            assert_eq!(claim.images(), (before[COPY].as_slice(), None));
            if moving {
                ours.takes(ring, Place::Carried(ann));
            } else {
                ours.world.item_mut(ring).unwrap().short_description = "a ruby ring".into();
            }
            let fresh = prepare(&mut ours, ann);
            assert_eq!(old.save().items.len(), 2);
            assert_eq!(fresh.save().items.len(), 2);
            assert_ne!(old.save().items, fresh.save().items);
            assert!(claim.still_theirs(&ours.world, &fresh));
            let stale = old.install(&mut ours.world, &mut ours.files).unwrap_err();
            assert_eq!(stale.why, game::save::Why::Pending);
            assert_eq!(stale.file, game::save::InFile::Last);
            assert_eq!(ours.files.all, before);
            assert!(!claim.still_theirs(&ours.world, &stale.save));
            let expected = fresh.to_bytes().unwrap();
            let _ = fresh.install(&mut ours.world, &mut ours.files).unwrap();
            ours.files.fault = None;
            restored(&mut ours, &expected);
        }
    }

    for restored in [false, true] {
        let mut ours = Ours::default();
        let corpse = ours.new_corpse(ROOM, "Dan", "a bag");
        let bag = ours.one("a bag");
        for name in ["a ring", "a sword"] {
            let _ = ours.new_corpse(ROOM, "Other", name);
            let item = ours.one(name);
            ours.world.put(item, Place::Inside(bag)).unwrap();
        }
        ours.is_kept(corpse).unwrap();
        if restored {
            let _ = ours.restarts().unwrap();
        }
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let cal = login(&mut ours, "propcal");
        let bag = ours.one("a bag");
        let ring = ours.one("a ring");
        let sword = ours.one("a sword");
        // Another ring, still present alongside the first one.
        let other_body = ours.new_corpse(ROOM, "Eve", "a ring");
        let world = &mut ours.world;
        let twin = world.items_in(Place::Inside(other_body)).next().unwrap();
        assert_ne!(twin, ring);
        world.put(ring, Place::Carried(ann)).unwrap();
        world.put(bag, Place::Carried(ben)).unwrap();

        let first = save(world, ann, -2, NOW.0).unwrap().save;
        let second = save(world, ben, -2, NOW.0).unwrap().save;
        let unrelated = save(world, cal, -2, NOW.0).unwrap().save;
        assert!(pickup(world, &unrelated).unwrap().is_none());
        let a = pickup(world, &first).unwrap().unwrap();
        let b = pickup(world, &second).unwrap().unwrap();
        assert_eq!(a.images().0, b.images().0);
        let rest = read_corpse(a.images().1.unwrap()).unwrap();
        let mut entries = rest.things();
        let (root, _, _) = entries.next().unwrap();
        let (inside, parent, item) = entries.next().unwrap();
        assert_eq!(parent, Some(root));
        assert_eq!(item.short_description.as_bytes(), b"a bag");
        let (_, parent, item) = entries.next().unwrap();
        assert_eq!(parent, Some(inside));
        assert_eq!(item.short_description.as_bytes(), b"a sword");
        assert!(entries.next().is_none());
        let rest = read_corpse(b.images().1.unwrap()).unwrap();
        let mut entries = rest.things();
        let (root, _, _) = entries.next().unwrap();
        let (_, parent, item) = entries.next().unwrap();
        assert_eq!(parent, Some(root));
        assert_eq!(item.short_description.as_bytes(), b"a ring");
        assert!(entries.next().is_none());

        // Compare the reservation with what is being saved and what the
        // character actually has now. The two calls after restart refer to
        // a different snapshot even where all three numeric IDs recur.
        let trace = Trace::new();
        trace.init(json!({"allowed": false}));
        let offers = |world: &World, who, origin, packed: &[ItemId], allowed: bool| {
            let present = world.to_write_down(who);
            let mut held = present
                .iter()
                .filter(|item| item.is_kept)
                .map(|item| item.item);
            let current =
                held.clone().count() == packed.len() && held.all(|item| packed.contains(&item));
            let another = packed.iter().any(|item| ![ring, bag, sword].contains(item));
            trace.step(
                "offers",
                [
                    who == ann,
                    origin,
                    current,
                    packed.contains(&ring),
                    packed.contains(&bag),
                    packed.contains(&sword),
                    another,
                ],
                json!({"allowed": allowed}),
            );
            allowed
        };
        assert!(offers(
            world,
            ann,
            true,
            &[ring],
            a.still_theirs(world, &first)
        ));
        assert!(!offers(
            world,
            ben,
            true,
            &[bag, sword],
            a.still_theirs(world, &second)
        ));
        // An unrelated instance is allowed as well as the one in the
        // claim. Neither its presence nor its name can stand in for that one.
        world.put(twin, Place::Carried(ann)).unwrap();
        let both = save(world, ann, -2, NOW.0 + 1).unwrap().save;
        assert_eq!(both.save().items.len(), 2);
        for (_, _, item) in both.save().items.iter() {
            assert_eq!(item.short_description.as_bytes(), b"a ring");
        }
        assert!(offers(
            world,
            ann,
            true,
            &[ring, twin],
            a.still_theirs(world, &both)
        ));
        assert!(!offers(
            world,
            ann,
            true,
            &[ring],
            a.still_theirs(world, &first)
        ));
        world.put(ring, Place::Carried(ben)).unwrap();
        let one = save(world, ann, -2, NOW.0 + 1).unwrap().save;
        assert_eq!(one.save().items.len(), 1);
        assert!(pickup(world, &one).unwrap().is_none());
        assert!(!offers(
            world,
            ann,
            true,
            &[twin],
            a.still_theirs(world, &one)
        ));
        assert!(!offers(
            world,
            ann,
            true,
            &[ring],
            a.still_theirs(world, &first)
        ));
        world.put(ring, Place::Carried(ann)).unwrap();
        assert!(world.remove_item(twin).is_some());
        let updated = save(world, ann, -2, NOW.0 + 1).unwrap().save;
        assert!(offers(
            world,
            ann,
            true,
            &[ring],
            a.still_theirs(world, &updated)
        ));
        world.put(ring, Place::Carried(ben)).unwrap();
        world.put(bag, Place::Carried(ann)).unwrap();
        let same_ring = save(world, ben, -2, NOW.0 + 1).unwrap().save;
        assert!(!offers(
            world,
            ben,
            true,
            &[ring],
            a.still_theirs(world, &same_ring)
        ));
        // Same actor, same number of items, different instance.
        world.put(bag, Place::Carried(ben)).unwrap();
        world.put(sword, Place::Carried(ann)).unwrap();
        let other = save(world, ann, -2, NOW.0 + 1).unwrap().save;
        assert!(!offers(
            world,
            ann,
            true,
            &[sword],
            a.still_theirs(world, &other)
        ));
        world.put(sword, Place::Inside(bag)).unwrap();
        world.put(bag, Place::Carried(ann)).unwrap();
        world.put(ring, Place::Carried(ann)).unwrap();
        world.put(bag, Place::Carried(ben)).unwrap();
        world.put(sword, Place::Carried(ann)).unwrap();
        let more = save(world, ann, -2, NOW.0 + 2).unwrap().save;
        assert!(!offers(
            world,
            ann,
            true,
            &[ring, sword],
            a.still_theirs(world, &more)
        ));
        assert!(!b.still_theirs(world, &second));
        world.put(sword, Place::Inside(bag)).unwrap();
        assert!(world.remove_item(ring).is_some());
        let _ = ours.new_corpse(ROOM, "Other", "a ring");
        let another = ours.one("a ring");
        assert_ne!(another, ring);
        ours.world.put(another, Place::Carried(ann)).unwrap();
        let replacement = save(&mut ours.world, ann, -2, NOW.0 + 3).unwrap().save;
        assert!(!offers(
            &ours.world,
            ann,
            true,
            &[another],
            a.still_theirs(&ours.world, &replacement)
        ));
        assert!(!offers(
            &ours.world,
            ann,
            true,
            &[ring],
            a.still_theirs(&ours.world, &first)
        ));
        let _ = ours.restarts().unwrap();
        let new_ann = login(&mut ours, "propann");
        let new_ring = ours.one("a ring");
        ours.world.put(new_ring, Place::Carried(new_ann)).unwrap();
        let after = save(&mut ours.world, new_ann, -2, NOW.0).unwrap().save;
        let own = pickup(&ours.world, &after).unwrap().unwrap();
        assert_eq!(own.images(), a.images());
        assert!(own.still_theirs(&ours.world, &after));
        if restored {
            assert_eq!(ann, new_ann);
            assert_eq!(ring, new_ring);
        }
        assert!(!offers(
            &ours.world,
            new_ann,
            false,
            &[new_ring],
            a.still_theirs(&ours.world, &after)
        ));
        assert!(!offers(
            &ours.world,
            new_ann,
            false,
            &[ring],
            a.still_theirs(&ours.world, &first)
        ));
        const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/continuation.spock");
        Spec::new(SPEC, Some("same_pickup"))
            .check(&trace)
            .unwrap_or_else(|why| panic!("{why}\n{}", trace.text()));
        assert!(ours.world.check().is_empty());
    }

    // The ring was inside two bags now claimed by Ann. What remains
    // of the file must put it in the outer bag, not at the root.
    for restored in [false, true] {
        let mut ours = Ours::default();
        let body = ours.new_corpse(ROOM, "Dan", "an outer bag");
        let mut parent = ours.one("an outer bag");
        for name in ["a pouch", "a purse", "a ring"] {
            let _ = ours.new_corpse(ROOM, "Other", name);
            let item = ours.one(name);
            ours.world.put(item, Place::Inside(parent)).unwrap();
            parent = item;
        }
        ours.is_kept(body).unwrap();
        if restored {
            let _ = ours.restarts().unwrap();
        }
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let ring = ours.one("a ring");
        let pouch = ours.one("a pouch");
        let world = &mut ours.world;
        world.put(ring, Place::Carried(ben)).unwrap();
        world.put(pouch, Place::Carried(ann)).unwrap();

        let first = save(world, ann, -2, NOW.0).unwrap().save;
        let mut saved = first.save().items.iter();
        let (bag, _, item) = saved.next().unwrap();
        assert_eq!(item.short_description.as_bytes(), b"a pouch");
        let (_, holder, item) = saved.next().unwrap();
        assert_eq!(holder, game::save::Holder::In(bag));
        assert_eq!(item.short_description.as_bytes(), b"a purse");
        assert!(saved.next().is_none());

        let taking = pickup(world, &first).unwrap().unwrap();
        let rest = read_corpse(taking.images().1.unwrap()).unwrap();
        let mut entries = rest.things();
        let (root, parent, _) = entries.next().unwrap();
        assert_eq!(parent, None);
        let (outer, parent, item) = entries.next().unwrap();
        assert_eq!(parent, Some(root));
        assert_eq!(item.short_description.as_bytes(), b"an outer bag");
        let (_, parent, item) = entries.next().unwrap();
        assert_eq!(parent, Some(outer));
        assert_eq!(item.short_description.as_bytes(), b"a ring");
        assert!(entries.next().is_none());
        assert!(world.check().is_empty());
    }
}

/// A corpse comes back whole or not at all, and a copy of which nothing comes stays for whoever can mend it. The
/// C++ server laid beside the corpse what was not in it by its numbers (compat/0368).
///
/// A changed byte can give another whole corpse, for instance with another letter in a name. Then both have the
/// same. What no server writes the one in Rust refuses, and the C++ server may take it for something else.
#[test]
fn a_damaged_copy_brings_nothing() {
    let mut both = both("damaged-corpse");
    let ours = &mut both.ours;
    let ann = ours.new_corpse(ROOM, "Ann", "a ring");
    ours.is_kept(ann).unwrap();
    let copy = ours.copy().cloned().unwrap();
    let [theirs, ours] = both.start_in(&copy, Some(ROOM));
    assert!(theirs.is_some(), "nothing is damaged yet");
    assert_eq!(theirs, ours);

    // Where there is no such room, the whole corpse comes back in the morgue.
    let mut lost = savefile::read_corpse(&copy).unwrap();
    lost.room = 3101;
    let lost = savefile::write_corpse(&lost).unwrap();
    assert_eq!(both.start_in(&lost, Some(MORGUE)), [theirs, ours]);

    for length in 0..copy.len() {
        assert_eq!(
            both.start_with(&copy[..length]),
            [None, None],
            "{length} bytes"
        );
    }
    let longer = [&copy[..], b"\0"].concat();
    assert_eq!(both.start_with(&longer), [None, None], "a byte too many");

    let (mut refused, mut others) = (0, 0);
    let mut differ = Vec::new();
    for at in 0..copy.len() {
        let is = copy[at];
        for other in [0, is.wrapping_add(1), 0x7f] {
            if other == is {
                continue;
            }
            let mut damaged = copy.clone();
            damaged[at] = other;
            let [theirs, ours] = both.start_with(&damaged);
            refused += usize::from(theirs.is_none() && ours.is_none());
            others += usize::from(ours.is_some());
            if ours.is_some() && theirs != ours {
                differ.push(format!("byte {at} is {other}: {theirs:?}, {ours:?}"));
            }
        }
    }
    assert!(differ.is_empty(), "{}", differ.join("\n"));
    assert!(
        refused > 20 && others > 20,
        "{refused} refused, {others} not"
    );
    std::fs::remove_dir_all(both.folder).unwrap();
}

/// If the disk does not let go of the copy, whoever writes the next file asks again. The server itself, which
/// looks after each step, does not.
#[test]
fn a_copy_that_cannot_go_is_asked_for_again() {
    for by_the_next_death in [false, true] {
        let mut ours = Ours::default();
        let ann = ours.new_corpse(ROOM, "Ann", "a ring");
        ours.is_kept(ann).unwrap();
        let of_ann = ours.copy().cloned();
        ours.files.fault = Some(Fault::Fails(COPY.into()));
        ours.takes(ours.one("a ring"), ours.room(TAKER));
        ours.is_about_to_write();
        assert_eq!(ours.copy(), of_ann.as_ref(), "the disk refuses");

        ours.files.fault = None;
        ours.settles();
        assert_eq!(ours.copy(), of_ann.as_ref(), "nobody writes");
        if by_the_next_death {
            let ben = ours.new_corpse(ROOM, "Ben", "a sword");
            ours.is_kept(ben).unwrap();
            ours.settles();
            assert!(ours.copy().is_some(), "that of Ben counts");
            ours.takes(ours.one("a sword"), ours.room(TAKER));
        } else {
            ours.is_about_to_write();
        }
        assert_eq!(ours.copy(), None);
        assert_eq!(ours.restarts(), None);
    }

    // Observe both owners after reopening each history. Keep collecting
    // rows even if an earlier history duplicated or lost the item.
    let mut wrong = Vec::new();
    for cut in [
        Cut::Take,
        Cut::Retry,
        Cut::RefusedRemoval,
        Cut::Death,
        Cut::AfterCorpse,
        Cut::RefusedPlayer,
    ] {
        let refusals = u8::from(matches!(cut, Cut::Retry | Cut::RefusedRemoval));
        let (source, target, committed) = restored_ring(cut, refusals);
        let case = match cut {
            Cut::Take => "loot-0-retry-false",
            Cut::Retry => "loot-1-retry-true",
            Cut::RefusedRemoval => "loot-1-retry-false",
            Cut::Death => "death-finished-true",
            Cut::AfterCorpse => "death-finished-false",
            Cut::RefusedPlayer => "loot-save-failed",
        };
        println!(
            "TW-AUDIT {}",
            serde_json::json!({"case": case, "source": source, "target": target})
        );
        let expected = if committed { (0, 1) } else { (1, 0) };
        if (source, target) != expected {
            wrong.push((case, source, target, expected));
        }
    }
    assert!(wrong.is_empty(), "wrong owner after restart: {wrong:?}");

    fn check(refusals: u8, retry: bool) {
        let cut = if retry { Cut::Retry } else { Cut::Take };
        assert_eq!(restored_ring(cut, refusals), (0, 1, true));
    }
    // Include every pair in the original range, including the first
    // counterexample at seed 824, even on a different random walk.
    for refusals in 0..=5 {
        for retry in [false, true] {
            check(refusals, retry);
        }
    }

    let schedules = |source: &mut Source| (source.int(0u8..=5), source.bool());
    reaches(
        &["no refusal", "retry", "restart before retry"],
        100,
        schedules,
        |(refusals, retry)| {
            check(refusals, retry);
            cover(refusals == 0, "no refusal");
            cover(refusals != 0 && retry, "retry");
            cover(refusals != 0 && !retry, "restart before retry");
        },
    );
    after_a_refusal();
}

#[derive(Clone, Copy)]
enum Cut {
    Take,
    Retry,
    RefusedRemoval,
    Death,
    AfterCorpse,
    RefusedPlayer,
}

fn restored_ring(cut: Cut, refusals: u8) -> (usize, usize, bool) {
    use conformance::arrivals::arrival;
    use conformance::mail::save_of;
    use conformance::playable::plain_character;
    use conformance::world::{NOW, parts};
    use game::player::{enter, save};
    use game::random::generators::Generators;

    const WHO: &str = "proptest";
    const RING: &str = "a blue ring";
    let enter_again = |ours: &mut Ours, bytes: &[u8]| {
        let mut rolls = Generators::at(NOW);
        enter(
            &mut parts(&mut ours.world, &mut rolls),
            arrival(WHO.as_bytes()),
            game::save::read(bytes).unwrap().exact().unwrap(),
        )
        .who
    };
    let mut ours = Ours::default();
    let who = enter_again(&mut ours, &plain_character(WHO).encode());
    let write = |ours: &mut Ours, later: i64| {
        let turn = save(&mut ours.world, who, -2, NOW.0 + later).unwrap();
        let wanted = turn.save.to_bytes().unwrap();
        let result = turn.save.install(&mut ours.world, &mut ours.files);
        if result.is_ok() {
            assert_eq!(ours.files.all[&save_of(WHO)], wanted);
        }
        result
    };

    let dying = matches!(cut, Cut::Death | Cut::AfterCorpse);
    let committed = if dying {
        let body = ours.new_corpse(ROOM, WHO, RING);
        let ring = ours.one(RING);
        ours.takes(ring, Place::Carried(who));
        let _ = write(&mut ours, 0).unwrap();
        ours.takes(ring, Place::Inside(body));
        ours.is_kept(body).unwrap();
        if matches!(cut, Cut::Death) {
            let _ = write(&mut ours, 1).unwrap();
            true
        } else {
            // The death is still only prepared.
            assert!(ours.copy().is_none());
            false
        }
    } else {
        let failed_save = matches!(cut, Cut::RefusedPlayer);
        if failed_save {
            let _ = write(&mut ours, 0).unwrap();
        }
        let body = ours.new_corpse(ROOM, "Ann", RING);
        ours.is_kept(body).unwrap();
        assert_eq!(ours.within(body).items.len(), 1);
        assert!(ours.copy().is_some());
        let refused = refusals != 0;
        if refused {
            ours.files.fault = Some(Fault::Fails(COPY.into()));
        } else if failed_save {
            ours.files.fault = Some(Fault::Fails(save_of(WHO)));
        }
        let ring = ours.one(RING);
        ours.takes(ring, Place::Carried(who));
        assert_eq!(ours.world.place(ring), Some(Place::Carried(who)));
        assert!(ours.within(body).items.is_empty());
        for attempt in 0..refusals.max(1) {
            let result = write(&mut ours, 1 + i64::from(attempt));
            if failed_save {
                assert!(result.is_err());
            } else {
                let _ = result.unwrap();
                assert_eq!(ours.copy().is_some(), refused);
            }
        }
        ours.files.fault = None;
        if matches!(cut, Cut::Retry) {
            let _ = write(&mut ours, 2 + i64::from(refusals)).unwrap();
            assert!(ours.copy().is_none());
        }
        !failed_save
    };

    let latest = ours.files.all[&save_of(WHO)].clone();
    let body = ours.restarts();
    let saved = ours.files.all[&save_of(WHO)].clone();
    assert_eq!(saved, latest, "recovery must preserve the latest save");
    let back = enter_again(&mut ours, &saved);
    let pack = ours
        .world
        .items_in(Place::Carried(back))
        .filter(|&item| ours.within(item).short == RING)
        .count();
    let copy = body.map_or(0, |(_, corpse)| {
        ours.within(corpse)
            .items
            .iter()
            .filter(|item| item.short == RING)
            .count()
    });
    assert!(ours.world.check().is_empty());
    if dying {
        (pack, copy, committed)
    } else {
        (copy, pack, committed)
    }
}

/// A later save must still belong to this player and these instances.
/// An interrupted transfer does not license a second writer.
fn after_a_refusal() {
    use conformance::arrivals::arrival;
    use conformance::mail::{letters_of, save_of};
    use conformance::playable::plain_character;
    use conformance::world::{NOW, parts};
    use game::player::{away, enter, save};
    use game::random::generators::Generators;
    use game::save::FileName;

    let login = |ours: &mut Ours, name: &str| {
        let bytes = plain_character(name).encode();
        let file = game::save::read(&bytes).unwrap().exact().unwrap();
        let mut rolls = Generators::at(NOW);
        enter(
            &mut parts(&mut ours.world, &mut rolls),
            arrival(name.as_bytes()),
            file,
        )
        .who
    };
    let proposed = |ours: &mut Ours, who, later: i64| {
        save(&mut ours.world, who, -2, NOW.0 + later).unwrap().save
    };
    let put = |ours: &mut Ours, who, later| {
        proposed(ours, who, later).install(&mut ours.world, &mut ours.files)
    };

    // Save and mail permissions issued before the receipt must not
    // survive it, whether the player is the giver or the recipient.
    for death in [false, true] {
        use game::last_corpse::settle;
        use game::mail::Letters;
        use game::player::away::Saves;
        use rules::install::{Disk, install};

        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let key = FileName::of(b"PropaNN").unwrap();
        let player = save_of(key.as_str());
        let letters = letters_of(key.as_str());
        ours.files.all.insert(letters, Vec::new());
        let [mail, save, other_mail, other_save, later_mail, later_save] =
            std::array::from_fn(|_| settle(&mut ours.world, &mut ours.files).unwrap());
        let body = ours.new_corpse(ROOM, if death { "propann" } else { "Dan" }, "a ring");
        let ring = ours.one("a ring");
        if death {
            ours.takes(ring, Place::Carried(ann));
            let _ = put(&mut ours, ann, 0).unwrap();
            ours.takes(ring, Place::Inside(body));
        }
        ours.is_kept(body).unwrap();
        if !death {
            ours.takes(ring, Place::Carried(ann));
        }
        let block = if death {
            player.clone()
        } else {
            COPY.to_owned()
        };
        ours.files.fault = Some(Fault::Fails(block));
        let next = proposed(&mut ours, ann, 1);
        let expected = next.to_bytes().unwrap();
        let result = next.install(&mut ours.world, &mut ours.files);
        if death {
            let failed = result.unwrap_err();
            assert_eq!(
                failed.why,
                game::save::Why::Interrupted("Input/output error")
            );
            assert_eq!(failed.file, game::save::InFile::Unknown);
            assert_ne!(ours.files.all[&player], expected);
        } else {
            let _ = result.unwrap();
            assert_eq!(ours.files.all[&player], expected);
        }
        assert!(ours.copy().is_some());
        // Remove the injected fault. Only the reservation can refuse access.
        ours.files.fault = None;
        let before = ours.files.all.clone();
        let denied = Err("Input/output error");
        assert_eq!(
            ours.files.read(&key).map(drop),
            denied,
            "mail, death {death}"
        );
        // A fresh reader knows no pending live claim and cannot settle
        // this transfer. The disk itself must still protect the name.
        let mut reader = Ours::default();
        assert_eq!(
            away::open_player(&mut reader.world, &mut ours.files, &key).map(drop),
            denied,
            "save, death {death}"
        );
        let refused = |mut disk: conformance::disk::New<'_>, file| {
            let steps = [
                disk.create(),
                disk.write(b"wrong"),
                disk.flush(),
                disk.swap(),
                disk.flush_folder(),
            ];
            assert_eq!(steps, [denied; 5], "{file}, death {death}");
        };
        refused(ours.files.disk(&key, mail), "mail");
        refused(ours.files.new_save(&key, save), "save");
        assert_eq!(ours.files.all, before);

        // A shared prefix is insufficient to hold another player.
        let other = FileName::of(b"propanna").unwrap();
        let different = plain_character(other.as_str()).encode();
        assert_eq!(ours.files.read(&other).unwrap(), None);
        let read = |ours: &mut Ours, name: &FileName| {
            away::open_player(&mut ours.world, &mut ours.files, name).unwrap()
        };
        assert_eq!(read(&mut ours, &other), None);
        let _ = install(&mut ours.files.disk(&other, other_mail), &[]).unwrap();
        let _ = install(&mut ours.files.new_save(&other, other_save), &different).unwrap();
        assert_eq!(ours.files.read(&other).unwrap(), Some(Vec::new()));
        assert_eq!(read(&mut ours, &other), Some(different));

        for _ in 0..2 {
            assert_eq!(ours.restarts().is_some(), death);
            assert_eq!(ours.files.read(&key).unwrap(), Some(Vec::new()));
            assert_eq!(read(&mut ours, &key).as_ref(), Some(&expected));
        }
        let _ = install(&mut ours.files.disk(&key, later_mail), &[]).unwrap();
        let _ = install(&mut ours.files.new_save(&key, later_save), &expected).unwrap();
    }

    let mut ours = Ours::default();
    let ann = login(&mut ours, "propann");
    let ben = login(&mut ours, "propben");
    let cal = login(&mut ours, "propcal");
    let body = ours.new_corpse(ROOM, "Dan", "a ring");
    ours.is_kept(body).unwrap();
    let original = ours.copy().cloned().unwrap();
    let ring = ours.one("a ring");
    ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
    ours.takes(ring, Place::Carried(ann));
    let before = proposed(&mut ours, ann, 0);
    let _ = put(&mut ours, ann, 1).unwrap();
    let kept = ours.files.all[&save_of("propann")].clone();
    assert!(before.install(&mut ours.world, &mut ours.files).is_err());
    let _ = put(&mut ours, cal, 2).unwrap();
    assert_eq!(ours.copy(), Some(&original));

    // The disk has committed Ann. Ben cannot take over that receipt.
    ours.takes(ring, Place::Carried(ben));
    use game::last_corpse::transfer::{Readiness, retire};
    assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Changed);
    assert_eq!(
        put(&mut ours, ben, 3).unwrap_err().why,
        game::save::Why::Pending
    );
    assert_eq!(
        put(&mut ours, ann, 4).unwrap_err().why,
        game::save::Why::Pending
    );
    assert!(!ours.files.all.contains_key(&save_of("propben")));
    assert_eq!(ours.files.all[&save_of("propann")], kept);
    let other = ours.new_corpse(ROOM, "Eve", "a shield");
    assert!(ours.is_kept(other).is_err());
    assert_eq!(ours.copy(), Some(&original));
    ours.takes(ring, Place::Carried(ann));

    // A held name cannot be reused. Even its letters stay in place.
    let key = FileName::of(b"PropaNN").unwrap();
    let letters = letters_of(key.as_str());
    ours.files.all.insert(letters.clone(), Vec::new());
    let files = ours.files.all.clone();
    assert!(away::delete(&mut ours.world, &key, &mut ours.files).is_err());
    assert!(ours.files.all.contains_key(&letters));
    assert_eq!(files, ours.files.all);

    // A second interruption must still bar a public start.
    let mut blocked = Ours::default();
    blocked.files = ours.files.clone();
    assert!(blocked.comes_back().is_err());
    assert_eq!(blocked.files.all, files);

    // Ann controls both bodies. The monster's things only belong
    // to her save when she takes its shape.
    let kind = ours.world.monster_kinds().iter().next().unwrap().number;
    let borrowed = ours
        .world
        .new_monster(kind, NOW, &mut conformance::places::Lowest)
        .unwrap();
    ours.world.borrow(ann, borrowed).unwrap();
    ours.takes(ring, Place::Carried(borrowed));
    assert_eq!(ours.world.who_is(borrowed), ann);
    assert_eq!(ours.world.holder(ring), Some(borrowed));
    assert!(proposed(&mut ours, ann, 4).save().items.is_empty());
    assert_eq!(
        retire(&mut ours.world, &mut ours.files),
        Readiness::Changed,
        "the borrowed monster holds the ring"
    );
    ours.takes(ring, Place::Carried(ann));
    assert_eq!(proposed(&mut ours, ann, 4).save().items.len(), 1);
    assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Due);
    let _ = ours.world.come_back(borrowed, NOW).unwrap();
    let _ = ours.world.take_shape(ann, borrowed, NOW).unwrap();
    assert_eq!(ours.world.holder(ring), Some(borrowed));
    assert_eq!(proposed(&mut ours, borrowed, 4).save().items.len(), 1);
    assert_eq!(
        retire(&mut ours.world, &mut ours.files),
        Readiness::Due,
        "the ring goes with Ann in her new shape"
    );
    let _ = ours.world.come_back(borrowed, NOW).unwrap();
    assert_eq!(ours.files.all, files);
    ours.files.fault = None;
    assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Clear);
    assert!(ours.copy().is_none());
    assert_eq!(ours.files.all[&save_of("propann")], kept);
    let _ = put(&mut ours, ann, 5).unwrap();
    assert!(ours.copy().is_none());
    let current = ours.files.all[&save_of("propann")].clone();
    assert_ne!(current, kept);
    assert!(ours.restarts().is_none());
    assert_eq!(ours.files.all[&save_of("propann")], current);

    let mut ours = Ours::default();
    let ann = login(&mut ours, "propann");
    let body = ours.new_corpse(ROOM, "propann", "a ring");
    let ring = ours.one("a ring");
    ours.takes(ring, Place::Carried(ann));
    let _ = put(&mut ours, ann, 0).unwrap();
    let stale = proposed(&mut ours, ann, 1);
    ours.takes(ring, Place::Inside(body));
    ours.is_kept(body).unwrap();
    assert!(stale.install(&mut ours.world, &mut ours.files).is_err());
    let _ = put(&mut ours, ann, 2).unwrap();
    let (_, back) = ours.restarts().unwrap();
    assert_eq!(ours.within(back).items[0].short, "a ring");

    // Lose the live body before the staged death has opened a writer.
    // The old save still owns the original shield.
    {
        let mut ours = Ours::default();
        let ben = login(&mut ours, "propben");
        let body = ours.new_corpse(ROOM, "propben", "a shield");
        let shield = ours.one("a shield");
        ours.takes(shield, Place::Carried(ben));
        let _ = put(&mut ours, ben, 0).unwrap();
        let old = ours.files.all[&save_of("propben")].clone();
        ours.takes(shield, Place::Inside(body));
        ours.is_kept(body).unwrap();
        let _ = ours
            .world
            .extract_unsaved(ben, game::world::live::Things::Go)
            .unwrap();
        let key = FileName::of(b"propben").unwrap();
        assert!(away::open_player(&mut ours.world, &mut ours.files, &key).is_err());
        let another = login(&mut ours, "propben");
        assert_ne!(another, ben);
        assert_eq!(
            put(&mut ours, another, 1).unwrap_err().why,
            game::save::Why::Pending
        );
        let cal = login(&mut ours, "propcal");
        let _ = put(&mut ours, cal, 2).unwrap();
        assert_eq!(ours.files.all[&save_of("propben")], old);
        assert!(ours.copy().is_none());
    }

    // After leaving, only the published file owns the ring. A new
    // reader can finish the pending cleanup, never replace the owner.
    for reused in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let body = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(body).unwrap();
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Carried(ann));
        ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
        let installed = put(&mut ours, ann, 0).unwrap();
        let left = ours.files.all[&save_of("propann")].clone();
        let _ = ours.world.extract_saved(ann, installed).unwrap();
        let key = FileName::of(b"propann").unwrap();
        assert!(away::open_player(&mut ours.world, &mut ours.files, &key).is_err());
        assert!(ours.copy().is_some());
        ours.files.fault = None;
        let other = FileName::of(b"propben").unwrap();
        assert_eq!(
            away::open_player(&mut ours.world, &mut ours.files, &other),
            Ok(None)
        );
        assert!(ours.copy().is_some());
        if reused {
            let another = login(&mut ours, "propann");
            assert_ne!(another, ann);
            assert!(away::open_player(&mut ours.world, &mut ours.files, &key).is_err());
            assert!(ours.copy().is_some());
            assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Changed);
            assert_eq!(
                put(&mut ours, another, 1).unwrap_err().why,
                game::save::Why::Pending
            );
        } else {
            let read = away::open_player(&mut ours.world, &mut ours.files, &key);
            assert_eq!(read.as_ref().unwrap().as_ref(), Some(&left));
            assert!(ours.copy().is_none());
        }
        assert_eq!(ours.files.all[&save_of("propann")], left);
    }

    // This save was prepared while Ann carried the ring. A failed
    // unlink leaves the same receipt and generation, but the ring is
    // now on the floor, just as on a successful unlink.
    for refused in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let body = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(body).unwrap();
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Carried(ann));
        let frozen = proposed(&mut ours, ann, 0);
        if refused {
            ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
        }
        let floor = ours.room(TAKER);
        ours.takes(ring, floor);
        assert!(!ours.files.all.contains_key(&save_of("propann")));
        let lost = frozen
            .install(&mut ours.world, &mut ours.files)
            .unwrap_err();
        assert_eq!(lost.why, game::save::Why::Pending);
        assert!(!ours.files.all.contains_key(&save_of("propann")));
        assert_eq!(ours.copy().is_some(), refused);
        assert_eq!(ours.world.place(ring), Some(floor));
        ours.files.fault = None;
        let _ = put(&mut ours, ann, 1).unwrap();
        assert!(ours.restarts().is_none());
    }

    // A previous pickup is waiting. Ben dies with a shield before Ann
    // can publish the ring. Cal can loot the second corpse immediately.
    for owed in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let cal = login(&mut ours, "propcal");
        let second = ours.new_corpse(ROOM, "propben", "a shield");
        let shield = ours.one("a shield");
        ours.takes(shield, Place::Carried(ben));
        let _ = put(&mut ours, ben, 0).unwrap();
        let before = ours.files.all[&save_of("propben")].clone();
        let first = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(first).unwrap();
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Carried(ann));
        if owed {
            ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
            let _ = put(&mut ours, ann, 1).unwrap();
        }
        let older = ours.copy().cloned().unwrap();
        ours.takes(shield, Place::Inside(second));
        assert!(ours.is_kept(second).is_err());
        assert_eq!(
            put(&mut ours, ben, 2).unwrap_err().why,
            game::save::Why::Pending,
            "a bare save would lose the shield"
        );
        assert_eq!(ours.files.all[&save_of("propben")], before);
        assert_eq!(ours.copy(), Some(&older));
        let waiting = FileName::of(b"propben").unwrap();
        assert!(
            away::open_player(&mut ours.world, &mut ours.files, &waiting).is_err(),
            "a second arrival must not bring back the same shield"
        );
        let _ = put(&mut ours, cal, 3).unwrap();
        let empty = ours.files.all[&save_of("propcal")].clone();
        ours.takes(shield, Place::Carried(cal));
        let frozen = proposed(&mut ours, cal, 4);
        assert_eq!(
            put(&mut ours, cal, 5).unwrap_err().why,
            game::save::Why::Pending
        );
        assert_eq!(ours.files.all[&save_of("propcal")], empty);
        ours.takes(shield, Place::Inside(second));
        assert!(frozen.install(&mut ours.world, &mut ours.files).is_err());
        assert_eq!(ours.files.all[&save_of("propcal")], empty);

        ours.files.fault = None;
        if owed {
            assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Clear);
        } else {
            let _ = put(&mut ours, ann, 6).unwrap();
        }
        // The earlier generation is gone. Nothing now records which
        // live items the player file would contain except this save.
        assert!(ours.copy().is_none());
        let key = FileName::of(b"propben").unwrap();
        let key_letters = letters_of(key.as_str());
        ours.files.all.insert(key_letters.clone(), Vec::new());
        assert!(away::delete(&mut ours.world, &key, &mut ours.files).is_err());
        assert!(ours.files.all.contains_key(&key_letters));
        ours.takes(shield, Place::Carried(cal));
        let stale = proposed(&mut ours, cal, 7);
        ours.takes(shield, Place::Inside(second));
        assert_eq!(
            stale
                .install(&mut ours.world, &mut ours.files)
                .unwrap_err()
                .why,
            game::save::Why::Pending
        );
        assert_eq!(ours.files.all[&save_of("propcal")], empty);
        let _ = put(&mut ours, ben, 7).unwrap();
        let seen = away::open_player(&mut ours.world, &mut ours.files, &waiting).unwrap();
        assert_eq!(seen.as_ref(), ours.files.all.get(&save_of("propben")));
        let (_, back) = ours.restarts().unwrap();
        assert_eq!(ours.within(back).items.len(), 1);
        assert_eq!(ours.within(back).items[0].short, "a shield");
        for (person, expected) in [
            ("propann", Some(b"a ring".as_slice())),
            ("propben", None),
            ("propcal", None),
        ] {
            let bytes = &ours.files.all[&save_of(person)];
            let loaded = game::save::read(bytes).unwrap().exact().unwrap();
            let mut items = loaded.save().items.iter();
            assert_eq!(
                items
                    .next()
                    .map(|(_, _, item)| item.short_description.as_bytes()),
                expected
            );
            assert!(items.next().is_none());
        }
    }

    // An attempted second death of the same player cannot silently
    // replace an unconfirmed first one. Restart keeps the old save.
    {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let cal = login(&mut ours, "propcal");
        let first = ours.new_corpse(ROOM, "propben", "a bag");
        let _ = ours.new_corpse(ROOM, "Eve", "a shield");
        let bag = ours.one("a bag");
        let shield = ours.one("a shield");
        ours.takes(shield, Place::Inside(bag));
        ours.takes(bag, Place::Carried(ben));
        let _ = put(&mut ours, ben, 0).unwrap();
        let original = ours.files.all[&save_of("propben")].clone();
        let outstanding = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(outstanding).unwrap();
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Carried(ann));
        ours.takes(bag, Place::Inside(first));
        assert!(ours.is_kept(first).is_err());
        assert!(put(&mut ours, ben, 1).is_err());
        let later = ours.new_corpse(ROOM, "propben", "a cap");
        let cap = ours.one("a cap");
        assert!(ours.is_kept(later).is_err());
        let _ = put(&mut ours, ann, 2).unwrap();
        assert!(put(&mut ours, ben, 3).is_err());
        for item in [shield, cap] {
            let from = ours.world.place(item).unwrap();
            ours.takes(item, Place::Carried(cal));
            assert!(put(&mut ours, cal, 4).is_err());
            assert!(!ours.files.all.contains_key(&save_of("propcal")));
            ours.takes(item, from);
        }
        // A separate death still has its own live body and its own save.
        let unrelated = ours.new_corpse(ROOM, "propcal", "a broom");
        let broom = ours.one("a broom");
        ours.takes(broom, Place::Carried(cal));
        let _ = put(&mut ours, cal, 5).unwrap();
        ours.takes(broom, Place::Inside(unrelated));
        let _ = ours.is_kept(unrelated);
        let _ = put(&mut ours, cal, 6).expect("a different confirmed death must make progress");
        assert_eq!(
            put(&mut ours, ben, 7).unwrap_err().why,
            game::save::Why::DeathNeedsRecovery
        );
        let (_, remains) = ours.restarts().unwrap();
        let latest = ours.within(remains);
        assert_eq!(latest.items.len(), 1);
        assert_eq!(latest.items[0].short, "a broom");
        assert_eq!(ours.files.all[&save_of("propben")], original);
    }

    // Ann has already been saved. Ben's retry may finish her cleanup,
    // but his corpse cannot account for an item still owed by Ann.
    for departed in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let second = ours.new_corpse(ROOM, "propben", "a shield");
        let shield = ours.one("a shield");
        ours.takes(shield, Place::Carried(ben));
        let _ = put(&mut ours, ben, 0).unwrap();
        let first = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(first).unwrap();
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Carried(ann));
        ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
        let installed = put(&mut ours, ann, 1).unwrap();
        if departed {
            let _ = ours.world.extract_saved(ann, installed).unwrap();
        } else {
            ours.takes(ring, Place::Inside(second));
        }
        let held = ours.files.all.clone();
        ours.takes(shield, Place::Inside(second));
        assert!(ours.is_kept(second).is_err());
        assert_eq!(
            put(&mut ours, ben, 2).unwrap_err().why,
            game::save::Why::Pending
        );
        assert_eq!(ours.files.all, held);

        // Cleanup can succeed again. A new save of Ann would fail.
        let key = save_of("propann");
        ours.files.fault = Some(Fault::Fails(key.clone()));
        if !departed {
            assert_eq!(
                put(&mut ours, ben, 3).unwrap_err().why,
                game::save::Why::Pending
            );
            assert_eq!(ours.files.all, held);
            continue;
        }
        let another = login(&mut ours, "propann");
        assert_ne!(another, ann);
        assert_eq!(
            put(&mut ours, ben, 4).unwrap_err().why,
            game::save::Why::Pending
        );
        assert_eq!(ours.files.all, held);
        let _ = ours
            .world
            .extract_unsaved(another, game::world::live::Things::Go)
            .unwrap();
        let _ = put(&mut ours, ben, 5).expect("retry cleans only the confirmed pickup");
        assert_eq!(ours.files.all[&key], held[&key]);
        let ben = game::save::read(&ours.files.all[&save_of("propben")])
            .unwrap()
            .exact()
            .unwrap();
        assert_eq!(ben.save().items.len(), 0);
        ours.files.fault = None;
        for _ in 0..2 {
            let (_, back) = ours.restarts().unwrap();
            let kept = ours.within(back);
            assert_eq!(kept.items.len(), 1);
            assert_eq!(kept.items[0].short, "a shield");
            assert_eq!(ours.files.all[&key], held[&key]);
        }
    }

    // The earlier victim still has a complete image, even while the
    // shield is away. Neither a later save nor the order of the retries
    // may choose which of the two deaths is committed first.
    {
        use serde_json::json;
        use spock_trace::{Spec, Trace};

        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let cal = login(&mut ours, "propcal");
        let earlier = ours.new_corpse(ROOM, "propben", "a shield");
        let later = ours.new_corpse(ROOM, "propcal", "a broom");
        let shield = ours.one("a shield");
        let broom = ours.one("a broom");
        ours.takes(shield, Place::Carried(ben));
        ours.takes(broom, Place::Carried(cal));
        let _ = put(&mut ours, ben, 0).unwrap();
        let _ = put(&mut ours, cal, 0).unwrap();
        let source = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(source).unwrap();
        ours.takes(ours.one("a ring"), Place::Carried(ann));
        ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
        let _ = put(&mut ours, ann, 1).unwrap();
        let held = ours.files.all.clone();

        // Observe the two player files and the one surviving corpse
        // independently, without using the queue to predict the result.
        let observed = |ours: &Ours| {
            let all = &ours.files.all;
            assert_eq!(all[&save_of("propann")], held[&save_of("propann")]);
            let written = |name| {
                let key = save_of(name);
                let file = game::save::read(&all[&key]).unwrap().exact().unwrap();
                let prior = game::save::read(&held[&key]).unwrap().exact().unwrap();
                assert_eq!(
                    file.save().character.names.name.as_bytes(),
                    prior.save().character.names.name.as_bytes()
                );
                let empty = file.save().items.is_empty();
                if !empty {
                    assert_eq!(all[&key], held[&key]);
                }
                empty
            };
            let copy = ours
                .copy()
                .map(|bytes| game::save::read_corpse(bytes).unwrap());
            let pair = |name: &[u8], thing: &[u8]| {
                copy.as_ref().is_some_and(|copy| {
                    let mut kept = copy.things().skip(1);
                    let (_, holder, item) = kept.next().unwrap();
                    assert!(holder.is_some() && kept.next().is_none());
                    copy.name.as_bytes() == name && item.short_description.as_bytes() == thing
                })
            };
            json!({
                "old": pair(b"Dan", b"a ring"),
                "first": written("propben"),
                "second": written("propcal"),
                "first_copy": pair(b"propben", b"a shield"),
                "second_copy": pair(b"propcal", b"a broom"),
            })
        };
        let trace = Trace::new();
        trace.init(observed(&ours));
        ours.takes(shield, Place::Inside(earlier));
        assert!(ours.is_kept(earlier).is_err());
        trace.step("waits", [false, false, false], observed(&ours));
        ours.takes(broom, Place::Inside(later));
        assert!(ours.is_kept(later).is_err());
        trace.step("arrives", (), observed(&ours));

        // From here cleanup works but another save of Ann would fail.
        ours.files.fault = Some(Fault::Fails(save_of("propann")));
        for place in [ours.room(TAKER), Place::Inside(earlier)] {
            ours.takes(shield, place);
            trace.step("move_item", (), observed(&ours));
            let why = put(&mut ours, cal, 2).unwrap_err().why;
            assert_eq!(why, game::save::Why::Pending);
            assert_eq!(ours.files.all, held);
            trace.step("retry", [true, true, true, true], observed(&ours));
        }
        let _ = put(&mut ours, ben, 3).unwrap();
        trace.step("retry", [false, true, true, true], observed(&ours));
        let _ = put(&mut ours, cal, 4).unwrap();
        trace.step("retry", [true, true, true, true], observed(&ours));
        const SPEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../spec/waiting_deaths.spock");
        Spec::new(SPEC, Some("pending_pickup"))
            .check(&trace)
            .unwrap_or_else(|why| panic!("{why}\n{}", trace.text()));
    }

    // The first player can die after publication but before cleanup.
    // The ring is already in the new corpse when the copy is requested.
    for retry in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let body = ours.new_corpse(ROOM, "Dan", "a ring");
        ours.is_kept(body).unwrap();
        let ring = ours.one("a ring");
        ours.files.fault = Some(Fault::Fails(COPY.to_owned()));
        ours.takes(ring, Place::Carried(ann));
        let _ = put(&mut ours, ann, 0).unwrap();
        let next = ours.new_corpse(ROOM, "propann", "a shield");
        ours.takes(ring, Place::Inside(next));
        assert_eq!(retire(&mut ours.world, &mut ours.files), Readiness::Changed);
        if retry {
            let original = ours.files.all[&save_of("propann")].clone();
            assert!(ours.is_kept(next).is_err());
            assert!(put(&mut ours, ann, 1).is_err());
            assert_eq!(ours.files.all[&save_of("propann")], original);
            ours.files.fault = None;
            let cal = login(&mut ours, "propcal");
            ours.takes(ring, Place::Carried(cal));
            assert!(put(&mut ours, cal, 2).is_err());
            assert!(put(&mut ours, ann, 3).is_err());
            assert_eq!(ours.files.all[&save_of("propann")], original);
            ours.takes(ring, Place::Inside(next));
        } else {
            ours.files.fault = None;
            ours.is_kept(next)
                .expect("the old cleanup now has its exact successor");
        }
        let _ = put(&mut ours, ann, 4).expect("the same player can finish this death");
        let file = &ours.files.all[&save_of("propann")];
        let saved = game::save::read(file).unwrap().exact().unwrap();
        assert_eq!(saved.save().items.iter().count(), 0);
        let (_, remains) = ours.restarts().unwrap();
        let copy = ours.within(remains);
        assert_eq!(copy.items.len(), 2);
        assert_eq!(
            copy.items
                .iter()
                .filter(|item| item.short == "a ring")
                .count(),
            1
        );
    }

    // The first player can take just a bag, or just what was in it.
    // The other one gets exactly the part that was left behind.
    for bag_first in [false, true] {
        let mut ours = Ours::default();
        let ann = login(&mut ours, "propann");
        let ben = login(&mut ours, "propben");
        let body = ours.new_corpse(ROOM, "Dan", "a bag");
        let _ = ours.new_corpse(ROOM, "Eve", "a ring");
        let bag = ours.one("a bag");
        let ring = ours.one("a ring");
        ours.takes(ring, Place::Inside(bag));
        ours.is_kept(body).unwrap();
        ours.takes(ring, Place::Carried(ann));
        ours.takes(bag, Place::Carried(ben));
        let (first, last, remains) = if bag_first {
            (ben, ann, b"a ring".as_slice())
        } else {
            (ann, ben, b"a bag".as_slice())
        };
        let early = proposed(&mut ours, last, 1);
        let _ = put(&mut ours, first, 2).unwrap();
        let copy = game::save::read_corpse(ours.copy().unwrap()).unwrap();
        let mut rest = copy.things().skip(1);
        let (_, holder, one) = rest.next().unwrap();
        assert!(holder.is_some());
        assert_eq!(one.short_description.as_bytes(), remains);
        assert!(rest.next().is_none());
        assert!(early.install(&mut ours.world, &mut ours.files).is_err());
        let _ = put(&mut ours, last, 3).unwrap();
        let players = ours.files.all.clone();
        assert!(ours.restarts().is_none());
        assert_eq!(ours.files.all, players);
        for (person, item) in [("propann", "a ring"), ("propben", "a bag")] {
            let bytes = &ours.files.all[&save_of(person)];
            let save = game::save::read(bytes).unwrap().exact().unwrap();
            let mut things = save.save().items.iter();
            let (_, _, one) = things.next().unwrap();
            assert_eq!(one.short_description.as_bytes(), item.as_bytes());
            assert!(things.next().is_none());
        }
    }
}

/// Coins taken from a saved corpse (alone or autosplit across a group) are
/// conserved across every save order, retry, refusal, and restart:
/// `spec/saved_shares.spock`.
#[test]
fn the_gold_of_a_saved_corpse_survives_get_and_split() {
    use conformance::arrivals::arrival;
    use conformance::land::{Character, Land, Own, Room, Thing};
    use conformance::mail::save_of;
    use conformance::places::{GROUP, Place as At};
    use conformance::telling::{self, Does, Event, Say, Scene};
    use conformance::world::{NOW, parts};
    use game::commands::Command;
    use game::last_corpse::transfer::{Readiness, pickup, retire};
    use game::last_corpse::{keep, settle_soon};
    use game::player::{enter, save};
    use game::random::generators::Generators;
    use game::world::live::money::Purse;

    const DIED: &str = "propdan";
    const NAMES: [&str; 2] = ["propann", "propben"];
    const BASE_GOLD: i64 = 23;
    const BASE_BANK: i64 = 31;

    let reopen = |out: &mut Ours, names: &[&str]| {
        let corpse = out.restarts();
        let coins = corpse.map_or(0, |(_, body)| {
            out.world
                .items_in(Place::Inside(body))
                .filter_map(|id| out.world.gold_in(Purse::Pile(id)))
                .sum::<i64>()
        });
        let hands: Vec<i64> = names
            .iter()
            .map(|name| {
                let bytes = &out.files.all[&save_of(name)];
                let player = game::save::read(bytes).unwrap().exact().unwrap();
                let who = enter(
                    &mut parts(&mut out.world, &mut Generators::at(NOW)),
                    arrival(name.as_bytes()),
                    player,
                )
                .who;
                assert_eq!(out.world.gold_in(Purse::Bank(who)), Some(BASE_BANK));
                out.world.gold_in(Purse::Hand(who)).unwrap()
            })
            .collect();
        let saved = game::save::read(&out.files.all[&save_of(DIED)])
            .unwrap()
            .exact()
            .unwrap();
        let departed = enter(
            &mut parts(&mut out.world, &mut Generators::at(NOW)),
            arrival(DIED.as_bytes()),
            saved,
        )
        .who;
        assert_eq!(
            out.world.gold_in(Purse::Bank(departed)),
            Some(i64::from(i32::MAX))
        );
        assert_eq!(out.world.gold_in(Purse::Hand(departed)), Some(0));
        assert!(out.world.to_write_down(departed).is_empty());
        assert!(out.world.check().is_empty());
        let rings = out
            .world
            .items()
            .filter(|(_, one)| one.name.as_bytes() == b"ring")
            .count();
        (coins, hands, rings)
    };

    // Cover every single-owner and two-owner split scenario, including partial
    // loot alongside an untouched ring, looter taking both ring and coins,
    // single-coin split (share == 0 for member), retry, and refusal.
    #[derive(Clone, Copy)]
    struct Case {
        label: &'static str,
        amount: i32,
        share: bool,
        ring: bool,
        looter_takes_ring: bool,
        follower_takes_ring: bool,
        writes: &'static str,
        fault: Option<&'static str>,
        retry_after_clear: bool,
        expected: (i64, [i64; 2]),
    }

    let cases = [
        Case {
            label: "alone",
            amount: 37,
            share: false,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 37, BASE_GOLD]),
        },
        Case {
            label: "retry cleanup on second save",
            amount: 37,
            share: false,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "AA",
            fault: Some(COPY),
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 37, BASE_GOLD]),
        },
        Case {
            label: "refused cleanup retired later",
            amount: 37,
            share: false,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "A",
            fault: Some(COPY),
            retry_after_clear: true,
            expected: (0, [BASE_GOLD + 37, BASE_GOLD]),
        },
        Case {
            label: "no save yet",
            amount: 37,
            share: false,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "",
            fault: None,
            retry_after_clear: false,
            expected: (37, [BASE_GOLD, BASE_GOLD]),
        },
        Case {
            label: "refused player save",
            amount: 37,
            share: false,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "A",
            fault: Some("propann"),
            retry_after_clear: false,
            expected: (37, [BASE_GOLD, BASE_GOLD]),
        },
        Case {
            label: "another player has the ring",
            amount: 37,
            share: false,
            ring: true,
            looter_takes_ring: false,
            follower_takes_ring: true,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 37, BASE_GOLD]),
        },
        Case {
            label: "looter takes ring and coins alone",
            amount: 37,
            share: false,
            ring: true,
            looter_takes_ring: true,
            follower_takes_ring: false,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 37, BASE_GOLD]),
        },
        Case {
            label: "looter takes ring and splits coins",
            amount: 37,
            share: true,
            ring: true,
            looter_takes_ring: true,
            follower_takes_ring: false,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (18, [BASE_GOLD + 19, BASE_GOLD]),
        },
        Case {
            label: "both saved looter first",
            amount: 37,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "AB",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 19, BASE_GOLD + 18]),
        },
        Case {
            label: "both saved follower first",
            amount: 37,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "BA",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 19, BASE_GOLD + 18]),
        },
        Case {
            label: "repeat save of looter before follower saves",
            amount: 37,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "AA",
            fault: None,
            retry_after_clear: false,
            expected: (18, [BASE_GOLD + 19, BASE_GOLD]),
        },
        Case {
            label: "only looter saves after split",
            amount: 37,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (18, [BASE_GOLD + 19, BASE_GOLD]),
        },
        Case {
            label: "only follower saves after split",
            amount: 37,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "B",
            fault: None,
            retry_after_clear: false,
            expected: (19, [BASE_GOLD, BASE_GOLD + 18]),
        },
        Case {
            label: "follower has the ring and looter saves",
            amount: 37,
            share: true,
            ring: true,
            looter_takes_ring: false,
            follower_takes_ring: true,
            writes: "A",
            fault: None,
            retry_after_clear: false,
            expected: (18, [BASE_GOLD + 19, BASE_GOLD]),
        },
        Case {
            label: "single coin split leaves zero share for follower",
            amount: 1,
            share: true,
            ring: false,
            looter_takes_ring: false,
            follower_takes_ring: false,
            writes: "BA",
            fault: None,
            retry_after_clear: false,
            expected: (0, [BASE_GOLD + 1, BASE_GOLD]),
        },
    ];

    for case in cases {
        let mut scene = Scene {
            land: Land {
                rooms_before: 3_000,
                rooms: vec![Room::default()],
                characters: NAMES
                    .map(|name| Character {
                        room: Some(0),
                        words: name.into(),
                        name: name.into(),
                        position: 8,
                        level: 40,
                        flags: if case.share { 1 << 22 } else { 0 },
                        affected: GROUP,
                        own: Some(Own {
                            gold: [BASE_GOLD as i32, BASE_BANK as i32],
                            since: NOW.0,
                            ..Own::default()
                        }),
                        ..Character::default()
                    })
                    .into(),
                items: vec![Thing {
                    words: "corpse propdan".into(),
                    name: "the corpse of Propdan".into(),
                    kind: ITEM_CONTAINER,
                    values: [0, 0, 2, 0],
                    rent: -1,
                    remains: Some(DIED.into()),
                    ..Thing::default()
                }],
            },
            connections: vec![Some(0), Some(1)],
            follows: vec![(1, 0)],
            ..Scene::default()
        };
        scene.land.characters.push(Character {
            room: Some(0),
            words: DIED.into(),
            name: DIED.into(),
            position: 8,
            level: 100,
            own: Some(Own {
                gold: [case.amount, i32::MAX],
                since: NOW.0,
                ..Own::default()
            }),
            ..Character::default()
        });
        if case.ring {
            scene.land.items.push(Thing {
                place: At::Carried(2),
                words: "ring".into(),
                name: "a ring".into(),
                can_be_taken: true,
                kind: ITEM_ARMOR,
                ..Thing::default()
            });
        }
        let mut game = telling::Ours::new(&scene);
        let mut disk = Ours::default();
        let people = [game.land.characters[0], game.land.characters[1]];
        let write = |game: &mut telling::Ours<'_>, disk: &mut Ours, n: usize, later: i64| {
            let candidate = save(&mut game.land.world, people[n], -2, NOW.0 + later)
                .unwrap()
                .save;
            let wanted = candidate.to_bytes().unwrap();
            let done = candidate.install(&mut game.land.world, &mut disk.files);
            if done.is_ok() {
                assert_eq!(disk.files.all[&save_of(NAMES[n])], wanted, "{}", case.label);
            }
            done
        };
        for who in 0..2 {
            let _ = write(&mut game, &mut disk, who, 0).unwrap();
        }

        let donor = game.land.characters[2];
        let world = &mut game.land.world;
        let empty = world.remove_item(game.land.items[0]).unwrap();
        let alive = save(world, donor, -2, NOW.0).unwrap().save;
        let _ = alive.install(world, &mut disk.files).unwrap();
        let killed = world.kill(donor).unwrap();
        let (home, back) = world.comes_home(killed.unrewarded());
        assert!(back.is_none());
        let lost = world.loses_by_dying(home);
        let laid = world.lay_out(lost, empty, 10, &mut game.random).unwrap();
        let corpse = laid.corpse().unwrap();
        keep(
            &mut game.land.world,
            &mut disk.files,
            Some(donor),
            corpse,
            Some(game.land.rooms[0]),
        )
        .unwrap();
        let dead = save(&mut game.land.world, donor, -2, NOW.0 + 1)
            .unwrap()
            .save;
        let installed = dead.install(&mut game.land.world, &mut disk.files).unwrap();
        let _ = game.land.world.let_go(laid, Some(installed)).unwrap();

        // A save prepared before looting cannot commit after coins move.
        let stale_before_get = save(&mut game.land.world, people[0], -2, NOW.0 + 2)
            .unwrap()
            .save;

        let get = |who, argument: &str| {
            Say::Do(Does {
                who,
                command: Command::find(b"get").unwrap(),
                argument: argument.into(),
            })
        };
        if case.follower_takes_ring {
            let events = game.say(&get(1, " ring corpse"));
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, Event::Read(1, text) if text.as_bytes().starts_with(b"You get a ring"))),
                "{}: {events:?}",
                case.label
            );
        }
        let get_arg = if case.looter_takes_ring {
            " all corpse"
        } else {
            " gold corpse"
        };
        let events = game.say(&get(0, get_arg));
        let line = format!("There was {} coins.\n\r", case.amount);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::Read(0, text) if text.as_bytes() == line.as_bytes())),
            "{}: {events:?}",
            case.label
        );
        // Settle between pulses must never unlink the corpse while coin shares wait.
        settle_soon(&mut game.land.world, &mut disk.files);
        assert!(disk.copy().is_some(), "{}: premature unlink", case.label);

        // Stale save from before looting is rejected.
        assert!(
            stale_before_get
                .install(&mut game.land.world, &mut disk.files)
                .is_err(),
            "{}: stale save accepted",
            case.label
        );

        for (step, who_ch) in case.writes.chars().enumerate() {
            let who = match who_ch {
                'A' => 0,
                'B' => 1,
                _ => unreachable!(),
            };
            if step == 0
                && let Some(fault) = case.fault
            {
                let key = if fault == COPY {
                    COPY.to_owned()
                } else {
                    save_of(fault)
                };
                disk.files.fault = Some(Fault::Fails(key));
            } else {
                disk.files.fault = None;
            }
            let result = write(&mut game, &mut disk, who, 10 + step as i64);
            if step == 0 && case.fault == Some("propann") {
                assert!(result.is_err(), "{}: refused save succeeded", case.label);
            } else {
                assert!(
                    result.is_ok(),
                    "{}: write {step} failed: {result:?}",
                    case.label
                );
            }
        }
        if case.retry_after_clear {
            disk.files.fault = None;
            assert_eq!(
                retire(&mut game.land.world, &mut disk.files),
                Readiness::Clear,
                "{}",
                case.label
            );
        }
        settle_soon(&mut game.land.world, &mut disk.files);

        // Also check that a fresh pickup() on a saved player finds no remaining claim.
        if case.writes == "AB" || case.writes == "BA" {
            for (who, &person) in people.iter().enumerate() {
                let fresh = save(&mut game.land.world, person, -2, NOW.0 + 30)
                    .unwrap()
                    .save;
                assert!(
                    pickup(&game.land.world, &fresh).unwrap().is_none(),
                    "{}: leftover claim for {who}",
                    case.label
                );
            }
        }

        let (coins, hands, rings) = reopen(&mut disk, &NAMES);
        assert_eq!(
            (coins, [hands[0], hands[1]]),
            case.expected,
            "case {}",
            case.label
        );
        assert_eq!(
            coins + (hands[0] - BASE_GOLD) + (hands[1] - BASE_GOLD),
            i64::from(case.amount),
            "case {} lost/duplicated coins",
            case.label
        );
        assert_eq!(
            rings,
            usize::from(case.ring),
            "case {} lost/duplicated ring",
            case.label
        );
    }

    // Three-player split (37 -> 13, 12, 12) across partial and full save orders.
    const THREE: [&str; 3] = ["propann", "propben", "propcal"];
    for (order, expected) in [
        ("A", (24, [BASE_GOLD + 13, BASE_GOLD, BASE_GOLD])),
        ("AA", (24, [BASE_GOLD + 13, BASE_GOLD, BASE_GOLD])),
        ("BC", (13, [BASE_GOLD, BASE_GOLD + 12, BASE_GOLD + 12])),
        ("CAB", (0, [BASE_GOLD + 13, BASE_GOLD + 12, BASE_GOLD + 12])),
    ] {
        let mut scene = Scene {
            land: Land {
                rooms_before: 3_000,
                rooms: vec![Room::default()],
                characters: THREE
                    .map(|name| Character {
                        room: Some(0),
                        words: name.into(),
                        name: name.into(),
                        position: 8,
                        level: 40,
                        flags: 1 << 22,
                        affected: GROUP,
                        own: Some(Own {
                            gold: [BASE_GOLD as i32, BASE_BANK as i32],
                            since: NOW.0,
                            ..Own::default()
                        }),
                        ..Character::default()
                    })
                    .into(),
                items: vec![Thing {
                    words: "corpse propdan".into(),
                    name: "the corpse of Propdan".into(),
                    kind: ITEM_CONTAINER,
                    values: [0, 0, 2, 0],
                    rent: -1,
                    remains: Some(DIED.into()),
                    ..Thing::default()
                }],
            },
            connections: vec![Some(0), Some(1), Some(2)],
            follows: vec![(1, 0), (2, 0)],
            ..Scene::default()
        };
        scene.land.characters.push(Character {
            room: Some(0),
            words: DIED.into(),
            name: DIED.into(),
            position: 8,
            level: 100,
            own: Some(Own {
                gold: [37, i32::MAX],
                since: NOW.0,
                ..Own::default()
            }),
            ..Character::default()
        });
        let mut game = telling::Ours::new(&scene);
        let mut disk = Ours::default();
        let people = [
            game.land.characters[0],
            game.land.characters[1],
            game.land.characters[2],
        ];
        for &person in &people {
            let s = save(&mut game.land.world, person, -2, NOW.0).unwrap().save;
            let _ = s.install(&mut game.land.world, &mut disk.files).unwrap();
        }
        let donor = game.land.characters[3];
        let empty = game.land.world.remove_item(game.land.items[0]).unwrap();
        let alive = save(&mut game.land.world, donor, -2, NOW.0).unwrap().save;
        let _ = alive
            .install(&mut game.land.world, &mut disk.files)
            .unwrap();
        let killed = game.land.world.kill(donor).unwrap();
        let (home, _) = game.land.world.comes_home(killed.unrewarded());
        let lost = game.land.world.loses_by_dying(home);
        let laid = game
            .land
            .world
            .lay_out(lost, empty, 10, &mut game.random)
            .unwrap();
        let corpse = laid.corpse().unwrap();
        keep(
            &mut game.land.world,
            &mut disk.files,
            Some(donor),
            corpse,
            Some(game.land.rooms[0]),
        )
        .unwrap();
        let dead = save(&mut game.land.world, donor, -2, NOW.0 + 1)
            .unwrap()
            .save;
        let installed = dead.install(&mut game.land.world, &mut disk.files).unwrap();
        let _ = game.land.world.let_go(laid, Some(installed)).unwrap();

        let _ = game.say(&Say::Do(Does {
            who: 0,
            command: Command::find(b"get").unwrap(),
            argument: " gold corpse".into(),
        }));
        settle_soon(&mut game.land.world, &mut disk.files);
        assert!(
            disk.copy().is_some(),
            "3-player order {order}: premature unlink"
        );
        for (step, ch) in order.chars().enumerate() {
            let who = match ch {
                'A' => 0,
                'B' => 1,
                'C' => 2,
                _ => unreachable!(),
            };
            let s = save(
                &mut game.land.world,
                people[who],
                -2,
                NOW.0 + 10 + step as i64,
            )
            .unwrap()
            .save;
            let _ = s.install(&mut game.land.world, &mut disk.files).unwrap();
        }
        settle_soon(&mut game.land.world, &mut disk.files);
        let (coins, hands, _) = reopen(&mut disk, &THREE);
        assert_eq!(
            (coins, [hands[0], hands[1], hands[2]]),
            expected,
            "order {order}"
        );
        assert_eq!(
            coins + (hands[0] - BASE_GOLD) + (hands[1] - BASE_GOLD) + (hands[2] - BASE_GOLD),
            37
        );
    }
}
