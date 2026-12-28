//! Two game instances, with clocks and clients in memory. Only the first
//! gets the commands. The second must reproduce its intermediate save
//! and finish the same turn from the recording alone.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::fs;
use std::io;
use std::rc::Rc;

use conformance::playable::plain_character;
use conformance::save::Save;
use conformance::server::World;
use game::calendar::UnixTime;
use game::gods::shutdown::End;
use machine::recording::{
    To,
    operator::{Control, Remote, Request},
};
use server::host::history::{Finish, Playback, branch::Turns};
use server::host::{Host, Line, NameReply, Read, who::Pass};
use server::options::Options;

const NAME: &str = "prophost";

struct Player {
    lines: Rc<RefCell<VecDeque<&'static str>>>,
    turns: Rc<Cell<usize>>,
    output: Rc<RefCell<Vec<u8>>>,
    blocked: bool,
    dropped: Rc<Cell<bool>>,
}

impl Line for Player {
    fn acted(&mut self) {
        self.turns.set(self.turns.get() + 1);
    }

    fn read(&mut self, most: usize) -> Read {
        // Report the departure exactly once. An abandoned game must
        // never read any later input through this same contact.
        if self.dropped.replace(false) {
            return Read::Gone;
        }
        let Some(line) = self.lines.borrow_mut().pop_front() else {
            return Read::Nothing;
        };
        let bytes = format!("{line}\n").into_bytes();
        assert!(bytes.len() <= most);
        Read::Bytes(bytes)
    }

    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if std::mem::take(&mut self.blocked) {
            return Ok(0);
        }
        let take = bytes.len().min(97);
        self.output.borrow_mut().extend_from_slice(&bytes[..take]);
        Ok(take)
    }
}

struct Viewer(Rc<RefCell<Vec<u8>>>);

impl io::Write for Viewer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn watched(mut bytes: &[u8], clocks: &[u64]) -> [Vec<u8>; 2] {
    use tw::replay::{Record, record};
    let mut sent = [Vec::new(), Vec::new()];
    let mut pulse = 0;
    let mut opened = 0;
    let mut closed = [false; 2];
    let (hello, used) = record(bytes).unwrap();
    assert_eq!(hello, Record::Hello);
    bytes = &bytes[used..];
    while !bytes.is_empty() {
        let (one, used) = record(bytes).unwrap();
        bytes = &bytes[used..];
        match one {
            Record::Opens(n) if n == opened + 1 => opened = n,
            Record::Sent(n, text) if n <= opened && !closed[n as usize - 1] => {
                sent[n as usize - 1].extend(text)
            }
            Record::Closes(n) if n <= opened && !closed[n as usize - 1] => {
                closed[n as usize - 1] = true
            }
            Record::Pulse(n, at) => {
                pulse += 1;
                assert_eq!((n, at), (pulse as u64, clocks[pulse]));
            }
            _ => panic!("a different play session"),
        }
    }
    assert_eq!((opened, closed), (2, [true; 2]));
    assert_eq!(pulse + 1, clocks.len());
    sent
}

struct Start(Rc<RefCell<Option<Player>>>);

impl Host for Start {
    type Line = Player;
    type Visitor = Infallible;

    fn alarm(&mut self) -> bool {
        false
    }

    fn accept_who(&mut self, _: Pass) -> io::Result<Option<(Infallible, Vec<u8>)>> {
        Ok(None)
    }

    fn close_who(&mut self, _: Pass) {}

    fn accept(&mut self) -> io::Result<Option<(Player, Vec<u8>)>> {
        Ok(self
            .0
            .borrow_mut()
            .take()
            .map(|one| (one, b"192.0.2.1".to_vec())))
    }

    fn lookup(&mut self, _: &[u8]) -> Option<NameReply> {
        None
    }
}

fn saved(world: &World, mark: &[u8]) -> Vec<u8> {
    check_save(&world.save_path(NAME), mark)
}

fn check_save(path: &std::path::Path, mark: &[u8]) -> Vec<u8> {
    let bytes = fs::read(path).unwrap();
    let save = Save::decode(&bytes).unwrap();
    assert!(
        save.aliases
            .iter()
            .any(|(name, value)| name == b"mark" && value == mark)
    );
    bytes
}

