//! The player of `spec/counts.spock`, their save, and how many items there are of a kind, in the C++
//! server or in `game`.
//!
//! What there is and what counts is asked of the server after each step. What the save has is read with
//! [`Save::decode`], and only whether the server wrote it since the last start is known here alone.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::{fs, io};

use game::last_corpse::Apart;
use game::mail::{Done, Letters};
use game::player::away;
use game::player::{self, ToWrite};
use game::random::Random;
use game::save::{FileName, Installed, Writable};
use game::world::live::{CharacterId, ItemId, Place as Where, Things as WithThings, World};
use game::world::number::{ItemNumber, RoomNumber, ZoneNumber};
use game::world::template::{Action, Command, Definitions};
use game::zones::{Event, Zones, reset};
use machine::install::Place;
use serde_json::{Value, json};

use crate::arrivals::arrival;
use crate::disk::Folder;
use crate::places::Lowest;
use crate::playable::{item, plain_character};
use crate::save::Save;
use crate::saved::Server;
use crate::server;
use crate::world::{parts, shipped_items};

pub const NAME: &str = "propcounts";
/// The only one there is on the Rust side.
const ROOM: RoomNumber = RoomNumber(3001);
const NOW: i32 = 1_900_000_000;

/// The kinds of the model: their numbers in the world, and whether a save keeps them.
const KINDS: [(&str, i32, bool); 3] = [
    ("sword", 3021, true),
    ("ring", 3020, true),
    ("key", KEY, false),
];
/// `LIMIT` in the model.
const LIMIT: i32 = 1;

const KEY: i32 = 80;

/// These two weapons stay up to their limit. A key stays only below it.
/// The fixture allows one of each, as in the model.
fn most(kind: i32) -> i32 {
    LIMIT + i32::from(kind == KEY)
}

fn number_of(kind: &str) -> (i32, bool) {
    let found = KINDS.iter().find(|(name, _, _)| *name == kind);
    let (_, number, kept) = found.unwrap_or_else(|| panic!("no such kind: {kind}"));
    (*number, *kept)
}

/// How many there are of a kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Number {
    /// As the server believes.
    believed: i32,
    others: i32,
    live: i32,
    /// Whether it counts what comes and goes.
    counting: bool,
}

/// What each server can do.
trait Side {
    /// What it has fits together, as far as it can tell.
    fn fits(&self) {}

    fn number(&mut self, kind: i32) -> Number;
    fn zone(&mut self, kind: i32) -> bool;
    fn end(&mut self, kind: i32);
    fn pick_up(&mut self, kind: i32);
    fn put_down(&mut self, kind: i32);
    fn save(&mut self);
    fn quit(&mut self);
    /// They leave the world, and their file is as it was.
    fn quit_unsaved(&mut self);
    /// Whether they are in the world now.
    fn enter(&mut self, pays: bool) -> bool;
    fn destroy(&mut self);
    fn delete(&mut self);
    fn chpwd(&mut self);
    fn gift(&mut self, kind: i32, kept: bool);
    fn restart(&mut self);
}

// ---- The C++ server ----

struct Cpp {
    server: Server,
    short: bool,
}

impl Cpp {
    fn asks(&mut self, request: &str, answer: &str) {
        let said = self.server.ask(request).unwrap();
        assert_eq!(said[0], answer, "{request}");
    }

    fn does(&mut self, request: &str) {
        self.asks(request, "done");
    }
}

impl Side for Cpp {
    fn number(&mut self, kind: i32) -> Number {
        let answer = self.server.ask(&format!("counts {kind}")).unwrap();
        let numbers = answer[0].strip_prefix("counts\t").unwrap();
        let mut numbers = numbers.split(' ').map(|n| n.parse().unwrap());
        let mut next = || numbers.next().unwrap();
        Number {
            believed: next(),
            others: next(),
            live: next(),
            counting: next() != 0,
        }
    }

    fn zone(&mut self, kind: i32) -> bool {
        let limit = most(kind) - i32::from(self.short);
        let reply = self.server.ask(&format!("zone {kind} {limit}")).unwrap();
        match reply[0].as_str() {
            "made" => true,
            "full" => false,
            other => panic!("a reset said {other:?}"),
        }
    }

