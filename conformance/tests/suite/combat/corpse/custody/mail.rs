//! Interrupt the same save twice, once in the game and once in the
//! launcher. Only a successful rename over the player commits either item.

use std::collections::BTreeSet;

use conformance::save::Save;
use game::save::FileName;

use super::super::pickup_mail;
use super::cuts::{invoke, positions};
use super::*;

struct Pickup {
    names: Names,
    mail: PathBuf,
    pin: PathBuf,
    receipt: PathBuf,
}

impl Pickup {
    fn new(lib: &Path, kind: &str) -> Self {
        let name = FileName::of(b"propann").unwrap();
        let player = Place::of_player(lib, name.as_str()).name;
        Self {
            names: Names::new(lib, kind, &player, &lib.join(CORPSE)),
            mail: lib.join(name.mail()),
            pin: lib.join("players.d/.collected-mail"),
            receipt: lib.join("players.d/.receiving-pickup-propann"),
        }
    }

    fn action(&self, event: &Value) -> Option<&'static str> {
        if event["ok"] != true {
            return None;
        }
        let (op, a, b) = operation(event);
        match op {
            "link" if a == self.mail && b == self.pin => Some("Pin"),
            "rename" if a == self.names.sealed && b == self.receipt => Some("Handoff"),
            "unlink" if a == self.mail => Some("Collect"),
            "unlink" if a == self.pin => Some("Unpin"),
            "unlink" if a == self.receipt => Some("Retire"),
            _ => match self.names.event(op, a, b)? {
                action @ ("Prepare" | "Publish" | "Seal") => Some(action),
                "Clean" => Some("Source"),
                "Abandon" => Some("Retire"),
                _ => None,
            },
        }
    }

    // Include the intermediate links and the flushes of all four
    // directories even when the abstract chart hides these steps.
    fn cuts(&self, events: &[Value]) -> BTreeSet<usize> {
        let n = &self.names;
        let lib = n.source.parent().unwrap();
        positions(events, |event| {
            let (op, a, b) = operation(event);
            event["ok"] == true
                && match op {
                    "create" => a == n.temporary,
                    "fsync" | "rename" | "link" | "unlink" => {
                        a.starts_with(lib) || b.starts_with(lib)
                    }
                    _ => false,
                }
        })
    }

    fn handoff(&self) {
        for (link, file) in [(&self.pin, &self.mail), (&self.receipt, &self.names.target)] {
            let identity = |path| {
                let stat = fs::metadata(path).unwrap();
                (stat.dev(), stat.ino(), stat.nlink())
            };
            assert_eq!(identity(link), identity(file));
            assert_eq!(identity(link).2, 2);
        }
    }

    /// Check individual files outside the writer. Compare the three
    /// locations as well as counts so a switched pair also fails.
    fn admitted(&self, expected: [Option<&[u8]>; 3], orphan: bool) -> Value {
        let n = &self.names;
        ready(n.source.parent().unwrap()).unwrap();
        let [player, corpse, mail] = [&n.target, &n.source, &self.mail]
            .map(|p| p.try_exists().unwrap().then(|| fs::read(p).unwrap()));
        let saved = Save::decode(player.as_deref().unwrap()).unwrap();
        assert_eq!(saved.name, b"Propann");
        let body = corpse.as_deref().map(|b| savefile::read_corpse(b).unwrap());
        let letters = savefile::mail::read(mail.as_deref().unwrap_or_default()).unwrap();
        let items: Vec<_> = letters
            .letters
            .iter()
            .map(|letter| {
                let (item, notes) = savefile::read_item(letter.item).unwrap();
                assert!(notes.is_empty());
                item
            })
            .collect();
        let owners = |name: &[u8]| {
            [
                saved.objects.iter().filter(|o| o.short == name).count(),
                body.iter()
                    .flat_map(|b| b.things())
                    .filter(|(_, _, i)| i.short_description.as_bytes() == name)
                    .count(),
                items
                    .iter()
                    .filter(|i| i.short_description.as_bytes() == name)
                    .count(),
            ]
        };
        let ring = owners(b"a ring");
        let chart = owners(b"a chart");
        let delivered = expected[2].is_none();
        assert_eq!(
            ring,
            if delivered { [1, 0, 0] } else { [0, 1, 0] },
            "ring in player, corpse, mail"
        );
        assert_eq!(
            chart,
            if delivered { [1, 0, 0] } else { [0, 0, 1] },
            "chart in player, corpse, mail"
        );
        assert_eq!(saved.objects.len(), if delivered { 2 } else { 0 });
        assert_eq!(
            [player.as_deref(), corpse.as_deref(), mail.as_deref()],
            expected
        );
        let receiving = n.target.with_extension("receiving");
        for path in n
            .private()
            .into_iter()
            .chain([&self.pin, &self.receipt, &receiving].map(PathBuf::as_path))
        {
            if path != n.temporary || !orphan {
                assert!(!path.try_exists().unwrap(), "unfinished {}", path.display());
            }
        }
        json!({"mode": "open", "marker": "none", "pin": false,
            "player": ring[0] == 1, "source": ring[1] == 1, "mail": chart[2] == 1})
    }

    /// The chart tracks only changes to the common receipt, its pin,
    /// and public owners. Only a flush of the changed folder confirms
    /// that step. A further interruption of repair stutters in recovery.
    fn conform(&self, runs: &[&[Value]], mut admitted: Value) {
        let mut lines = vec![json!({"state": {"mode": "writing"}})];
        let mut dirty = None;
        for (pass, ops) in runs.iter().enumerate() {
            for event in *ops {
                let (op, a, b) = operation(event);
                if op == "kill" && pass == 0 {
                    lines.push(json!({"action": "Interrupt", "state": {"mode": "recovery"}}));
                } else if op == "fsync" && event["ok"] == true && dirty == Some(a) {
                    lines.push(json!({"action": "Confirm", "state": {"dirty": false}}));
                    dirty = None;
                } else if let Some(action) = self.action(event) {
                    assert!(dirty.is_none(), "unconfirmed change before {action}");
                    dirty = if op == "unlink" { a } else { b }.parent();
                    lines.push(json!({"action": action, "state": {"dirty": true}}));
                }
            }
        }
        admitted["answered"] = json!(runs.len() == 1);
        lines.push(json!({"action": "Admit", "state": admitted}));
        let check =
            |trace: &[Value]| not_in_the_model("pickup-mail/PickupMail", &["-hidden", "0"], trace);
        assert_eq!(check(&lines), None, "{lines:?}");
        if runs.len() == 1 {
            let pin = lines.iter().position(|v| v["action"] == "Pin").unwrap();
            lines.drain(pin..pin + 2);
            assert_eq!(lines[pin]["action"], "Publish");
            assert_eq!(check(&lines), Some(pin + 1), "publication without a pin");
        }
    }
}

