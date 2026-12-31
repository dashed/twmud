//! What the server does when a signal comes at a bad moment.
#![cfg(target_os = "linux")]

use std::fs::OpenOptions;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::ExitStatusExt;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::server::{QUICK, World, tail};
use conformance::{insert, interposer};

use crate::game::{MORTAL, enter, person};
use crate::sweep::quiet_world;

const LEAVER: &str = "propleaver";
const PATIENCE: Duration = Duration::from_secs(20);

/// While the server writes a line of its log, it holds the lock of the C library's clock. A crash
/// then, and the end that the server makes of itself after 15 minutes without a pulse, write to the
/// log too. They do not wait for that lock: whoever plays is saved, and the server ends.
#[test]
fn a_crash_in_the_middle_of_the_log_saves_everybody() {
    let library = interposer("log");
    let seen = [libc::SIGSEGV, libc::SIGVTALRM].map(|signal| {
        let world = quiet_world("inthelog");
        for name in [MORTAL, LEAVER] {
            person(&world, name, |_| {});
        }
        let zone = world.root.join("zone");
        let mut server = world.launch(Build::Normal, |command| {
            World::hurry(command, QUICK);
            insert(command, &library);
            command.env("LOG_ZONE", &zone);
        });
        assert!(server.wait_until_ready(), "{}", world.log());
        let mortal = enter(&server, MORTAL);
        let mut leaver = enter(&server, LEAVER);

        let made = Command::new("mkfifo").arg(&zone).status().unwrap();
        assert!(made.success(), "{made}");
        // The log tells of that.
        leaver.hang_up();
        // Nobody can open it to write before the server reads from it. Then the server waits for
        // what is written, which is nothing.
        let start = Instant::now();
        let pipe = loop {
            let mut to_write = OpenOptions::new();
            match to_write
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&zone)
            {
                Ok(pipe) => break pipe,
                Err(e) => assert!(start.elapsed() < PATIENCE, "{e}: {}", world.log()),
            }
            sleep(Duration::from_millis(5));
        };
        server.signal(signal);
        let ended = server.wait(PATIENCE).and_then(|status| status.signal());
        let is_saved = world.lib().join("panic.d").join(MORTAL).exists();
        eprintln!("signal {signal}:\n{}", tail(&world.log(), 12));
        drop((pipe, mortal, server));
        world.delete();
        (signal, ended, is_saved)
    });
    let as_it_should = |signal| (signal, Some(libc::SIGABRT), true);
    assert_eq!(seen, [libc::SIGSEGV, libc::SIGVTALRM].map(as_it_should));
    conformance::inventory::behavior::shows_behaviors(
        "signals::a_crash_in_the_middle_of_the_log_saves_everybody",
        &[conformance::inventory::behavior::Observation::cpp_only(
            "operator",
            "15 minutes of CPU time without a pulse",
            "signals::a_crash_in_the_middle_of_the_log_saves_everybody",
            "signal:SIGVTALRM",
            "sigvtalrm_in_log",
            "signal=SIGABRT",
        )],
    );
}
