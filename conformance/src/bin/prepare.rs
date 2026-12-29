//! `prepare SOURCE_LIB DIR serve|reset|sandbox`: one start of `tw`, up to where it would run the
//! server. `prepare SAMPLE DIR transfer` performs one transfer under the same lock.
//! A separate program, so that a test can kill it at any file operation.

use std::path::Path;
use std::process::ExitCode;

use tw::runtime::Use;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [source, dir, mode] = &args[..] else {
        eprintln!(
            "usage: prepare SOURCE_LIB DIR serve|reset|sandbox or prepare SAMPLE DIR transfer"
        );
        return ExitCode::from(2);
    };
    if mode == "transfer" {
        transfer(Path::new(source), Path::new(dir));
        return ExitCode::SUCCESS;
    }
    let purpose = match mode.as_str() {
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

/// A fixture and two exact images in a process the file recorder can stop.
/// Only the test program reads this input. No world is loaded.
fn transfer(input: &Path, dir: &Path) {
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
        for cause in [pending.first, pending.again] {
            let Unfinished::Action(error) = cause else {
                panic!("expected an error changing the source");
            };
            assert_eq!(error.raw_os_error(), Some(libc::EIO));
        }
        assert!(machine::install::ready(&lib).is_err());
        // A killed child can still tell the parent that it actually
        // received the typed permission, independently of the files.
        use std::io::Write;
        let next = FileName::of(actor.as_bytes()).unwrap();
        println!("held");
        std::io::stdout().flush().unwrap();
        let reply = match bytes {
            Some(bytes) => token.continue_corpse_save(&next, &bytes),
            None => token.finish_corpse_save(&next),
        };
        if next != name {
            assert!(matches!(
                reply,
                Err(Blocked::Checking(e)) if e.kind() == std::io::ErrorKind::InvalidData
            ));
            return;
        }
        result = reply.unwrap();
    }
    let Completion::Settled(done) = result else {
        panic!("the transfer is still pending");
    };
    assert_eq!(done.owner, Owner::Transferred);
    assert!(done.prepared.is_none() && done.first.is_none());
}
