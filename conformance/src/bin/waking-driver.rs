//! Lets `spock test` wake a zone and let it fall asleep: the driver for the tests in spec/waking.spock.
//! The steps are in `conformance::waking`.
//!
//! `--rust` is `game`, and the other modes make mistakes that spock must notice.

use conformance::steps;
use conformance::waking::{Mistake, Waking};

fn main() {
    let mistake = match std::env::args().nth(1).as_deref() {
        Some("--rust") => Mistake::None,
        Some("--begins-again") => Mistake::BeginsAgain,
        Some("--keeps-office") => Mistake::KeepsOffice,
        mode => panic!("no such mode: {mode:?}"),
    };
    let mut waking = Waking::new(mistake);
    steps::serve(|step| {
        let took = match step {
            None => {
                waking = Waking::new(mistake);
                true
            }
            Some((action, args)) => waking.step(action, args),
        };
        (took, waking.state())
    });
}
