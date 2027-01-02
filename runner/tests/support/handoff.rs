//! One disposable world. A real stand-alone server must read what the other saved.

use std::os::unix::fs::MetadataExt;

use savefile::{Holder, Slot};
use tw::saves::Whole;

use super::*;

const WITNESS: &str = "Gmwatcher"; // A second mortal in this world.

// The lock names this launcher and its game. Check both live executables.
fn owner(runtime: &Runtime, live: &Serve, expected: &Path) -> u32 {
    let record = fs::read_to_string(runtime.dir().join(tw::runtime::LOCK_FILE)).unwrap();
    let mut ids = record.lines();
    assert_eq!(ids.next().unwrap(), format!("tw {}", live.tw.id()));
    let pid: u32 = ids
        .next()
        .unwrap()
        .strip_prefix("server ")
        .unwrap()
        .parse()
        .unwrap();
    assert!(pid > 0 && ids.next().is_none());
    for (id, file) in [
        (live.tw.id(), Path::new(env!("CARGO_BIN_EXE_tw"))),
        (pid, expected),
    ] {
        let path = format!("/proc/{id}/exe");
        let here = fs::metadata(&path).unwrap();
        let wanted = fs::metadata(file).unwrap();
        assert_eq!((here.dev(), here.ino()), (wanted.dev(), wanted.ino()));
        assert_eq!(fs::read_link(path).unwrap(), file.canonicalize().unwrap());
    }
    pid
}

fn saves(runtime: &Runtime) -> [Vec<u8>; 2] {
    [MORTAL, WITNESS].map(|name| {
        let lower = name.to_lowercase();
        let dir = runtime.dir().join("lib/players.d").join(&lower[..1]);
        let bytes = fs::read(dir.join(lower)).unwrap();
        let save = Whole::read(bytes).unwrap();
        let found = save.save().character.names.name.as_bytes();
        assert!(found.eq_ignore_ascii_case(name.as_bytes()));
        save.bytes().to_vec()
    })
}

// A collision on the listening port alone must not count as a refusal.
fn refused(runtime: &Runtime, replacement: &Path, live: &Serve) {
    let before = saves(runtime);
    let response = tw()
        .args(["serve", "--port", &runtime.port.to_string(), "--dir"])
        .arg(runtime.dir())
        .env("TW_SERVER", replacement)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!response.status.success());
    let reason = format!("is in use: another tw (pid {}) is using it", live.tw.id());
    assert!(String::from_utf8_lossy(&response.stderr).contains(&reason));
    assert!(
        saves(runtime) == before,
        "the refused launch changed a save"
    );
}

// Character creation uses the same ordinary prompts and passwords as the walks.
fn create(runtime: &Runtime) {
    thread::scope(|scope| {
        for name in [MORTAL, WITNESS] {
            scope.spawn(move || {
                let mut player = Telnet::connect(runtime.port, false);
                player.create(name);
                if name == MORTAL {
                    for input in ["wear helmet", "put bread bag", "alias greet say Well met"] {
                        player.send(input);
                    }
                }
                assert!(player.command("save").contains("Saving."));
                player.leave();
            });
        }
    });
}

fn observer(port: u16) -> Telnet {
    let mut witness = Telnet::connect(port, true);
    witness.send(WITNESS);
    witness.expect("Password: ");
    witness.send("secret1");
    witness.expect("PRESS RETURN: ");
    witness.send("");
    witness.enter();
    witness
}

fn character(web: &Web, reconnect: bool) -> Page {
    let mut page = web.page();
    page.expect("wish to be known? ");
    page.send(MORTAL);
    page.expect("Password: ");
    page.send("secret1");
    if reconnect {
        page.expect("Reconnecting.");
    } else {
        page.expect("PRESS RETURN: ");
        page.send("");
        page.expect("Pick one: ");
        page.send("1");
        page.expect("> ");
    }
    let named = page.latest("Char.Name", |_| true);
    assert_eq!(named, json!({"name": MORTAL}));
    let appearance = page.latest("Char.Appearance", |_| true);
    assert!(
        appearance["equipment"]["6"]
            .as_str()
            .is_some_and(|item| item.contains("helmet")),
        "{appearance}"
    );
    assert!(!appearance.to_string().contains("bread"));
    let vitals = page.latest("Char.Vitals", |_| true);
    for key in ["hp", "maxhp", "mana", "maxmana", "move", "maxmove"] {
        assert!(vitals[key].is_i64());
    }
    page
}