    fn end(&mut self, kind: i32) {
        self.does(&format!("end {kind}"));
    }

    fn pick_up(&mut self, kind: i32) {
        self.does(&format!("take {kind}"));
    }

    fn put_down(&mut self, kind: i32) {
        self.does(&format!("drop {kind}"));
    }

    fn save(&mut self) {
        self.asks(&format!("save {ROOM} {NOW}"), "saved");
    }

    fn quit(&mut self) {
        self.asks(&format!("leave {ROOM} {NOW}"), "left");
    }

    fn enter(&mut self, pays: bool) -> bool {
        let how = if pays { "rich" } else { "poor" };
        let answer = self.server.ask(&format!("login {NAME} {how}")).unwrap();
        answer[0] == "read"
    }

    fn quit_unsaved(&mut self) {
        self.does("vanish");
    }

    fn destroy(&mut self) {
        self.does("destroy");
    }

    fn delete(&mut self) {
        self.does(&format!("delete {NAME}"));
    }

    fn chpwd(&mut self) {
        self.does(&format!("chpwd {NAME} secret"));
    }

    fn gift(&mut self, kind: i32, _: bool) {
        self.does(&format!("gift {NAME} {kind}"));
    }

    fn restart(&mut self) {
        self.does("restart");
    }
}

// ---- The Rust one ----

fn theirs() -> FileName {
    FileName::of(NAME.as_bytes()).unwrap()
}

impl Folder {
    fn place(&mut self) -> Place {
        self.save(&theirs())
    }
}

/// Nobody has sent them anything.
impl Letters for Folder {
    fn read(&mut self, _: &FileName) -> io::Result<Option<Vec<u8>>> {
        Ok(None)
    }

    fn disk(&mut self, to: &FileName, _: Apart) -> Place {
        unreachable!("a letter for {to:?}")
    }

    fn delete(&mut self, _: Done) -> io::Result<()> {
        Ok(())
    }
}

/// The floor objects have their ordinary properties. As in the C++ driver,
/// the percentile roll for the reset is always one.
struct ForZone;

impl Random for ForZone {
    fn number(&mut self, from: i32, _: i32) -> i32 {
        from
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        if (from, to) == (1, 1000) { to } else { from }
    }
}

/// A sleeping zone for each command. A reset touches only the one requested.
fn with_commands(short: bool) -> Definitions {
    let mut lib = shipped_items(&[ROOM]);
    let template = lib.zones.last().unwrap().clone();
    for (_, kind, _) in KINDS {
        let mut zone = template.clone();
        zone.can_swap = true;
        zone.commands.push(Command {
            only_after: 0,
            action: Action::Item {
                item: ItemNumber(kind),
                limit: most(kind) - i32::from(short),
                room: ROOM,
            },
        });
        lib.zones.push(zone);
    }
    lib
}

struct Rust {
    files: Folder,
    zones: Zones,
    /// As it is after a start.
    fresh: Definitions,
    world: World,
    who: Option<CharacterId>,
    /// With a mistake that spock must notice: nobody says that a save is deleted.
    forgets: bool,
}

impl Rust {
    fn who(&self) -> CharacterId {
        self.who.expect("somebody plays")
    }

    /// Where things lie about.
    fn floor(&self) -> Where {
        let room = self.world.find_room(ROOM);
        Where::Room(room.expect("the only room"))
    }

    fn one(&self, kind: i32, place: Where) -> ItemId {
        let mut there = self.world.items_in(place);
        let found = there.find(|id| self.world.item(*id).unwrap().number() == ItemNumber(kind));
        found.expect("whoever asks knows what is there")
    }

    fn read(&mut self) -> Option<Writable> {
        let file = fs::read(self.files.place().name).unwrap();
        let reading = game::save::read(&file).ok()?;
        Some(reading.exact().expect("nothing to mend"))
    }

    fn installs(&mut self, save: ToWrite) -> Installed {
        save.install(&mut self.world, &mut self.files).unwrap()
    }

    /// For somebody who stays where they are.
    fn write(&mut self, save: ToWrite) {
        let _ = self.installs(save);
    }
}

