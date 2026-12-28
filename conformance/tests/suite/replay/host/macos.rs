//! Exercise the selected Mac executable and the program saved beside
//! the recording, using only the ordinary generated world and clients.

use std::fs::{self, File};
use std::io::{Read as _, Write as _};
use std::path::Path;

use conformance::asked::Asked;
use conformance::evidence::rehearsal::digest;
use conformance::playable::PASSWORD;
use conformance::server::{Client, Ports, World};
use machine::recording::Format;

use super::super::{Tw, check_server};
use super::{NAME, check_save, player, saved};

fn same_file(first: &Path, second: &Path) {
    let mut left = File::open(first).unwrap();
    let mut right = File::open(second).unwrap();
    assert_eq!(
        left.metadata().unwrap().len(),
        right.metadata().unwrap().len()
    );
    let mut a = [0; 16384];
    let mut b = [0; 16384];
    loop {
        let n = left.read(&mut a).unwrap();
        if n == 0 {
            return;
        }
        right.read_exact(&mut b[..n]).unwrap();
        assert!(
            a[..n] == b[..n],
            "the archived server differs from the selected one"
        );
    }
}

pub(super) fn play_and_watch() {
    let launcher = crate::supervisor::tw();
    let binary = crate::supervisor::game_binary();
    exercise(&launcher, &binary, None);
    if let Some(output) = Asked::MacRehearsal.path() {
        let files = output.join("macos").canonicalize().unwrap();
        exercise(&files.join("tw"), &files.join("server"), Some(&output));
    }
}

fn exercise(launcher: &Path, binary: &Path, receipt: Option<&Path>) {
    let world = World::for_client("recorded-mac");
    let ports = Ports::reserve();
    let mut hero = player();
    hero.aliases.push((b"mark".to_vec(), b"1".to_vec()));
    fs::write(world.save_path(NAME), hero.encode()).unwrap();
    let events = world.root.join("play.jsonl");
    let mut serve = Tw::launch(launcher, &world, "serve", None, |cmd| {
        cmd.args([
            "serve",
            "--time-travel",
            "--record",
            "--port",
            &ports.first.to_string(),
        ])
        .env("TW_EVENTS", &events)
        .env("TW_SERVER", binary)
        // The first moment and the ones after changing time must
        // be available without waiting for a periodic copy.
        .env("TW_TIMELINE_EVERY_MS", "3600000");
    });
    serve.wait_until_it_says("server is ready");
    let process = check_server(&world, &serve, binary);
    let observed = receipt.map(|output| {
        let active = crate::timeline::program(serve.child.id().try_into().unwrap()).unwrap();
        assert_eq!(
            active.canonicalize().unwrap(),
            launcher.canonicalize().unwrap()
        );
        let child = crate::timeline::program(process).unwrap();
        (output, digest(&active).unwrap(), digest(&child).unwrap())
    });

    let ask = |words: &[&str], expected: &str| {
        let mut command = Tw::launch(launcher, &world, "query", None, |cmd| {
            // A replay must use the archived server even in a different
            // checkout where the current build has gone away.
            cmd.args(words).env("TW_SERVER", world.root.join("absent"));
        });
        command.wait_until_it_says(expected);
        command.ends_well()
    };
    ask(&["timeline"], "1 moment to go back to");
    let first = saved(&world, b"1");
    let mut client = Client::connect(ports.first).unwrap();
    client.log_in(NAME, PASSWORD);
    client.enter_game();
    client.send("alias mark 2");
    client.send("save");
    client.expect("Saving.");
    client.send("alias mark 3");
    client.send("alias");
    client.expect("mark: 3");
    let second = saved(&world, b"2");
    ask(&["rewind", "0s"], "went back");
    client.expect("Time has gone back to before you connected.");
    assert_eq!(saved(&world, b"1"), first);
    let after_rewind = ask(&["timeline"], "1 moment to go back to");
    assert!(after_rewind.contains("undo last rewind"));
    ask(&["rewind", "--undo"], "undone:");
    // The original connection comes back, with its unsaved mark. The
    // warning did not log the player out or save that mark prematurely.
    client.expect("The rewind is undone.");
    client.send("alias");
    client.expect("mark: 3");
    assert_eq!(saved(&world, b"2"), second);
    // A successful undo also makes that moment reachable again.
    let answer = ask(&["timeline"], "1 moment to go back to");
    assert!(answer.contains("undo last rewind"));
    check_server(&world, &serve, binary);
    serve.interrupt();
    let supervisor = serve.child.id();
    let stopped = serve.ends_well();
    crate::supervisor::played(&events, supervisor, process);
    assert!(stopped.contains("the server is confined:"), "{stopped}");
    assert!(!stopped.contains("starting the server (run "), "{stopped}");
    let third = saved(&world, b"3");

    let archive = world.root.join("recordings/1");
    let program = archive.join("server");
    same_file(binary, &program);
    let name = world.save_path(NAME);
    let lib = world.lib();
    let relative = name.strip_prefix(&lib).unwrap();
    let played = world.root.join("replay/lib").join(relative);
    let original = archive.join("lib").join(relative);
    for (number, mark, expected) in [(1, b"2", &second), (2, b"1", &first), (3, b"3", &third)] {
        let mut header = [0; 7];
        File::open(archive.join(format!("{number}.rec")))
            .unwrap()
            .read_exact(&mut header)
            .unwrap();
        assert_eq!(&header, Format::HostV1.magic());
        let which = format!("1.{number}");
        let mut words = vec!["replay", &which];
        if number == 1 {
            words.extend(["--watch", "1", "--speed", "1000"]);
        }
        let said = ask(&words, "reached the end of the recording");
        if number == 1 {
            assert!(said.contains("mark: 3"));
        }
        assert_eq!(&check_save(&played, mark), expected);
        assert_eq!(saved(&world, b"3"), third);
        assert_eq!(check_save(&original, b"1"), first);
    }
    if let Some((output, tw, server)) = observed {
        assert_eq!(digest(launcher).unwrap(), tw);
        assert_eq!(digest(&program).unwrap(), server);
        let mut file = File::create_new(output.join("observed")).unwrap();
        writeln!(file, "tw={tw} server={server}").unwrap();
        file.sync_all().unwrap();
    }
    world.delete();
}
