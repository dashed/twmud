//! Two game instances, with clocks and clients in memory. Only the first
//! gets the commands. The second must reproduce its intermediate save
//! and finish the same turn from the recording alone.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::fs::{self, File};
use std::io;
use std::rc::Rc;

use conformance::playable::plain_character;
use conformance::save::Save;
use conformance::server::World;
use game::calendar::UnixTime;
use game::gods::shutdown::End;
use server::host::history::{Playback, branch::Turns};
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

struct Start(Option<Player>);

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
        Ok(self.0.take().map(|one| (one, b"192.0.2.1".to_vec())))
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
    let mut server = Turns::start(Start(Some(player)), options, now, limit).unwrap();
    let mut first = None;
    for beat in 1..=24 {
        server.pulse(UnixTime(now.0 + (beat - 1) / 4), UnixTime(now.0 + beat / 4));
        if first.is_none() && turns.get() == 2 {
            first = Some((server.keep().unwrap(), server.clock(), saved(&live, b"1")));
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
    let second = saved(&live, b"2");
    let later_cut = server.keep().unwrap().cut();
    let remaining = limit - later_cut.bytes() as usize;
    assert_eq!(server.bytes_left(), Ok(remaining));
    fs::write(&marker, b"second turn").unwrap();
    // Failure to obtain the exact first files leaves the present alone.
    let first = history.join("before");
    let missing = history.join("missing");
    fs::rename(&first, &missing).unwrap();
    assert!(server.rewind(&at).is_err());
    // A new directory that happens to have the original's name and
    // contents cannot acquire that directory's identity.
    machine::install::timeline::clone_tree(&missing, &first).unwrap();
    assert!(server.rewind(&at).is_err());
    fs::rename(&first, missing.with_file_name("other")).unwrap();
    fs::rename(&missing, &first).unwrap();
    assert!(server.undo().unwrap().is_none());
    assert_eq!(saved(&live, b"2"), second);

    assert_eq!(fs::read(&marker).unwrap(), b"second turn");
    let changed = server.rewind(&at).unwrap();
    changed.published.unwrap();
    changed.parked.unwrap();
    assert_eq!(server.clock(), then);
    assert_eq!(server.bytes_left(), Ok(remaining));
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
    lines.borrow_mut().extend(["alias mark 3", "alias", "save"]);
    for beat in 1..=8 {
        server.pulse(
            UnixTime(then.0 + (beat - 1) / 4),
            UnixTime(then.0 + beat / 4),
        );
    }
    assert_eq!(turns.get(), 8);
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 3"));
    let third = saved(&live, b"3");
    let abandoned = server.keep().unwrap();
    let extra = (abandoned.cut().bytes() - at.cut().bytes()) as usize;
    assert_eq!(server.bytes_left(), Ok(remaining - extra));
    let returned = server
        .undo()
        .unwrap()
        .expect("the second turn is still there");
    returned.published.unwrap();
    returned.parked.unwrap();
    assert_eq!(server.clock(), later);
    assert_eq!(saved(&live, b"2"), second);
    assert_eq!(check_save(&other, b"3"), third);
    assert_eq!(server.bytes_left(), Ok(remaining - extra));
    assert_eq!(fs::read(&marker).unwrap(), b"second turn");

    let (copy, options) = game();
    assert!(server.rewind(&abandoned).is_err());
    assert!(server.rewind(&at).is_err());
    output.borrow_mut().clear();
    lines.borrow_mut().push_back("alias");
    server.pulse(later, later);
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 2"));

    // A real disconnect must reach the game parked on the other side,
    // even though its representation of the player predates the loss.
    let acted = turns.get();
    dropped.set(true);
    server.pulse(later, later);
    assert!(!dropped.get());
    output.borrow_mut().clear();
    lines.borrow_mut().push_back("alias");
    let other = server.undo().unwrap().unwrap();
    other.published.unwrap();
    other.parked.unwrap();
    assert_eq!(saved(&live, b"3"), third);
    let back_then = server.clock();
    server.pulse(back_then, back_then);
    assert!(output.borrow().is_empty());
    assert_eq!(turns.get(), acted);
    assert_eq!(lines.borrow().front(), Some(&"alias"));
    let back = server.undo().unwrap().unwrap();
    back.published.unwrap();
    back.parked.unwrap();
    assert_eq!(server.clock(), later);

    // Giving up a label never spends the undo. Giving up that last
    // branch releases exactly its extra blocks, while its files stay.
    let latest = server.keep().unwrap();
    let both = server.bytes_left().unwrap();
    assert!(server.discard_oldest());
    assert_eq!(server.bytes_left(), Ok(both));
    assert!(server.rewind(&latest).is_err());
    assert!(server.discard_oldest());
    assert!(!server.discard_oldest());
    assert_eq!(
        server.bytes_left(),
        Ok(limit - latest.cut().bytes() as usize)
    );
    assert!(server.undo().unwrap().is_none());
    assert!(parked.is_dir());
    // The same instant can be labelled again. The old label stays invalid.
    assert_eq!(server.keep().unwrap().cut(), latest.cut());
    assert!(server.rewind(&latest).is_err());
    assert!(server.discard_oldest());

    let old = server.keep().unwrap();
    let after_an_hour = UnixTime(later.0 + 3601);
    server.pulse(later, after_an_hour);
    let last = server.keep().unwrap();
    let pending = saved(&live, b"2");
    assert!(server.rewind(&old).is_err());
    let (how, recording) = server.finish(server::host::Closing::Request);
    assert_eq!(how, End::Stops);
    let after = saved(&live, b"2");
    io::copy(&mut recording.unwrap(), &mut File::create(&path).unwrap()).unwrap();

    let mut replay = Playback::start(File::open(&path).unwrap(), &options).unwrap();
    replay.to(at.cut()).unwrap();
    assert_eq!(saved(&copy, b"1"), before);
    // Asking for too much cannot close the game or run its shutdown saves.
    assert!(replay.before(std::num::NonZeroU64::MAX).is_err());
    assert_eq!(replay.cut(), Ok(last.cut()));
    assert_eq!(saved(&copy, b"2"), pending);
    assert_eq!(replay.finish().unwrap(), End::Stops);
    assert_eq!(saved(&copy, b"2"), after);
    assert_eq!(saved(&live, b"2"), after);
    // Discarding a branch never deletes a former present.
    assert!(parked.is_dir());
    copy.delete();
    live.delete();
}