impl Side for Rust {
    fn fits(&self) {
        assert_eq!(self.world.check(), Vec::<String>::new());
    }

    fn number(&mut self, kind: i32) -> Number {
        let kind = ItemNumber(kind);
        let of_it = |id: ItemId| self.world.item(id).unwrap().number() == kind;
        let owned = |place| self.world.items_in(place);
        let mut theirs = Vec::new();
        if let Some(who) = self.who {
            for item in owned(Where::Carried(who)) {
                theirs.extend(self.world.with_all_inside(item));
            }
        }
        let live = theirs.into_iter().filter(|id| of_it(*id)).count() as i32;
        let there = self.world.items().filter(|(id, _)| of_it(*id)).count() as i32;
        Number {
            believed: self.world.item_count(kind).unwrap().all(),
            others: there - live,
            live,
            counting: true, // there is nothing to turn it off
        }
    }

    fn zone(&mut self, kind: i32) -> bool {
        let offset = KINDS.iter().position(|&(_, n, _)| n == kind).unwrap();
        let index = self.world.zones().len() - KINDS.len() + offset;
        let zone = ZoneNumber(index.try_into().unwrap());
        let floor = self.floor();
        let there = |world: &World| world.items_in(floor).count();
        let before = there(&self.world);
        let mut draw = ForZone;
        let mut parts = parts(&mut self.world, &mut draw);
        let going = self.zones.reset(zone, &mut parts);
        let begins = reset::Event::Begins(zone, reset::Start::Later);
        assert_eq!(
            self.zones.advance(&going, &mut parts),
            Some(Event::Reset(begins))
        );
        assert_eq!(self.zones.advance(&going, &mut parts), None);
        let after = there(&self.world);
        assert!(after == before || after == before + 1);
        after > before
    }

    fn end(&mut self, kind: i32) {
        let one = self.one(kind, self.floor());
        self.world.remove_item(one).unwrap();
    }

    fn pick_up(&mut self, kind: i32) {
        let (one, who) = (self.one(kind, self.floor()), self.who());
        self.world.put(one, Where::Carried(who)).unwrap();
    }

    fn put_down(&mut self, kind: i32) {
        let one = self.one(kind, Where::Carried(self.who()));
        self.world.put(one, self.floor()).unwrap();
    }

    fn save(&mut self) {
        let who = self.who();
        let saved = player::save(&mut self.world, who, ROOM.0 as i32, NOW.into()).unwrap();
        self.write(saved.save);
    }

    fn quit(&mut self) {
        let who = self.who.take().unwrap();
        let saved = player::save(&mut self.world, who, ROOM.0 as i32, NOW.into()).unwrap();
        let installed = self.installs(saved.save);
        let _ = self.world.extract_saved(who, installed).unwrap();
    }

    fn quit_unsaved(&mut self) {
        let who = self.who.take().unwrap();
        let _ = self.world.extract_unsaved(who, WithThings::Go).unwrap();
    }

    fn enter(&mut self, pays: bool) -> bool {
        let Some(mut save) = self.read() else {
            return false;
        };
        if !pays {
            let _sold = save.take_items();
        }
        let theirs = arrival(NAME.as_bytes());
        let entered = player::enter(&mut parts(&mut self.world, &mut Lowest), theirs, save);
        self.who = Some(entered.who);
        true
    }

    fn destroy(&mut self) {
        self.quit();
        self.delete();
    }

    fn delete(&mut self) {
        if self.forgets {
            fs::remove_file(self.files.place().name).unwrap();
        } else {
            away::delete(&mut self.world, &theirs(), &mut self.files).unwrap();
        }
    }

    fn chpwd(&mut self) {
        let save = self.read().unwrap();
        let save = away::write(&self.world, save).unwrap();
        self.write(save);
    }

    fn gift(&mut self, kind: i32, kept: bool) {
        self.end(kind);
        if kept {
            // Nothing in the game does this yet.
            let file = fs::read(self.files.place().name).unwrap();
            let mut save = Save::decode(&file).unwrap();
            let mut gift = item(save.objects.len() as i16 + 1, -1);
            gift.vnum = kind as i16;
            save.objects.push(gift);
            fs::write(self.files.place().name, save.encode()).unwrap();
        }
        let save = self.read().unwrap();
        let save = away::write(&self.world, save).unwrap();
        self.write(save);
    }

