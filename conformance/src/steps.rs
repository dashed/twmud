//! What `spock test` says to a driver, and what it wants to hear: a line of JSON each. See `mode = drive`
//! in the manual of spock.

use std::io::{BufRead, Write};

use serde_json::{Value, json};

/// Answers until spock has enough. `does` gets the name of a step, without its type, and what it is
/// done with, also a number or `true` as text, or nothing for a new beginning. It says whether that was
/// possible, and how things are then.
pub fn serve(mut does: impl FnMut(Option<(&str, &[&str])>) -> (bool, Value)) {
    for request in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&request.unwrap()).expect("a JSON line");
        let (took, state) = match request["op"].as_str() {
            Some("reset") => does(None),
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let (_, action) = action.split_once("::").unwrap();
                let args = request["args"].as_array().into_iter().flatten();
                let args: Vec<String> = args.map(word).collect();
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                does(Some((action, &args)))
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        let outcome = if took { "took" } else { "refused" };
        println!("{}", json!({"outcome": outcome, "state": state}));
        std::io::stdout().flush().unwrap();
    }
}

fn word(arg: &Value) -> String {
    arg.as_str().map_or_else(|| arg.to_string(), str::to_owned)
}
