//! Who owns the bell as the builder reads and removes rooms. The script's
//! constant and the value a knock left on the room are separate observations.

use std::fs;

use conformance::drive::{Program, numbers};
use conformance::steps;
use game::program::{Current, Literal, Owner, Trigger, Value};
use game::world::template::{Files, ProgramFile};
use serde_json::json;

use super::{Bank, record};

fn files(mut put: impl FnMut(&str, Vec<u8>)) {
    for (name, note) in [("brass", 1), ("silver", 2)] {
        let text = conformance::programs::room_bell(note);
        put(&format!("progs/roomprogs/{name}.prg"), text.into_bytes());
    }
}

fn drive(mut act: impl FnMut(&str) -> (i64, i64)) {
    let (mut note, mut heard) = (0, 0);
    steps::serve(|request| {
        let action = request.map_or("reset", |(name, _)| name);
        let enabled = action != "knock" || note != 0;
        if enabled {
            (note, heard) = act(action);
        }
        (enabled, json!({ "note": note, "heard": heard }))
    });
}

fn cpp(wrong: bool) {
    let path = std::env::var_os("ROOM_TIMERS").expect("ROOM_TIMERS is not set");
    let lib = conformance::scratch_for_process("bell").join("lib");
    fs::create_dir_all(lib.join("progs/roomprogs")).unwrap();
    files(|name, bytes| fs::write(lib.join(name), bytes).unwrap());
    fs::create_dir(lib.join("world")).unwrap();
    fs::write(lib.join("world/Bank"), record(false)).unwrap();
    let mut server = Program::start(std::process::Command::new(path).current_dir(&lib));
    drive(|action| {
        let step = if matches!(action, "brass" | "silver" | "missing") {
            let name = if wrong && action == "brass" {
                "silver"
            } else {
                action
            };
            fs::write(lib.join("progs/roomprog.ini"), format!("1 {name}\n")).unwrap();
            "read"
        } else {
            action
        };
        let answer = server.ask(&format!("bell-{step}"));
        let &[note, heard] = &numbers(&answer)[..] else {
            panic!("{action}: {answer}");
        };
        (note, heard)
    });
}

fn note(bank: &Bank, programs: &Current) -> i64 {
    let Some(number) = bank.world.room_with_script(bank.source) else {
        return 0;
    };
    let active = programs.snapshot();
    let script = &active.rooms[&number];
    let [function] = script.functions() else {
        panic!("one command");
    };
    assert_eq!(function.trigger, Some(Trigger::Command));
    let [(name, Literal::Number(pitch))] = script.constants() else {
        panic!("one number");
    };
    assert!(name.eq_ignore_ascii_case(b"NOTE"));
    *pitch
}

fn heard(bank: &Bank) -> i64 {
    match bank
        .world
        .variables_of(Owner::Room(bank.source))
        .get(b"heard")
    {
        Some(Value::Number(value)) => *value,
        None => 0,
        _ => panic!("a number"),
    }
}

fn rust(forgets: bool) {
    let mut game = None;
    drive(|action| {
        if action == "reset" {
            let bank = Bank::new(false);
            let (programs, _) = Current::at_start(bank.world.programs());
            game = Some((bank, programs));
        }
        let (bank, programs) = game.as_mut().unwrap();
        let owner = Owner::Room(bank.source);
        match action {
            "reset" => {}
            "brass" | "silver" | "missing" => {
                programs
                    .reread(&mut bank.world, ProgramFile::Rooms, || {
                        let mut source = Files::default();
                        files(|name, bytes| source.insert(name, bytes));
                        source.insert("progs/roomprog.ini", format!("1 {action}\n").into_bytes());
                        source
                    })
                    .unwrap();
            }
            "knock" => {
                // The live comparison plays the command in both games. For this
                // projection use the same Rust write as SetVar in server/programs.
                bank.occupied_by(Some(bank.player));
                let pitch = note(bank, programs);
                bank.world
                    .leaves_variable(owner, b"heard", Value::Number(pitch));
                bank.occupied_by(None);
            }
            "reads_again" if forgets && heard(bank) != 0 => bank.replace(),
            "reads_again" => bank.read_bank(),
            "rebuild" => {
                let old = bank.source;
                bank.replace();
                assert!(bank.world.room_with_script(old).is_none());
                assert!(bank.world.variables_of(owner).iter().next().is_none());
                bank.world
                    .leaves_variable(owner, b"heard", Value::Number(3));
                assert!(bank.world.variables_of(owner).iter().next().is_none());
            }
            _ => panic!("unknown bell step {action}"),
        }
        (note(bank, programs), heard(bank))
    });
}

pub(super) fn serve(side: &str) {
    match side {
        "cpp" | "wrong" => cpp(side == "wrong"),
        "rust" | "forgets" => rust(side == "forgets"),
        _ => panic!("unknown bell driver {side}"),
    }
}