    fn restart(&mut self) {
        self.world = World::new(self.fresh.clone());
        self.who = None;
        self.zones = Zones::new(&self.world);
        let going = self.zones.start();
        let mut draw = ForZone;
        let mut parts = parts(&mut self.world, &mut draw);
        while let Some(event) = self.zones.advance(&going, &mut parts) {
            assert!(matches!(
                event,
                Event::Reset(reset::Event::Begins(_, reset::Start::First))
            ));
        }
    }
}

// ---- The steps ----

pub struct Counts {
    files: server::World,
    side: Box<dyn Side>,
    /// What the save had when it could be read.
    saved: BTreeMap<&'static str, i32>,
    plays: bool,
    written: bool,
    believed: BTreeMap<&'static str, Number>,
}

/// Which server counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Cpp,
    Rust,
    /// The reset allows one fewer of each kind.
    Short,
    ShortCpp,
    /// The Rust one, with a mistake: see [`Rust::forgets`].
    Forgets,
}

impl Counts {
    /// `start` begins the C++ server (`drive/save.c`) in a folder.
    pub fn new(who: Who, start: impl FnOnce(&server::World) -> Server) -> Counts {
        let folder = server::World::new("counts");
        let side: Box<dyn Side> = if matches!(who, Who::Cpp | Who::ShortCpp) {
            let mut cpp = Cpp {
                server: start(&folder),
                short: who == Who::ShortCpp,
            };
            cpp.does("fresh");
            Box::new(cpp)
        } else {
            // Each look at the numbers goes through all that there is.
            let lib = with_commands(who == Who::Short);
            let world = World::new(lib.clone());
            Box::new(Rust {
                files: Folder(folder.lib()),
                zones: Zones::new(&world),
                world,
                fresh: lib,
                who: None,
                forgets: who == Who::Forgets,
            })
        };
        let mut new = Counts {
            files: folder,
            side,
            saved: BTreeMap::new(),
            plays: false,
            written: false,
            believed: BTreeMap::new(),
        };
        new.reset();
        new
    }

    fn file(&self) -> PathBuf {
        self.files.save_path(NAME)
    }

    /// A new server, and somebody who has nothing and a save of before.
    pub fn reset(&mut self) {
        self.side.restart();
        (self.plays, self.written) = (false, false);
        self.create();
        self.looks();
    }

    fn create(&mut self) {
        fs::write(self.file(), plain_character(NAME).encode()).unwrap();
    }

    pub fn stop(self) {
        drop(self.side);
        self.files.delete();
    }

    fn reading(&self) -> Option<Save> {
        Save::decode(&fs::read(self.file()).ok()?).ok()
    }

    fn looks(&mut self) {
        self.side.fits();
        for (name, kind, _) in KINDS {
            self.believed.insert(name, self.side.number(kind));
        }
        if !self.file().exists() {
            self.saved = KINDS.map(|(name, _, _)| (name, 0)).into();
        } else if let Some(save) = self.reading() {
            let of = |kind| {
                save.objects
                    .iter()
                    .filter(move |o| i32::from(o.vnum) == kind)
            };
            self.saved = KINDS
                .map(|(name, kind, _)| (name, of(kind).count() as i32))
                .into();
        }
    }

    /// `State` in the model.
    pub fn state(&self) -> Value {
        let known = self.file().exists();
        let each = |value: fn(&Number) -> i32| {
            let all = self.believed.iter().map(|(kind, n)| (*kind, value(n)));
            all.collect::<BTreeMap<_, _>>()
        };
        json!({
            "known": known,
            "readable": !known || self.reading().is_some(),
            "written": self.written,
            "plays": self.plays,
            "others": each(|n| n.others),
            "live": each(|n| n.live),
            "saved": self.saved,
            "number": each(|n| n.believed),
            "counting": self.believed.values().all(|n| n.counting),
        })
    }

