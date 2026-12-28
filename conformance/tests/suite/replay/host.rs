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
use server::host::history::{Playback, record};
use server::host::{Host, Line, NameReply, Read, who::Pass};
use server::options::Options;
use server::server::Server;

const NAME: &str = "prophost";

struct Player {
    lines: VecDeque<&'static str>,
    turns: Rc<Cell<usize>>,
    output: Rc<RefCell<Vec<u8>>>,
    blocked: bool,
}

impl Line for Player {
    fn acted(&mut self) {
        self.turns.set(self.turns.get() + 1);
    }

    fn read(&mut self, most: usize) -> Read {
        let Some(line) = self.lines.pop_front() else {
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
    let bytes = fs::read(world.save_path(NAME)).unwrap();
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
    let turns = Rc::new(Cell::new(0));
    let output = Rc::new(RefCell::new(Vec::new()));
    let player = Player {
        lines: [
            NAME,
            "",
            "1",
            "alias mark 1",
            "save",
            "alias mark 2",
            "alias",
            "save",
        ]
        .into(),
        turns: Rc::clone(&turns),
        output: Rc::clone(&output),
        blocked: true,
    };
    let (host, recording) = record(Start(Some(player)), File::create(&path).unwrap()).unwrap();
    let mut server = Server::begin(host, &options, now).unwrap();
    let mut first = None;
    for beat in 1..=24 {
        server.before_wait(UnixTime(now.0 + (beat - 1) / 4));
        server.pulse(UnixTime(now.0 + beat / 4));
        if first.is_none() && turns.get() == 2 {
            first = Some((recording.cut().unwrap(), saved(&live, b"1")));
        }
    }
    let (at, before) = first.expect("the first save was reached");
    let saved_once = Save::decode(&before).unwrap();
    assert!(i64::from(saved_once.birth) < now.0);
    assert!(i64::from(saved_once.logon) >= now.0);
    assert_eq!(saved_once.birth, hero.birth);
    assert_eq!(turns.get(), 5);
    assert!(String::from_utf8_lossy(&output.borrow()).contains("mark: 2"));
    let last = recording.cut().unwrap();
    let pending = saved(&live, b"2");
    assert_eq!(server.ends(server::host::Closing::Request), End::Stops);
    recording.finished().unwrap();
    let after = saved(&live, b"2");
    drop(server);
    drop(recording);

    let (copy, options) = game();
    let mut replay = Playback::start(File::open(&path).unwrap(), &options).unwrap();
    replay.to(at).unwrap();
    assert_eq!(saved(&copy, b"1"), before);
    // Asking for too much cannot close the game or run its shutdown saves.
    assert!(replay.before(std::num::NonZeroU64::MAX).is_err());
    assert_eq!(replay.cut(), Ok(last));
    assert_eq!(saved(&copy, b"2"), pending);
    assert_eq!(replay.finish().unwrap(), End::Stops);
    assert_eq!(saved(&copy, b"2"), after);
    assert_eq!(saved(&live, b"2"), after);
    copy.delete();
    live.delete();
}
