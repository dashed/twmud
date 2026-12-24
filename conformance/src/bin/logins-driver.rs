//! Lets `spock test` have a character log in, live and be saved: the driver for the tests in
//! spec/logins.spock. The steps are in `conformance::logins`.
//!
//! `--cpp` is the C++ server, through the program that `SAVE` names (`drive/save.c`), `--rust` is
//! `game::player`, and with `--both` the character goes from the one to the other at each login.
//! `--turned` is the Rust one with a mistake that spock must notice.

use conformance::logins::{Logins, Plays};
use conformance::saved::Server;
use conformance::steps;

fn main() {
    let plays = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => Plays::Cpp,
        Some("--rust") => Plays::Rust,
        Some("--both") => Plays::Both,
        Some("--turned") => Plays::Turned,
        mode => panic!("no such mode: {mode:?}"),
    };
    let program = std::env::var_os("SAVE").expect("SAVE is not set");
    let mut logins = Logins::new(plays, |world| Server::run(program.as_ref(), &world.lib()));
    steps::serve(|step| {
        let took = match step {
            None => {
                logins.reset();
                true
            }
            Some((action, args)) => logins.step(action, args),
        };
        (took, logins.state())
    });
    logins.stop();
}
