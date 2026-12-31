//! `install-save LIB FILE..`: install successive saves of one player in LIB through the
//! server's player files, including its choice of disk and both flushes. A save that does not
//! get there is tried once more. A separate program, so that a test can kill it at any file
//! operation, and see what it asks of the system.
//!
//! What it hears of each save goes into the recording of its file operations: `told`, or `failed`
//! with the step. With LIMIT in the environment, no file can have more bytes the first time, as on a
//! disk that is full. The TELL_EARLY control announces the second save before trying it.

use std::io::Write;
use std::path::Path;

use conformance::places::definitions;
use conformance::world::NOW;
use game::player::{NotInstalled, away};
use game::save::{FileName, Why, read};
use game::session::{Change, Name};
use game::world::live::World;
use serde_json::json;
use server::files::Files;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (lib, files) = args.split_first().expect("LIB FILE..");
    let lib = Path::new(lib);
    let _lock = tw::runtime::DirLock::acquire(lib.parent().unwrap()).unwrap();
    let saves = Files::of(lib);
    limit(
        std::env::var("LIMIT")
            .ok()
            .map(|most| most.parse().unwrap()),
    );
    let tell_early = std::env::var("TELL_EARLY").is_ok_and(|value| value == "1");
    for (number, file) in files.iter().enumerate() {
        // Nobody plays here; create if absent or replace the actual current save on disk.
        let mut world = World::new(definitions().clone());
        let wanted = read(&std::fs::read(file).unwrap())
            .unwrap()
            .exact()
            .expect("a save without a fault");
        let name = FileName::of(wanted.save().character.names.name.as_bytes()).unwrap();
        let mut players = saves.of_players(NOW);
        let mut save = match away::open_player(&mut world, &mut players, &name).unwrap() {
            None => away::create(&world, wanted).expect("nobody plays"),
            Some(found) => {
                let who = Name::saved(name.as_str().as_bytes().to_vec());
                let current = away::read(&mut world, &who, &found)
                    .unwrap()
                    .exact()
                    .expect("current save is exact");
                let desc = wanted.save().character.names.description.as_bytes();
                away::change(&world, current, Change::Description(desc)).expect("nobody plays")
            }
        };
        let early = tell_early && number == 1;
        if early {
            note(json!({"op": "told", "a": name.as_str()}));
        }
        for _ in 0..2 {
            match save.install(&mut world, &mut saves.of_players(NOW)) {
                Ok(installed) => {
                    if !early {
                        note(json!({"op": "told", "a": installed.of().as_str()}));
                    }
                    break;
                }
                Err(NotInstalled {
                    save: back, why, ..
                }) => {
                    let Why::Disk(why) = why else {
                        panic!("{why:?}")
                    };
                    note(json!({"op": "failed", "a": format!("{:?}", why.step)}));
                    limit(None);
                    save = *back;
                }
            }
        }
    }
}

/// A write that would make a file longer than this ends in the middle, and says so.
fn limit(most: Option<u64>) {
    let limit = libc::rlimit {
        rlim_cur: most.unwrap_or(libc::RLIM_INFINITY),
        rlim_max: libc::RLIM_INFINITY,
    };
    // SAFETY: the pointer is to a whole struct, and no handler is set.
    let set = unsafe {
        libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
        libc::setrlimit(libc::RLIMIT_FSIZE, &limit)
    };
    assert_eq!(set, 0);
}

fn note(line: serde_json::Value) {
    let Ok(log) = std::env::var("FILEOPS_LOG") else {
        return;
    };
    let mut log = std::fs::OpenOptions::new().append(true).open(log).unwrap();
    writeln!(log, "{line}").unwrap();
}
