//! Lets `spock test` wake a zone and let it fall asleep: the driver for the tests in spec/waking.spock.
//! The steps are in `conformance::waking`.
//!
//! `--rust` is `game`, and `--begins-again` the same with a mistake that spock must notice.

use conformance::steps;
use conformance::waking::Waking;

fn main() {
    let begins_again = match std::env::args().nth(1).as_deref() {
        Some("--rust") => false,
        Some("--begins-again") => true,
        mode => panic!("no such mode: {mode:?}"),
    };
    let mut waking = Waking::new(begins_again);
    steps::serve(|step| {
        let took = match step {
            None => {
                waking = Waking::new(begins_again);
                true
            }
            Some((action, args)) => waking.step(action, args),
        };
        (took, waking.state())
    });
}
