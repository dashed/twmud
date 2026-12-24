//! Lets `spock test` have a character log in, live and be saved: the driver for the tests in
//! spec/logins.spock. The steps are in `conformance::logins`.
//!
//! `--cpp` is the C++ server, through the program that `SAVE` names (`drive/save.c`), `--rust` is
//! `game::player`, and with `--both` the character goes from the one to the other at each login.
//! `--turned` is the Rust one with a mistake that spock must notice.

use std::io::{BufRead, Write};

use conformance::logins::{Logins, Plays};
use conformance::saved::Server;
use serde_json::{Value, json};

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
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let mut outcome = "took";
        match request["op"].as_str() {
            Some("reset") => logins.reset(),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let (_, action) = action.split_once("::").unwrap();
                let args = request["args"].as_array().into_iter().flatten();
                let args: Vec<&str> = args.map(|arg| arg.as_str().unwrap()).collect();
                if !logins.step(action, &args) {
                    outcome = "refused";
                }
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        }
        println!("{}", json!({"outcome": outcome, "state": logins.state()}));
        std::io::stdout().flush().unwrap();
    }
    logins.stop();
}
