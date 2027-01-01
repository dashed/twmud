//! `prepare SOURCE_LIB DIR serve|reset|sandbox`: one start of `tw`, up to where it would run the
//! server. `prepare SAMPLE DIR transfer` performs one transfer under the same lock.
//! Use `retry` for a transfer expected to retain one failed cleanup.
//! `prepare LIB DIR receive` collects mail after picking up an item.
//! A separate program, so that a test can kill it at any file operation.

use std::path::Path;
use std::process::ExitCode;

use tw::runtime::Use;

#[path = "prepare/receive.rs"]
mod receive;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, dir, mode] = &args[..] else {
        eprintln!(
            "usage: prepare SOURCE_LIB DIR serve|reset|sandbox|receive or prepare SAMPLE DIR transfer|retry"
        );
        return ExitCode::from(2);
    };
    if mode == "transfer" || mode == "retry" {
        transfer(Path::new(source), Path::new(dir), mode == "retry");
        return ExitCode::SUCCESS;
    }
    let purpose = match mode.as_str() {
        "receive" => {
            receive::receive(Path::new(dir));
            return ExitCode::SUCCESS;
        }
        "serve" => Use::Serve,
        "reset" => Use::Sandbox { fresh: true },
        "sandbox" => Use::Sandbox { fresh: false },
        _ => panic!("no mode {mode}"),
    };
    let dir = Path::new(dir);
    let started = tw::runtime::DirLock::acquire(dir)
        .and_then(|_lock| tw::runtime::prepare(Path::new(source), dir, purpose));
    match started {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// File operations and replies come from the same single-threaded writer.
/// The recorder closes each row before the operation returns. An ordinary
/// read of its log is itself unrecorded.
fn mark(reply: &str) {
    use std::io::Write;
    if let Some(log) = std::env::var_os("FILEOPS_LOG") {
        let n = std::fs::read_to_string(log).unwrap().lines().count();
        println!("{reply} {n}");
        std::io::stdout().flush().unwrap();
    }
}

/// A fixture and two exact images in a process the file recorder can stop.
/// Only the test program reads this input. No world is loaded.
fn transfer(input: &Path, dir: &Path, retry: bool) {
    use machine::install::handover::{Blocked, Body, Completion, save_with_corpse};
    use rules::install::collection::{Owner, Unfinished};
    use rules::name::FileName;

    type Later = Option<(String, Option<Vec<u8>>)>;
    type Sample = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, Later);

    let _lock = tw::runtime::DirLock::acquire(dir).unwrap();
    let lib = dir.join("lib");
    let data = std::fs::read(input).unwrap();
    let (player, before, after, update): Sample = serde_json::from_slice(&data).unwrap();
    let body = match before.as_deref() {
        None => Body::Death(after.as_deref().unwrap()),
        Some(previous) => Body::Loot {
            previous,
            remaining: after.as_deref(),
        },
    };
    let name = FileName::of(b"Ann").unwrap();
    let mut result = save_with_corpse(&lib, &name, &player, body).unwrap();
    if let Some((actor, bytes)) = update {
        let Completion::Owed(token, pending) = result else {
            panic!("the transfer did not retain the player");
        };
        assert!(pending.prepared.is_none());
        let (first, again) = pending.failures.into_causes();
        for cause in [first, again] {
            let Unfinished::Action(error) = cause else {
                panic!("expected an error changing the source");
            };
            assert_eq!(error.raw_os_error(), Some(libc::EIO));
        }
        mark("held");
        // Neither the observer's own check nor a later retry can
        // supply the missing evidence of publication at this return.
        let saved = machine::install::Place::of_player(&lib, "ann");
        assert_eq!(std::fs::read(&saved.name).unwrap(), player);
        let source = lib.join(machine::install::handover::CORPSE);
        assert_eq!(
            std::fs::read(source).unwrap().as_slice(),
            before.as_deref().unwrap()
        );
        let blocked = machine::install::ready(&lib).unwrap_err();
        assert_eq!(
            blocked.to_string(),
            "a delivery needs recovery before startup"
        );
        let next = FileName::of(actor.as_bytes()).unwrap();
        let reply = match bytes {
            Some(bytes) => token.continue_corpse_save(&next, &bytes),
            None => {
                if next == name {
                    mark("release");
                }
                token.finish_corpse_save(&next)
            }
        };
        if next != name {
            assert!(matches!(
                reply,
                Err(Blocked::Checking(e)) if e.kind() == std::io::ErrorKind::InvalidData
            ));
            mark("denied");
            return;
        }
        result = reply.unwrap();
    }
    let Completion::Settled(done) = result else {
        panic!("the transfer is still pending");
    };
    assert_eq!(done.owner, Owner::Transferred);
    assert!(done.prepared.is_none());
    if retry {
        let Some(Unfinished::Action(first)) = done.first else {
            panic!("a successful retry lost the first cleanup failure");
        };
        assert_eq!(first.raw_os_error(), Some(libc::EIO));
        mark("retried");
    } else {
        assert!(done.first.is_none());
        mark("transferred");
    }
}
