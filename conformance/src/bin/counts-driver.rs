//! Lets `spock test` count items while a player comes, goes and is deleted: the driver for the tests in
//! spec/counts.spock. The steps are in `conformance::counts`.
//!
//! `--cpp` is the C++ server, through the program that `SAVE` names (`drive/save.c`), and `--rust` is
//! `game`. The other modes have mistakes that spock must notice.

use conformance::counts::{Counts, Who};
use conformance::saved::Server;
use conformance::steps;

fn main() {
    let who = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => Who::Cpp,
        Some("--rust") => Who::Rust,
        Some("--forgets") => Who::Forgets,
        Some("--short") => Who::Short,
        Some("--short-cpp") => Who::ShortCpp,
        mode => panic!("no such mode: {mode:?}"),
    };
    let program = std::env::var_os("SAVE").expect("SAVE is not set");
    let mut counts = Counts::new(who, |world| Server::run(program.as_ref(), &world.lib()));
    steps::serve(|step| {
        let took = match step {
            None => {
                counts.reset();
                true
            }
            Some((action, args)) => counts.step(action, args),
        };
        (took, counts.state())
    });
    counts.stop();
}