    /// What the server believes, and what there is, of each kind, if that is not the same.
    pub fn mistakes(&self) -> Vec<String> {
        let wrong = self.believed.iter().filter_map(|(kind, n)| {
            let away = self.written && !self.plays;
            let saved = if away { self.saved[kind] } else { 0 };
            let there_are = n.others + n.live + saved;
            let right = n.counting && n.believed == there_are;
            let stopped = if n.counting {
                ""
            } else {
                ", and counts no more"
            };
            (!right).then(|| {
                format!(
                    "{kind}: believes in {}, there are {there_are}{stopped}",
                    n.believed
                )
            })
        });
        wrong.collect()
    }

    /// A step of the model. False, and nothing has happened, if it cannot be done.
    pub fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let known = self.file().exists();
        let readable = self.reading().is_some();
        let away = !self.plays && known;
        let has = args.first().map(|kind| self.believed[*kind]);
        let (kind, kept) = args.first().map_or((0, false), |kind| number_of(kind));
        if action == "zone" {
            // The server decides, even on a disabled step. A refused attempt
            // has to leave the counts and the things on the floor unchanged.
            let before = self.state();
            let took = self.side.zone(kind);
            self.looks();
            if !took {
                assert_eq!(self.state(), before);
            }
            return took;
        }
        let can = match action {
            "end" => has.unwrap().others > 0,
            "take" => self.plays && has.unwrap().others > 0,
            "drop" => self.plays && has.unwrap().live > 0,
            "gift" => away && readable && has.unwrap().others > 0,
            "save" | "quit" | "quit_unsaved" | "destroy" => self.plays,
            "enter" | "enter_poor" | "chpwd" | "damage" => away && readable,
            "turned_away" => away && !readable,
            "delete" => away,
            "create" => !known,
            "restart" => true,
            _ => panic!("no such step: {action} {args:?}"),
        };
        if !can {
            return false;
        }
        match action {
            "end" => self.side.end(kind),
            "take" => self.side.pick_up(kind),
            "drop" => self.side.put_down(kind),
            "gift" => self.side.gift(kind, kept),
            "save" => self.side.save(),
            "quit" => self.side.quit(),
            "quit_unsaved" => self.side.quit_unsaved(),
            "destroy" => self.side.destroy(),
            "enter" => assert!(self.side.enter(true)),
            "enter_poor" => {
                assert!(self.side.enter(false));
                self.side.save();
            }
            "turned_away" => assert!(!self.side.enter(true)),
            "chpwd" => self.side.chpwd(),
            "damage" => self.damage(),
            "delete" => self.side.delete(),
            "create" => self.create(),
            "restart" => self.side.restart(),
            _ => unreachable!(),
        }
        self.plays = match action {
            "enter" | "enter_poor" => true,
            "quit" | "quit_unsaved" | "destroy" | "restart" => false,
            _ => self.plays,
        };
        self.written = match action {
            "save" | "quit" | "quit_unsaved" | "enter_poor" | "gift" | "chpwd" | "create" => true,
            "destroy" | "delete" | "restart" => false,
            _ => self.written,
        };
        self.looks();
        true
    }

    /// The file ends in the middle of an item: it says that there is one more than it has. All of the
    /// others can be read, and so can the character and the aliases.
    fn damage(&mut self) {
        let save = self.reading().unwrap();
        let mut bytes = save.encode();
        // Where the parts begin is in the header: see `Save::encode`.
        let at = |bytes: &[u8], n| i32::from_le_bytes(bytes[n..n + 4].try_into().unwrap());
        let items = at(&bytes, 12) as usize;
        let more = save.objects.len() as i16 + 1;
        bytes[items..items + 2].copy_from_slice(&more.to_le_bytes());
        // The aliases go before the items, so that these end with the file.
        let aliases = at(&bytes, 16) as usize;
        let end = bytes.split_off(aliases);
        let items = bytes.split_off(items);
        let (aliases, items_at) = (bytes.len(), bytes.len() + end.len());
        bytes.extend(end);
        bytes.extend(items);
        bytes[12..16].copy_from_slice(&(items_at as i32).to_le_bytes());
        bytes[16..20].copy_from_slice(&(aliases as i32).to_le_bytes());
        fs::write(self.file(), bytes).unwrap();
    }
}