fn describe(events: &[Value], at: usize) -> String {
    let (op, a, b) = operation(&events[at - 1]);
    let path = if b.as_os_str().is_empty() { a } else { b };
    let prior = if at > 1 {
        let (op, a, _) = operation(&events[at - 2]);
        format!(" after {op} {}", a.display())
    } else {
        String::new()
    };
    format!("#{at} before {op} {}{prior}", path.display())
}

fn exercise(kind: &str, old: &[u8], body: &[u8], mail: &[u8], rest: Option<&[u8]>) {
    let root = scratch(kind).canonicalize().unwrap();
    let lib = root.join("lib");
    let pickup = Pickup::new(&lib, kind);
    let n = &pickup.names;
    let reset = || {
        fs::remove_dir_all(&root).unwrap();
        fs::create_dir_all(n.target.parent().unwrap()).unwrap();
        fs::create_dir_all(pickup.mail.parent().unwrap()).unwrap();
        fs::write(&n.target, old).unwrap();
        fs::write(&n.source, body).unwrap();
        fs::write(&pickup.mail, mail).unwrap();
    };
    reset();
    let before = [Some(old), Some(body), Some(mail)];
    pickup.admitted(before, false);
    let writer = invoke(&root, "receive", false, None);
    let saved = fs::read(&n.target).unwrap();
    let after = [Some(saved.as_slice()), rest, None];
    let delivered = pickup.admitted(after, false);
    let twice = |images, orphan, context: &str| {
        for _ in 0..2 {
            let result = reopen(&root);
            assert!(
                result.status.success(),
                "admission failed after {context}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            pickup.admitted(images, orphan);
        }
    };
    twice(after, false, "clean collection");

    let find = |name| {
        writer
            .iter()
            .position(|v| pickup.action(v) == Some(name))
            .unwrap()
            + 1
    };
    let prepare = find("Prepare");
    let publish = find("Publish");
    let handoff = find("Handoff");
    let cuts = pickup.cuts(&writer);
    assert!(cuts.contains(&(handoff + 1)));
    assert_eq!(
        writer
            .iter()
            .filter(|v| v["ok"] == true && operation(v) == ("fsync", &n.temporary, Path::new("")))
            .count(),
        2
    );
    assert!(
        writer
            .iter()
            .any(|v| v["ok"] == true && operation(v) == ("link", &n.active, &n.taking))
    );
    let mut repairs = Vec::new();
    for &at in &cuts {
        reset();
        let stop = || invoke(&root, "receive", false, Some((&writer, at)));
        let killed = stop();
        let moved = killed.iter().any(|v| pickup.action(v) == Some("Publish"));
        assert_eq!(moved, at > publish);
        let expected = if moved { after } else { before };
        let trigger = format!("{kind} writer {}", describe(&writer, at));
        if at == handoff + 1 {
            pickup.handoff();
        }
        if at != publish && at != publish + 1 {
            twice(expected, at <= prepare, &trigger);
            // Before the first receipt, an interrupted private write
            // may remain. It must not impede a later ordinary pickup.
            if n.temporary.try_exists().unwrap() {
                fs::remove_file(root.join("receive")).unwrap();
                invoke(&root, "receive", false, None);
                pickup.admitted(after, false);
            }
            continue;
        }

        // Capture the complete rollback and roll-forward from the two
        // sides of the actual player rename. Recreate each prefix from
        // scratch before killing the launcher at its own observed call.
        let repair = invoke(&root, "serve", false, None);
        let state = pickup.admitted(expected, false);
        twice(expected, false, &trigger);
        let again = pickup.cuts(&repair);
        let mut resumed = false;
        for &cut in &again {
            reset();
            stop();
            let stopped = invoke(&root, "serve", false, Some((&repair, cut)));
            let why = format!("{trigger}, launcher {}", describe(&repair, cut));
            if cut > 1 && pickup.action(&stopped[cut - 2]) == Some("Retire") {
                assert!(!resumed);
                resumed = true;
                fs::remove_file(root.join("serve")).unwrap();
                let next = invoke(&root, "serve", false, None);
                pickup.conform(
                    &[&killed, &stopped, &next],
                    pickup.admitted(expected, false),
                );
            }
            twice(expected, false, &why);
        }
        assert!(resumed);
        pickup.conform(&[&killed, &repair], state);
        repairs.push((at, again));
    }
    assert_eq!(
        repairs.iter().map(|r| r.0).collect::<Vec<_>>(),
        [publish, publish + 1]
    );
    pickup.conform(&[&writer], delivered);
    println!("{kind} writer {} {cuts:?}", cuts.len());
    for (at, points) in repairs {
        println!(
            "{kind} launcher after writer #{at} {} {points:?}",
            points.len()
        );
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn one_owner_after_pickup_and_mail() {
    let [old, _, ring, letter] = pickup_mail::images();
    exercise("collect-empty", &old, &ring, &letter, None);
    let (both, rest) = pickup_mail::partial();
    exercise("collect-taking", &old, &both, &letter, Some(&rest));
}
