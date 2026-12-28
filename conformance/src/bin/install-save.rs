//! `install-save LIB FILE..`: each file holds a save of the same player, and `game::save` puts one
//! after the other in the place of the last in LIB, as the Rust server will. A save that does not
//! get there is tried once more. A separate program, so that a test can kill it at any file
//! operation, and see what it asks of the system.
//!
//! What it hears of each save goes into the recording of its file operations: `told`, or `failed`
//! with the step. With LIMIT in the environment, no file can have more bytes the first time, as on a
//! disk that is full. The TELL_EARLY control announces the second save before trying it.

use std::io::Write;
use std::path::Path;

use conformance::disk::Folder;
use conformance::places::definitions;
use conformance::saved::to_write;
use game::player::NotInstalled;
use game::save::{FileName, Why, read};
use game::world::live::World;
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (lib, files) = args.split_first().expect("LIB FILE..");
    let lib = Path::new(lib);
    let _lock = tw::runtime::DirLock::acquire(lib.parent().unwrap()).unwrap();
    let mut saves = Folder(lib.to_owned());
    // Nobody plays here.
    let mut world = World::new(definitions().clone());
    limit(
        std::env::var("LIMIT")
            .ok()
            .map(|most| most.parse().unwrap()),
    );
    let tell_early = std::env::var("TELL_EARLY").is_ok_and(|value| value == "1");
    for (number, file) in files.iter().enumerate() {
        let save = read(&std::fs::read(file).unwrap()).unwrap();
        let save = save.exact().expect("a save without a fault");
        let mut save = to_write(save);
        let early = tell_early && number == 1;
        if early {
            let name = FileName::of(save.save().character.names.name.as_bytes()).unwrap();
            note(json!({"op": "told", "a": name.as_str()}));
        }
        for _ in 0..2 {
            match save.install(&mut world, &mut saves) {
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