fn things(page: &mut Page, greeting: &str) {
    // The following Save has its own unambiguous answer. Let it mark
    // the end of the alias output just as the unknown commands do.
    const END: &str = "Wanna try typing that again?";
    for (command, text, next, end) in [
        ("equipment", "helmet", "qqend", END),
        ("look in bag", "a load of bread", "qqend", END),
        ("greet", greeting, "save", "Saving."),
    ] {
        page.send(command);
        page.send(next);
        let answer = page.expect(end);
        assert!(answer.contains(text), "{command} did not show {text}");
    }
}

// Check the relationship on disk as well. A loose loaf and an unequipped
// helmet cannot count as success, even if they both appear in a listing.
fn carried(bytes: Vec<u8>, greeting: &str) {
    let whole = Whole::read(bytes).unwrap();
    let save = whole.save();
    let say = format!("say {greeting}");
    let alias = |a: &&savefile::Alias| a.word().as_bytes() == b"greet";
    let mut matched = save.aliases.iter().filter(alias);
    assert_eq!(matched.next().unwrap().line().as_bytes(), say.as_bytes());
    assert!(matched.next().is_none());
    let mut helmets = 0;
    let mut loaves = 0;
    for (_, holder, item) in save.items.iter() {
        let short = String::from_utf8_lossy(item.short_description.as_bytes());
        if short.contains("helmet") {
            assert_eq!(holder, Holder::Worn(Slot::Head));
            helmets += 1;
        }
        if short.contains("a load of bread")
            && let Holder::In(parent) = holder
        {
            let (_, place, bag) = save.items.iter().find(|&(id, _, _)| id == parent).unwrap();
            assert_eq!(place, Holder::Carried);
            assert!(String::from_utf8_lossy(bag.name.as_bytes()).contains("bag"));
            loaves += 1;
        }
    }
    assert_eq!((helmets, loaves), (1, 1));
}

#[test]
#[ignore = "builds and runs both real servers: cargo test -p tw --test gmcp -- --ignored"]
fn the_same_player_returns_across_both_servers() {
    // Port 3 is free. Only macOS uses 6 and 7 for the replay of a refusal.
    let mut runtime = Runtime::new("handoff", port(6));
    let cpp = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/normal/thievesworld");
    let rust = game_binary();
    assert!(rust.ends_with("server"));
    let web = Web::start(port(3), runtime.port);
    let mut previous: Option<[Vec<u8>; 2]> = None;
    let mut greeting = "Well met";
    for (round, binary) in [&cpp, &rust, &cpp, &rust].into_iter().enumerate() {
        runtime.binary = (binary == &rust).then(|| rust.clone());
        let mut live = runtime.serve(&[]);
        let pid = owner(&runtime, &live, binary);
        if let Some(expected) = previous.take() {
            assert!(saves(&runtime) == expected, "a save changed before login");
        } else {
            create(&runtime);
        }
        let other = if binary == &rust { &cpp } else { &rust };
        refused(&runtime, other, &live);
        assert_eq!(owner(&runtime, &live, binary), pid);

        // The two clients can log in on the same pulses. Wait for both
        // players and their room reports before dropping the first line.
        let (mut witness, mut page) = thread::scope(|scope| {
            let other = scope.spawn(|| observer(runtime.port));
            let page = character(&web, false);
            (other.join().unwrap(), page)
        });
        let here = witness.room(|r| r["num"].is_i64());
        assert_eq!(page.room(|r| r["num"].is_i64())["num"], here["num"]);
        things(&mut page, greeting);
        // The last person to tell them something belongs to the waiting
        // character. Reloading equipment and aliases alone would lose it.
        witness.send(&format!("tell {MORTAL} wait here"));
        page.expect("tells you 'wait here'");
        page.socket.close(None).unwrap();
        drop(page);
        witness.expect("has lost his link.");
        let mut back = character(&web, true);
        witness.expect("has reconnected.");
        assert_eq!(back.room(|r| r["num"].is_i64())["num"], here["num"]);
        if round == 1 {
            // A rollback must keep a change made by the Rust game, not
            // merely present the character as the C++ game left it.
            greeting = "The tide turns";
            back.send(&format!("alias greet say {greeting}"));
        }
        back.send("reply still here");
        things(&mut back, greeting);
        let heard = witness.expect(greeting);
        assert!(heard.contains("tells you 'still here'"), "{heard}");
        let [saved, _] = saves(&runtime);
        carried(saved, greeting);
        assert_eq!(owner(&runtime, &live, binary), pid);
        assert!(live.interrupt(), "the launcher did not stop");
        assert!(live.tw.wait().unwrap().success());
        let report = read(&live.messages);
        assert!(report.contains("server stopped; characters are saved"));
        assert!(!report.contains("starting the server (run "));
        let after = saves(&runtime);
        carried(after[0].clone(), greeting);
        previous = Some(after);
    }
}