#[test]
fn the_recorded_command_reaches_both_saves() {
    play(false);
    play(true);
}

fn changed(change: server::host::history::branch::Changed) {
    change.files.published.unwrap();
    change.files.parked.unwrap();
    change.previous.unwrap();
    change.current.unwrap();
}

// Every synthetic pulse is partway through its wall-clock second.
// Restoring only the whole second would change the next timer boundary.
fn sample(now: UnixTime) -> std::time::Duration {
    std::time::Duration::new(now.0 as u64, 125_000_000)
}

fn order(
    server: &mut Turns<Start>,
    pair: &mut (Remote, Control),
    request: Request,
) -> Result<String, String> {
    let (remote, desk) = pair;
    let mut switched = None;
    remote.ask(request).unwrap();
    // A copy must not intervene between an order and its answer.
    assert_eq!(
        remote.ask(Request::Keep).unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    server.take_order(desk, |now| switched = Some(now)).unwrap();
    let result = remote.reply().unwrap().unwrap();
    assert_eq!(
        switched,
        (matches!(request, Request::Change(_)) && result.is_ok()).then(|| sample(server.clock()))
    );
    result
}

fn play(archived: bool) {
    use machine::recording::launch::{History, Mode, Replay, Task};
    let (remote, socket) = Remote::pair().unwrap();
    let mut pair = (remote, Control::open(socket).unwrap());
    let mut hero = plain_character(NAME);
    hero.home = crate::gmcp::SQUARE as i32;
    hero.in_room = hero.home;
    hero.aliases.clear();
    hero.flags = 0;
    hero.conditions = [0, 24, 24];
    // The character must already exist when the recording starts.
    let now = UnixTime(1_750_000_000);
    hero.logon = now.0 as i32;
    hero.birth = hero.logon - 25_000_000;
    let initial = hero.encode();
    let game = || {
        let world = World::for_client("recorded-turn");
        fs::write(world.save_path(NAME), &initial).unwrap();
        let options = Options::replay(world.lib(), &["-a", "-n"]).unwrap();
        (world, options)
    };
    let (live, options) = game();
    let path = live.root.join("turn.rec");
    let history = live.root.join("timeline");
    let kept = live.root.join("rewound");
    fs::create_dir(&history).unwrap();
    fs::create_dir(&kept).unwrap();
    // A file that no command reads must come from the right game too.
    let marker = live.lib().join("which_copy");
    fs::write(&marker, b"before boot").unwrap();
    let turns = Rc::new(Cell::new(0));
    let output = Rc::new(RefCell::new(Vec::new()));
    let lines = Rc::new(RefCell::new(VecDeque::from([
        NAME,
        "",
        "1",
        "alias mark 1",
        "save",
        "alias mark 2",
        "alias",
        "save",
    ])));
    let dropped = Rc::new(Cell::new(false));
    let player = Player {
        dropped: Rc::clone(&dropped),
        lines: Rc::clone(&lines),
        turns: Rc::clone(&turns),
        output: Rc::clone(&output),
        blocked: true,
    };
    let limit = 1 << 20;
    let incoming = Rc::new(RefCell::new(Some(player)));
    let newcomer = Rc::new(RefCell::new(Vec::new()));
    let start = Start(Rc::clone(&incoming));
    let file = live.root.join("1.rec");
    let selected = if archived {
        History::Archive(file.clone())
    } else {
        History::Memory(std::num::NonZeroUsize::new(limit).unwrap())
    };
    let choice = Task::read(|key| match key {
        "TW_RECORD" if archived => Some(file.clone().into_os_string()),
        "TW_TIMELINE" => Some(selected.instruction()),
        _ => None,
    });
    let Task::Live(Mode::Timeline(history)) = choice.unwrap() else {
        panic!("lost the request to keep moments");
    };
    assert_eq!(history, selected);
    let mut server = Turns::capture(start, options, now, history).unwrap();
    assert_eq!(file.exists(), archived);
    let available = |n: usize| -> Result<Option<usize>, String> { Ok((!archived).then_some(n)) };
    let mut first = None;
    assert_eq!(
        order(&mut server, &mut pair, Request::List).unwrap(),
        "no moment to go back to yet\n"
    );
    for beat in 1..=24 {
        server.pulse(
            UnixTime(now.0 + (beat - 1) / 4),
            sample(UnixTime(now.0 + beat / 4)),
        );
        if first.is_none() && turns.get() == 2 {
            first = Some((server.keep().unwrap(), server.clock(), saved(&live, b"1")));
            *incoming.borrow_mut() = Some(Player {
                lines: Rc::default(),
                turns: Rc::default(),
                output: Rc::clone(&newcomer),
                blocked: false,
                dropped: Rc::default(),
            });
        }
    }
    let (at, then, before) = first.expect("the first save was reached");
    let saved_once = Save::decode(&before).unwrap();
    assert!(i64::from(saved_once.birth) < now.0);
    assert!(i64::from(saved_once.logon) >= now.0);
    assert_eq!(saved_once.birth, hero.birth);
    let later = server.clock();
    assert!(later.0 > then.0);
    assert_eq!(turns.get(), 5);
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 2"));
    let mut delivered = output.borrow().clone();
    let welcome = newcomer.borrow().clone();
    assert!(!welcome.is_empty());
    let second = saved(&live, b"2");
    order(&mut server, &mut pair, Request::Keep).unwrap();
    let later_cut = server.nearest(std::time::Duration::ZERO).unwrap().cut();
    let remaining = limit - later_cut.bytes() as usize;
    assert_eq!(server.bytes_left(), available(remaining));
    fs::write(&marker, b"second turn").unwrap();
    // Failure to obtain the exact first files leaves the present alone.
    let first = history.join("before");
    let missing = history.join("missing");
    fs::rename(&first, &missing).unwrap();
    let elapsed = (later.0 - then.0) as u64;
    let request = Request::from_client(&format!("ago {elapsed}")).unwrap();
    assert!(order(&mut server, &mut pair, request).is_err());
    // A new directory that happens to have the original's name and
    // contents cannot acquire that directory's identity.
    machine::install::timeline::clone_tree(&missing, &first).unwrap();
    assert!(server.rewind(&at).is_err());
    fs::rename(&first, missing.with_file_name("other")).unwrap();
    fs::rename(&missing, &first).unwrap();
    assert!(!live.root.join("2.rec").exists());
    assert!(server.undo().unwrap().is_none());
    assert_eq!(saved(&live, b"2"), second);

    assert_eq!(fs::read(&marker).unwrap(), b"second turn");
    assert_eq!(*output.borrow(), delivered);
    assert_eq!(*newcomer.borrow(), welcome);
    let listing = order(&mut server, &mut pair, Request::List).unwrap();
    assert!(listing.starts_with("2 moments to go back to\n"));
    let chosen = server
        .nearest(std::time::Duration::from_secs(elapsed))
        .unwrap();
    assert_eq!(chosen.cut(), at.cut());
    let unit = if elapsed == 1 { "second" } else { "seconds" };
    assert_eq!(
        order(&mut server, &mut pair, request).unwrap(),
        format!("went back {elapsed} {unit}; `tw rewind --undo` returns")
    );
    let notice = format!("\r\n*** Time goes back {elapsed} {unit}. ***\r\n");
    assert!(output.borrow().ends_with(notice.as_bytes()));
    let lost =
        b"\r\n*** Time has gone back to before you connected. Connect again to play on. ***\r\n";
    assert!(newcomer.borrow().ends_with(lost));
    newcomer.borrow_mut().clear();
    assert_eq!(server.clock(), then);
    assert_eq!(server.bytes_left(), available(remaining));
    assert_eq!(saved(&live, b"1"), before);
    let parked = kept.join(later.0.to_string());
    let name = live.save_path(NAME);
    let other = parked.join(name.strip_prefix(live.lib()).unwrap());
    assert_eq!(check_save(&other, b"2"), second);
    assert_eq!(fs::read(&marker).unwrap(), b"before boot");
    assert_eq!(fs::read(parked.join("which_copy")).unwrap(), b"second turn");
    assert_eq!(fs::read(first.join("which_copy")).unwrap(), b"before boot");
    // A previous pair of paths is not proof of the previous game.
    // Replace the parked directory by a complete but unrelated copy.
    let away = kept.join("away");
    fs::rename(&parked, &away).unwrap();
    machine::install::timeline::clone_tree(&live.lib(), &parked).unwrap();
    assert!(server.undo().is_err());
    assert_eq!(server.clock(), then);
    assert_eq!(saved(&live, b"1"), before);
    fs::rename(&parked, kept.join("other")).unwrap();
    fs::rename(&away, &parked).unwrap();
    assert_eq!(check_save(&other, b"2"), second);
    assert_eq!(turns.get(), 5);
    output.borrow_mut().clear();
    lines
        .borrow_mut()
        .extend(["alias mark 3", "alias", "save", "alias mark 4", "alias"]);
    for beat in 1..=8 {
        server.pulse(
            UnixTime(then.0 + (beat - 1) / 4),
            sample(UnixTime(then.0 + beat / 4)),
        );
    }
    assert_eq!(turns.get(), 10);
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 3"));
    // The branch has a later unsaved change. Parking or replaying it
    // must not introduce a logout that would persist that change.
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 4"));
    let third = saved(&live, b"3");
    let abandoned = server.keep().unwrap();
    let extra = (abandoned.cut().bytes() - at.cut().bytes()) as usize;
    assert_eq!(server.bytes_left(), available(remaining - extra));
    let listing = order(&mut server, &mut pair, Request::List).unwrap();
    assert!(listing.contains("undo last rewind"));
    let undo = Request::Change(To::Undo);
    assert_eq!(
        order(&mut server, &mut pair, undo).unwrap(),
        "undone: the game is where it was before the rewind"
    );
    assert!(
        output
            .borrow()
            .ends_with(b"\r\n*** The rewind is undone. Time goes on where it was. ***\r\n")
    );
    assert!(newcomer.borrow().is_empty());
    assert_eq!(server.clock(), later);
    assert_eq!(saved(&live, b"2"), second);
    assert_eq!(check_save(&other, b"3"), third);
    assert_eq!(server.bytes_left(), available(remaining - extra));
    assert_eq!(fs::read(&marker).unwrap(), b"second turn");

    let (copy, options) = game();
    assert!(server.rewind(&abandoned).is_err());
    assert!(server.rewind(&at).is_err());
    output.borrow_mut().clear();
    lines.borrow_mut().push_back("alias");
    server.pulse(later, sample(later));
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 2"));

    // A real disconnect must reach the game parked on the other side,
    // even though its representation of the player predates the loss.
    delivered.extend_from_slice(&output.borrow());
    let acted = turns.get();
    dropped.set(true);
    server.pulse(later, sample(later));
    assert!(!dropped.get());
    output.borrow_mut().clear();
    lines.borrow_mut().push_back("alias");
    let other = server.undo().unwrap().unwrap();
    changed(other);
    assert_eq!(saved(&live, b"3"), third);
    let back_then = server.clock();
    server.pulse(back_then, sample(back_then));
    assert!(output.borrow().is_empty());
    assert_eq!(turns.get(), acted);
    assert_eq!(lines.borrow().front(), Some(&"alias"));
    let back = server.undo().unwrap().unwrap();
    changed(back);
    assert_eq!(server.clock(), later);

    // Giving up a label never spends the undo. Giving up that last
    // branch releases exactly its extra blocks, while its files stay.
    let latest = server.keep().unwrap();
    let both = server.bytes_left().unwrap();
    order(&mut server, &mut pair, Request::Shed).unwrap();
    assert_eq!(server.bytes_left(), Ok(both));
    assert!(server.rewind(&latest).is_err());
    assert!(server.discard_oldest());
    assert!(!server.discard_oldest());
    assert_eq!(
        server.bytes_left(),
        available(limit - latest.cut().bytes() as usize)
    );
    assert!(server.undo().unwrap().is_none());
    assert!(parked.is_dir());
    // The same instant can be labelled again. The old label stays invalid.
    assert_eq!(server.keep().unwrap().cut(), latest.cut());
    assert!(server.rewind(&latest).is_err());
    assert!(server.discard_oldest());

    let old = server.keep().unwrap();
    let after_an_hour = UnixTime(later.0 + 3601);
    server.pulse(later, sample(after_an_hour));
    let last = server.keep().unwrap();
    let pending = saved(&live, b"2");
    assert!(server.rewind(&old).is_err());
    let (how, recording) = server.finish(server::host::Closing::Request);
    assert_eq!(how, End::Stops);
    let after = saved(&live, b"2");
    io::copy(
        &mut recording.unwrap(),
        &mut server::files::new_recording(&path).unwrap(),
    )
    .unwrap();
    assert!(server::files::new_recording(&path).is_err());

    let bytes = fs::read(&path).unwrap();
    if archived {
        // The first game, the new branch, then three undos. In particular
        // replay the discarded branch to its last real turn, without
        // shutdown saving the still connected player.
        assert_eq!(fs::read(live.root.join("5.rec")).unwrap(), bytes);
        assert!(!live.root.join("6.rec").exists());
        let (stopped, initial) = game();
        let other = server::files::recording(&live.root.join("2.rec")).unwrap();
        let mut branch = Playback::start(other, &initial).unwrap();
        branch.to(at.cut()).unwrap();
        assert_eq!(saved(&stopped, b"1"), before);
        assert!(branch.before(std::num::NonZeroU64::MAX).is_err());
        assert_eq!(branch.cut(), Ok(abandoned.cut()));
        assert_eq!(branch.finish().unwrap(), Finish::Parked(abandoned.cut()));
        assert_eq!(saved(&stopped, b"3"), third);
        stopped.delete();
    }
    let index = machine::recording::host::Index::read(&bytes).unwrap();
    assert_eq!(index.complete, bytes.len());
    assert_eq!(index.connections, 2);
    assert_eq!(index.clock.len(), latest.cut().pulses() as usize + 2);
    assert_eq!(
        index.clock[at.cut().pulses() as usize],
        (then.0 - now.0) as u64 * 1_000_000
    );
    let short = machine::recording::host::Index::read(&bytes[..bytes.len() - 1]).unwrap();
    assert!(short.complete < bytes.len() - 1);
    let view = Rc::new(RefCell::new(Vec::new()));

    let plan = Replay {
        lib: copy.lib(),
        session: path.clone(),
        before: std::num::NonZeroU64::new(at.cut().pulses() + 1),
        showing: true,
    };
    let variables = plan.variables();
    let setting = |key: &str| {
        variables
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, v)| v.clone())
    };
    assert_eq!(Task::read(setting), Ok(Task::PlayBack(plan.clone())));
    assert!(
        Task::read(|key| match key {
            "TW_TIMELINE" => Some(selected.instruction()),
            _ => setting(key),
        })
        .is_err()
    );
    assert!(
        Task::read(|key| if key == "TW_REPLAY_FILES" {
            None
        } else {
            setting(key)
        })
        .is_err()
    );
    let mut replay = Playback::watch(
        server::files::recording(&plan.session).unwrap(),
        &options,
        Viewer(Rc::clone(&view)),
    )
    .unwrap();
    replay.before(plan.before.unwrap()).unwrap();
    assert_eq!(replay.cut(), Ok(at.cut()));
    replay.to(at.cut()).unwrap();
    assert_eq!(saved(&copy, b"1"), before);
    // Asking for too much cannot close the game or run its shutdown saves.
    assert!(replay.before(std::num::NonZeroU64::MAX).is_err());
    assert_eq!(replay.cut(), Ok(last.cut()));
    assert_eq!(saved(&copy, b"2"), pending);
    assert_eq!(replay.finish().unwrap(), Finish::Ended(End::Stops));
    assert_eq!(watched(&view.borrow(), &index.clock), [delivered, welcome]);
    assert_eq!(saved(&copy, b"2"), after);
    assert_eq!(saved(&live, b"2"), after);
    // Discarding a branch never deletes a former present.
    assert!(parked.is_dir());
    copy.delete();
    live.delete();
}
