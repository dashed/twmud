//! Somebody who walks through an exit, in the C++ server (`drive/movement.c`) and in
//! `game::movement`: a small land that a test makes, all that happens there, and what is so then.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use game::attacking::retreat;
use game::calendar::weather::{Report, Sky};
use game::calendar::{Month, Sunlight};
use game::channels::log::LogLine;
use game::commands::Group;
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Lasts};
use game::effects::numbers::Numbers;
use game::fight;
use game::map::mazes;
use game::movement::{Arrives, Scene, run, walk};
use game::random::{Chances, Random};
use game::sight::{View, can_see, can_see_item, can_see_room};
use game::skills::{Known, Skill, User, UserScene};
use game::spells::target::{Aim, Around, Target, Where};
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::{Coded, ItemKind};
use game::world::flags::{AffectFlags, DoorFlags, ItemFlags, MonsterFlags, PlayerFlags, RoomFlags};
use game::world::live::player::Player;
use game::world::live::trail::{Quarry, Range, Ways};
use game::world::live::{
    About, CannotLeave, Causes, CharacterId, Conditions, Energy, Feelings, ItemId, Life, Light,
    Money, Newcomer, OwnFlags, Place, RoomId, Slot, Things, Traits, Unbound, World,
};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::Exit;
use game::world::text::Text;
use game::zones::Sweeps;
use rules::position::Position;
use serde_json::Value;

use crate::arrivals::login;
use crate::land::{choose, levels};
use crate::places::{Lowest, bind, blank, give, seat};
use crate::random::Prepared;
use crate::shapes::one_with_record_in;
use crate::shops::Goods;
use crate::typed::{somebody, types};
use crate::waits::Waits;
use crate::world::{NOW, room_number, with_zones_asleep};
use crate::zones::EmptyZones;

/// The flags of structs.h that matter here, each with its name there.
pub mod flag {
    pub const DARK: i64 = 1;
    pub const DEATH: i64 = 1 << 1;
    pub const INDOORS: i64 = 1 << 3;
    pub const TUNNEL: i64 = 1 << 8;
    pub const IMMORT_RM: i64 = 1 << 12;
    pub const GOD_RM: i64 = 1 << 13;
    pub const NO_SNEAK: i64 = 1 << 16;
    pub const BRUJAH_RM: i64 = 1 << 18;
    pub const ROOM: [i64; 8] = [
        DARK, DEATH, INDOORS, TUNNEL, IMMORT_RM, GOD_RM, NO_SNEAK, BRUJAH_RM,
    ];

    pub const EX_ISDOOR: i64 = 1;
    pub const EX_CLOSED: i64 = 2;
    pub const EX_SECRET: i64 = 8;

    pub const ACT_ISNPC: i64 = 1 << 3;
    pub const ACT_STAY_ZONE: i64 = 1 << 6;
    pub const ACT_IMMORTAL: i64 = 1 << 11;
    pub const ACT_ROAM: i64 = 1 << 12;
    pub const ACT_POLYSELF: i64 = 1 << 14;
    pub const ACT_LIQUID: i64 = 1 << 19;
    pub const ACT_SHIFTER: i64 = 1 << 20;
    pub const ACT_HUGE: i64 = 1 << 22;
    pub const BODY: [i64; 7] = [
        ACT_ISNPC,
        ACT_STAY_ZONE,
        ACT_IMMORTAL,
        ACT_ROAM,
        ACT_POLYSELF,
        ACT_LIQUID,
        ACT_HUGE,
    ];

    pub const PLR_STEALTH: i64 = 1 << 6;
    pub const PLR_MASK: i64 = 1 << 13;
    pub const PLR_BRUJAH: i64 = 1 << 27;
    pub use crate::telling::PLR_COLOR;

    pub const PLAYER: [i64; 3] = [PLR_STEALTH, PLR_MASK, PLR_BRUJAH];

    pub const AFF_BLIND: i64 = 1;
    pub const AFF_INVISIBLE: i64 = 1 << 1;
    pub const AFF_DETECT_INVISIBLE: i64 = 1 << 3;
    pub const AFF_BERSERK: i64 = 1 << 9;
    pub const AFF_FLYING: i64 = 1 << 11;
    pub const AFF_PARALYSIS: i64 = 1 << 14;
    pub const AFF_INFRAVISION: i64 = 1 << 15;
    pub const AFF_WATERBREATH: i64 = 1 << 16;
    pub const AFF_SNEAK: i64 = 1 << 19;
    pub const AFF_HIDE: i64 = 1 << 20;
    pub const AFF_CHARM: i64 = 1 << 22;
    pub const AFF_TRUE_SIGHT: i64 = 1 << 25;
    pub const AFF_CONTINUAL_DARK: i64 = 1 << 28;
    pub const AFF_GREAT_SIGHT: i64 = 1 << 30;
    pub const AFF_CONTINUAL_LIGHT: i64 = 1 << 31;
    /// All but the last two, which end each other when they meet.
    pub const AFFECTED: [i64; 12] = [
        AFF_BLIND,
        AFF_INVISIBLE,
        AFF_DETECT_INVISIBLE,
        AFF_FLYING,
        AFF_PARALYSIS,
        AFF_INFRAVISION,
        AFF_WATERBREATH,
        AFF_SNEAK,
        AFF_HIDE,
        AFF_CHARM,
        AFF_TRUE_SIGHT,
        AFF_GREAT_SIGHT,
    ];

    pub const CLASS_THIEF: i64 = 8;
    pub const CLASS_PALADIN: i64 = 16;
    pub const CLASS_PSI: i64 = 64;
}
use flag::*;

/// Rooms and characters count from 0. The world's numbers of rooms are others.
#[derive(Clone, Debug, Default)]
pub struct Land {
    pub rooms: Vec<Room>,
    /// Each comes into its room after those before it.
    pub characters: Vec<Character>,
    /// Who follows whom, and who rides whom, in the order in which they began.
    pub follow: Vec<(usize, usize)>,
    pub mount: Vec<(usize, usize)>,
    /// Who strikes at whom, in the order in which they began, and who of them holds the other one, who
    /// strikes back. Whoever fights is up.
    pub fights: Vec<(usize, usize)>,
    pub holds: Vec<usize>,
    /// What a program or a trap does after so many events.
    pub then: Vec<(usize, Then)>,
    /// The zones that were swept, each once. One does not sleep if a mortal player is there.
    pub swept: Vec<i64>,
    pub things: Vec<Thing>,
    /// Mazes are looked for, as the server does when it starts.
    pub mazes: bool,
    /// What a map can learn of the sky on this walk.
    pub weather: Option<Report>,
}

/// An item that opens and closes, or a key.
#[derive(Clone, Debug)]
pub struct Thing {
    pub is: ThingIs,
    /// The number of its kind, or -1.
    pub number: i64,
    pub kind: ItemKind,
    /// `CONT_*`
    pub flags: i64,
    pub key: i64,
    pub names: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThingIs {
    CarriedBy(usize),
    HeldBy(usize),
    OnTheFloor(usize),
}

#[derive(Clone, Copy, Debug)]
pub enum Then {
    Go(usize, usize),
    Gone(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub flags: i64,
    pub sector: usize,
    pub zone: i64,
    /// `moblim`
    pub limit: usize,
    pub night: bool,
    /// Rooms with the same one have the same name.
    pub name: usize,
    pub exits: [Option<Way>; 6],
}

#[derive(Clone, Debug)]
pub struct Way {
    pub to: Leads,
    pub flags: i64,
    /// Of the lock, or -1.
    pub key: i64,
    pub keyword: Option<String>,
}

impl Way {
    /// Nothing is in it.
    pub fn new(to: Leads) -> Way {
        Way {
            to,
            flags: 0,
            key: -1,
            keyword: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leads {
    To(usize),
    /// `NOWHERE`
    Nowhere,
    /// To the number of a room that is not there.
    Astray,
}

/// The words of flags are the server's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Character {
    pub room: usize,
    pub body: i64,
    pub flags: i64,
    pub affected: i64,
    pub trust: i64,
    pub sees_everybody: bool,
    pub invisible: i64,
    pub sees: i64,
    pub classes: i64,
    pub level: i64,
    pub position: i64,
    pub moves: i64,
    pub drunk: i64,
    pub attackers: i64,
    /// Monsters of the same kind have the same initial flags, level and position, as the file of
    /// their kind says: [`Land::kinds`].
    pub kind: i64,
    /// The keywords.
    pub name: usize,
    pub hunting: bool,
    pub connected: bool,
    /// How well they can retreat, in percent.
    pub retreats: i64,
    pub webbed: bool,
    pub shielded: bool,
    pub camouflaged: bool,
    pub chameleon: bool,
    pub has_boat: bool,
    pub has_lift: bool,
    /// They wear one that gives them this, of `AFF_*`; or 0.
    pub ring: i64,
    pub fate: Fate,
}

/// The numbers of these in spells.h.
const WEB: i16 = 106;
const SHIELD: i16 = 143;
const CAMOUFLAGE: i16 = 80;
const CHAMELEON: i16 = 166;

/// What other parts of the game answer about somebody.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fate {
    pub special: bool,
    pub trap: bool,
    pub saves: bool,
    /// Whether they stay on their mount whatever is drawn, or fall off whatever is drawn.
    pub rides: bool,
    /// From 0 to 3.
    pub stumbles: usize,
}

/// What happened, in its order. `do_look` and the like are told by the name that the driver has for
/// them.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Another part of the game does something for somebody, or is asked about them.
    Part(String, usize, i64),
    /// Somebody reads this, colors and all.
    Tell(usize, String),
    /// A zone that was swept gets back what belongs there, and so many have come into it before. Those
    /// who are where they were do not count: in the C++ server, whoever walks has left already.
    Wake(i64, usize),
}

/// What is so in the end.
#[derive(Clone, Debug, PartialEq)]
pub struct After {
    pub people: Vec<Vec<usize>>,
    /// None are those who are gone.
    pub characters: Vec<Option<Now>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub leader: Option<usize>,
    pub mount: Option<usize>,
    pub rider: Option<usize>,
    pub fights: Option<usize>,
    pub position: i64,
    pub moves: i64,
    /// The current hit points and their limit before the addition for age.
    pub hit_points: [i64; 2],
    /// For so many pulses they do nothing by themselves.
    pub waits: i64,
    pub affected: i64,
    /// `web`, `shield` and `camouflage`.
    pub effects: Vec<String>,
    /// Room.Info.
    pub map: Value,
}

impl Character {
    /// A player who can walk some way.
    pub fn new(room: usize) -> Character {
        Character {
            room,
            position: Position::Standing as i64,
            moves: 100,
            kind: -1,
            connected: true,
            ..Character::default()
        }
    }

    /// Without what only a player has, if this is a monster. A shape has the classes of whoever is in
    /// it, and is no god.
    pub fn possible(self) -> Character {
        if self.body & ACT_ISNPC == 0 {
            return self;
        }
        Character {
            trust: 0,
            sees_everybody: false,
            classes: match self.body & flag::ACT_POLYSELF {
                0 => 0,
                _ => self.classes,
            },
            ..self
        }
    }

    /// `IS_PC` and not `IS_IMMORTAL`
    fn is_mortal_player(&self) -> bool {
        (self.body & ACT_ISNPC == 0 || self.body & ACT_POLYSELF != 0) && self.trust == 0
    }
}

impl Land {
    fn report(&self) -> Report {
        self.weather.unwrap_or(Report {
            sunlight: Sunlight::Dark,
            sky: Sky::Cloudless,
            month: Month::Breen,
            warm_wind: true,
        })
    }

    /// The zones that sleep.
    fn asleep(&self) -> impl Iterator<Item = usize> {
        let mortals = self.characters.iter().filter(|who| who.is_mortal_player());
        let awake: BTreeSet<_> = mortals.map(|who| self.rooms[who.room].zone).collect();
        let swept = self.swept.iter().filter(move |zone| !awake.contains(zone));
        swept.map(|zone| *zone as usize)
    }

    /// The kind of each character, from 1 on, or -1 for a player; and the files of all kinds.
    fn kinds(&self) -> (Vec<i64>, String) {
        let mut kinds = BTreeMap::new();
        let numbers = self.characters.iter().map(|who| {
            let Character {
                body,
                level,
                position,
                kind,
                ..
            } = who;
            if body & ACT_ISNPC == 0 {
                return -1;
            }
            // A player taking the shape leaves the kind of monster unchanged.
            let body = body & !ACT_POLYSELF;
            let next = kinds.len() as i64 + 1;
            *kinds.entry((kind, body, level, position)).or_insert(next)
        });
        let numbers = numbers.collect();
        let mut all: Vec<_> = kinds.into_iter().map(|(is, number)| (number, is)).collect();
        all.sort();
        // The driver starts each monster with 100 hit points. A one-sided die adds one.
        let files = all.into_iter().map(|(number, (_, body, level, position))| {
            format!(
                "#{number}\nbody~\na body~\nA body.\n~\n~\n{body} 0 0 S\n\
                 {level} 20 10 1d1+99 1d2+0\n10 50\n{position} 8 0\n"
            )
        });
        (numbers, files.collect())
    }

    /// What the driver is told to make.
    pub(crate) fn requests(&self) -> Vec<String> {
        let mut all = vec!["new".to_string()];
        for room in &self.rooms {
            let Room {
                flags,
                sector,
                zone,
                limit,
                night,
                name,
                ..
            } = room;
            let night = i32::from(*night);
            all.push(format!(
                "room {flags} {sector} {zone} {limit} {night} {name}"
            ));
        }
        for (n, room) in self.rooms.iter().enumerate() {
            for (direction, way) in room.exits.iter().enumerate() {
                let Some(way) = way else { continue };
                let to = match way.to {
                    Leads::To(room) => room as i64,
                    Leads::Nowhere => -1,
                    Leads::Astray => -2,
                };
                let keyword = way.keyword.as_deref().unwrap_or_default();
                let (flags, key) = (way.flags, way.key);
                all.push(format!("exit {n} {direction} {to} {flags} {key} {keyword}"));
            }
        }
        let (kinds, _) = self.kinds();
        for (n, who) in self.characters.iter().enumerate() {
            all.push(format!("character {}", who.room));
            let effects = [who.webbed, who.shielded, who.camouflaged, who.chameleon];
            let effects = (0..).zip(effects).filter(|(_, has)| *has);
            let mut be = |what: &str, value: i64| all.push(format!("be {n} {what} {value}"));
            be("body", who.body);
            be("flags", who.flags);
            be("affected", who.affected);
            be("trust", who.trust);
            be("all_seeing", who.sees_everybody.into());
            be("invisible", who.invisible);
            be("sees", who.sees);
            be("classes", who.classes);
            be("level", who.level);
            be("position", who.position);
            be("moves", who.moves);
            be("drunk", who.drunk);
            be("attackers", who.attackers);
            be("kind", kinds[n]);
            // The C++ driver has only the one body. Give each shape the distinct
            // real name of its player, as one_with_record_in does in Rust.
            let name = if kinds[n] != -1 && who.body & ACT_POLYSELF != 0 {
                -(n as i64) - 1
            } else {
                who.name as i64
            };
            be("name", name);
            be("hunting", who.hunting.into());
            be("connected", who.connected.into());
            be("retreating", who.retreats);
            effects.for_each(|(effect, _)| be("effect", effect));
            let carried = [(who.has_boat, 22), (who.has_lift, 26)];
            let carried = carried.into_iter().filter(|(has, _)| *has);
            carried.for_each(|(_, kind)| be("carries", kind));
            if who.ring != 0 {
                be("ring", who.ring);
            }
            be("special", who.fate.special.into());
            be("trap", who.fate.trap.into());
            be("saves", who.fate.saves.into());
            be("rides", who.fate.rides.into());
            be("stumbles", who.fate.stumbles as i64 + 1);
        }
        all.extend(
            self.follow
                .iter()
                .map(|(who, leader)| format!("follow {who} {leader}")),
        );
        all.extend(
            self.mount
                .iter()
                .map(|(who, mount)| format!("mount {who} {mount}")),
        );
        let fights = self.fights.iter();
        all.extend(fights.map(|(who, whom)| format!("fight {who} {whom}")));
        all.extend(self.holds.iter().map(|who| format!("hold {who}")));
        all.extend(self.things.iter().map(|thing| {
            let place = match thing.is {
                ThingIs::CarriedBy(who) => format!("carried {who}"),
                ThingIs::HeldBy(who) => format!("held {who}"),
                ThingIs::OnTheFloor(room) => format!("floor {room}"),
            };
            let Thing {
                number, flags, key, ..
            } = thing;
            let kind = Coded::from(thing.kind).number();
            format!(
                "thing {place} {number} {kind} {flags} {key} {}",
                thing.names
            )
        }));
        all.extend(self.asleep().map(|zone| format!("swept {zone}")));
        all.extend(self.then.iter().map(|(after, then)| match then {
            Then::Go(who, room) => format!("then {after} go {who} {room}"),
            Then::Gone(who) => format!("then {after} gone {who}"),
        }));
        all
    }
}

/// The C++ server's own functions.
pub struct Server {
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Server {
    /// `program` is `drive/movement.c`, built.
    pub fn new(program: &Path) -> Server {
        let mut process = Command::new(program)
            .env("ASAN_OPTIONS", "detect_leaks=0:alloc_dealloc_mismatch=0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Server {
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        }
    }

    /// `do_move`. An error says how the server ended.
    pub fn walk(&mut self, land: &Land, who: usize, way: usize) -> Result<Walked, String> {
        self.goes(land, format!("move {who} {}", way + 1))
    }

    /// `do_retreat`, behind which somebody types this. It draws this number, from 1 to 101.
    pub fn retreat(&mut self, land: &Land, who: usize, typed: Typed) -> Result<Walked, String> {
        let Typed { draws, behind } = typed;
        self.goes(land, format!("retreat {who} {draws}{behind}"))
    }

    /// `do_run`, behind which somebody types this.
    pub fn run(&mut self, land: &Land, who: usize, behind: &str) -> Result<Walked, String> {
        self.goes(land, format!("run {who}{behind}"))
    }

    fn goes(&mut self, land: &Land, request: String) -> Result<Walked, String> {
        let mut requests = land.requests();
        let report = land.report();
        requests.push(format!(
            "sky {} {} {}",
            crate::calendar::rust::sunlight(report.sunlight),
            crate::calendar::rust::number_of(report.sky),
            report.month.number(),
        ));
        if land.mazes {
            requests.push("mazes".to_string());
        }
        requests.push(request);
        self.ask(&requests)?;
        if land.mazes {
            self.answer()?;
        }
        let answer = self.answer()?;
        let events = answer["events"].as_array().unwrap().iter().map(event);
        let characters = answer["characters"].as_array().unwrap().iter().map(now);
        Ok(Walked {
            events: events.collect(),
            after: After {
                people: answer["people"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(numbers)
                    .collect(),
                characters: characters.collect(),
            },
        })
    }

    /// For each, whether they see each, and whether they see the room that they are in.
    pub fn sights(&mut self, land: &Land) -> Sights {
        let mut requests = land.requests();
        requests.push("sees".to_string());
        self.ask(&requests).unwrap();
        let answer = self.answer().unwrap();
        let all = |what: &str| -> Vec<bool> {
            let all = numbers(&answer[what]).into_iter();
            all.map(|n| n != 0).collect()
        };
        let sees = all("sees");
        let sees = sees.chunks(land.characters.len());
        let things = all("things");
        let things = things.chunks(2).map(|two| two.try_into().unwrap());
        Sights {
            sees: sees.map(<[bool]>::to_vec).collect(),
            room: all("room"),
            things: things.collect(),
        }
    }

    /// The map is blank before a player reaches a room. Send their other panels as usual.
    pub fn compares_unplaced(&mut self) {
        use game::calendar::UnixTime;
        use game::client::{Client, panels};
        use game::session::gmcp::{Panel, Terminal};

        let land = Land::default();
        let mut game = Ours::new(&land, 0);
        let one = Character::new(0);
        let who = game
            .world
            .enter_player(login("Walker"), one.newcomer(0), one.player());
        assert!(game.world.room_of(who).is_none());
        let mut terminal = Terminal::default();
        let mut client = Client::greeted();
        let mut seen = Vec::new();
        let mut read = |client: &mut Client| {
            let count = client.unread().len();
            seen.extend_from_slice(client.unread());
            assert_eq!(client.took(count), 0);
        };
        read(&mut client);
        assert!(
            client
                .hears_from_terminal(&mut terminal, vec![255, 253, 201])
                .is_empty()
        );
        for _ in 0..2 {
            for kind in Panel::ALL {
                let message = panels::message(kind, &game, who, UnixTime(0));
                if let Some(message) = message {
                    client.update(&mut terminal, message);
                }
                read(&mut client);
            }
        }
        if let Some(death) = panels::death(&game, who) {
            client.died(&mut terminal, death);
        }
        read(&mut client);
        self.ask(&["unplaced".into()]).unwrap();
        assert_eq!(seen, text(&self.answer().unwrap()));
    }

    pub fn mazes(&mut self, land: &Land) -> Vec<usize> {
        let mut requests = land.requests();
        requests.push("mazes".to_string());
        self.ask(&requests).unwrap();
        numbers(&self.answer().unwrap())
    }

    pub(crate) fn ask(&mut self, requests: &[String]) -> Result<(), String> {
        let text = requests.join("\n") + "\n";
        self.input
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())
    }

    pub(crate) fn answer(&mut self) -> Result<Value, String> {
        let mut line = String::new();
        if self.output.read_line(&mut line).unwrap() == 0 || !line.ends_with('\n') {
            return Err(self.process.wait().unwrap().to_string());
        }
        Ok(serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}")))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Walked {
    pub events: Vec<Event>,
    pub after: After,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sights {
    pub sees: Vec<Vec<bool>>,
    pub room: Vec<bool>,
    /// A thing, and one that is invisible.
    pub things: Vec<[bool; 2]>,
}

fn one(value: &Value) -> Option<usize> {
    let number = value.as_i64().unwrap();
    (number >= 0).then_some(number as usize)
}

fn numbers(list: &Value) -> Vec<usize> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|n| one(n).unwrap())
        .collect()
}

fn text(hex: &Value) -> Vec<u8> {
    crate::commands::unhex(hex.as_str().unwrap())
}

pub(crate) fn event(event: &Value) -> Event {
    let name = event[0].as_str().unwrap();
    let who = one(&event[1]).unwrap_or(usize::MAX);
    let read = |hex| String::from_utf8(text(hex)).unwrap();
    match name {
        "tell" => Event::Tell(who, read(&event[2])),
        "wake" => Event::Wake(event[2].as_i64().unwrap(), one(&event[3]).unwrap()),
        _ => Event::Part(name.to_string(), who, event[2].as_i64().unwrap_or(0)),
    }
}

fn now(character: &Value) -> Option<Now> {
    if character.is_null() {
        return None;
    }
    let number = |name: &str| character[name].as_i64().unwrap();
    let effects = character["effects"].as_array().unwrap().iter();
    let map = text(&character["map"]);
    let map = map.strip_prefix(b"Room.Info ").unwrap();
    Some(Now {
        leader: one(&character["leader"]),
        mount: one(&character["mount"]),
        rider: one(&character["rider"]),
        fights: one(&character["fights"]),
        position: number("position"),
        moves: number("moves"),
        hit_points: [number("hit"), number("max_hit")],
        waits: number("waits"),
        affected: number("affected"),
        effects: effects.map(|e| e.as_str().unwrap().to_string()).collect(),
        map: serde_json::from_slice(map).unwrap(),
    })
}

// ---- The same in Rust ----------------------------------------------------------------------

pub(crate) struct Ours<'a> {
    land: &'a Land,
    pub(crate) world: World,
    pub(crate) rooms: Vec<RoomId>,
    /// Also those who are gone.
    pub(crate) characters: Vec<CharacterId>,
    pub(crate) things: Vec<ItemId>,
    numbers: BTreeMap<CharacterId, usize>,
    zones: EmptyZones,
    /// On a walk only riders need one, if their mount goes its own way.
    random: Prepared,
    /// Otherwise a zone sleeps on, whoever comes: a fault that must be noticed.
    wakes: bool,
    log: Vec<String>,
    in_mazes: BTreeSet<RoomNumber>,
    mover: usize,
    pub(crate) events: Vec<Event>,
}

/// A world with the rooms of a land and some more, and with the kinds of its monsters.
/// They follow a trail, and it does not matter here which. It leads to a room next door, that is
/// there only while they look for it.
fn hunts(world: &mut World, who: CharacterId) {
    let here = world.room_of(who).unwrap();
    let to = RoomNumber(1);
    let next_door = Exit {
        description: Default::default(),
        keyword: Default::default(),
        flags: DoorFlags(0),
        key: ItemNumber::NONE,
        to,
    };
    let goal = Quarry::Room(world.find_room(to).unwrap());
    let range = Range {
        ways: Ways {
            closed_doors: false,
            other_zones: true,
        },
        rooms: 1000,
    };
    let exits = &mut world.room_mut(here).unwrap().exits;
    let way_out = exits[Direction::North].replace(next_door);
    assert!(world.begins_to_hunt(who, goal, range, 1));
    world.room_mut(here).unwrap().exits[Direction::North] = way_out;
}

fn lay_out(land: &Land) -> (World, Vec<RoomId>) {
    let (_, monsters) = land.kinds();
    let asleep: Vec<_> = land.asleep().collect();
    let number = |room| room_number(room).0 as usize;
    let rooms = number(0)..=number(land.rooms.len());
    let mut definitions = with_zones_asleep(rooms, &monsters, &asleep, &Goods::default());
    for zone in &mut definitions.zones {
        zone.name = "A zone".into();
    }
    let mut world = World::new(definitions);
    let rooms = (0..land.rooms.len()).map(|room| world.find_room(room_number(room)).unwrap());
    let rooms: Vec<_> = rooms.collect();
    for (room, id) in land.rooms.iter().zip(&rooms) {
        let is = world.room_mut(*id).unwrap();
        is.name = format!("Room {}", room.name).as_str().into();
        is.flags = RoomFlags(room.flags);
        is.sector = Coded::from_number(room.sector as i8);
        is.zone = ZoneNumber(room.zone as u16);
        let tunnel = room.flags & TUNNEL != 0;
        is.most_monsters = tunnel.then_some(room.limit as u8);
        for (direction, way) in Direction::ALL.into_iter().zip(&room.exits) {
            is.exits[direction] = way.as_ref().map(|way| Exit {
                description: Default::default(),
                keyword: way.keyword.as_deref().unwrap_or_default().into(),
                flags: DoorFlags(way.flags as i16),
                key: ItemNumber(way.key as i32),
                to: match way.to {
                    Leads::To(to) => room_number(to),
                    Leads::Nowhere => RoomNumber::NOWHERE,
                    Leads::Astray => RoomNumber(40_000),
                },
            });
        }
    }
    (world, rooms)
}

impl Character {
    /// The second ones once they follow whom they follow.
    fn flags(&self) -> (Unbound, AffectFlags) {
        Unbound::split(Flags::affected(AffectFlags(self.affected.cast_unsigned())))
    }

    /// `kind` is that of a monster, and `number` tells them from the others.
    fn enter(&self, kind: i64, number: usize, world: &mut World, room: RoomId) -> CharacterId {
        let is_monster = kind != -1;
        let kind = MonsterNumber(kind.max(1) as i32);
        assert!(!is_monster || self.drunk == 0, "no monster gets drunk");
        let id = match is_monster {
            true => world.new_monster(kind, NOW, &mut Lowest).unwrap(),
            false => world.enter_player(login("Walker"), self.newcomer(100), self.player()),
        };
        if is_monster && self.body & flag::ACT_POLYSELF != 0 {
            let theirs = levels(self.classes, self.level);
            one_with_record_in(world, id, theirs, self.player());
        }
        if is_monster {
            assert_eq!(*self, self.clone().possible(), "this is for players");
            choose(world, id, PlayerFlags(self.flags.cast_unsigned()));
        }
        world.lets_see(id, self.sees as i32);
        world.hides_below(id, self.invisible as i8);
        // Before they have light or darkness, so that those who start together keep theirs.
        let _ = world.enter(id, room).unwrap();
        // Which monsters are told of as one depends on it.
        if is_monster {
            let name = format!("name{}", self.name);
            assert!(world.name_monster(id, name.as_str().into()));
        }
        let about = world.about_mut(id).unwrap();
        about.short_description = match number {
            // drive/movement.c calls them the same.
            5.. => format!("$CrBody{number}$CN"),
            _ => format!("Body{number}"),
        }
        .as_str()
        .into();
        let moves = world.character(id).unwrap().energy().movement();
        world.pay_movement(id, i32::from(moves) - self.moves as i32);
        let mut effects = world.effects_mut(id).unwrap();
        effects.set(self.flags().0);
        for (has, of) in [
            (self.webbed, WEB),
            (self.shielded, SHIELD),
            (self.camouflaged, CAMOUFLAGE),
            (self.chameleon, CHAMELEON),
        ] {
            if has {
                effects.begin(Effect {
                    of,
                    left: 10,
                    change: Change::default(),
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
        }
        for (has, kind) in [
            (self.has_boat, ItemKind::Boat),
            (self.has_lift, ItemKind::Sky),
        ] {
            if has {
                let mut item = blank(ItemNumber::NONE);
                item.kind = kind.into();
                let theirs = Place::Carried(id);
                world.add_item(item, theirs).unwrap();
            }
        }
        // A monster that was taught nothing has no list of skills in the driver, either.
        let rides = if self.fate.rides { 101 } else { 0 };
        for (skill, known) in [(Skill::Retreat, self.retreats as u8), (Skill::Ride, rides)] {
            if known > 0 {
                world.teach(id, skill, Known(known));
            }
        }
        if self.ring != 0 {
            let mut ring = blank(ItemNumber::NONE);
            ring.short_description = "a ring".into();
            give(&mut ring, &[(29, self.ring)]); // APPLY_SPELL
            let finger = Place::Worn(id, Slot::RightFinger);
            world.add_item(ring, finger).unwrap();
        }
        id
    }

    /// What only a player has.
    fn player(&self) -> Player {
        let mut player = Player::default();
        player.rank.trust = self.trust as i8;
        if self.sees_everybody {
            player.rank.god.commands = 1 << Group::High as u32;
        }
        player.settings.flags = PlayerFlags(self.flags.cast_unsigned());
        player.learned.classes = self.classes as u16;
        player
    }

    /// Only a player in a room starts with a limit too. The unplaced
    /// player of the GMCP comparison has just been cleared.
    fn newcomer(&self, most_hit_points: i32) -> Newcomer {
        let nothing = Text::default;
        let numbers = Numbers {
            most_hit_points,
            ..Numbers::default()
        };
        Newcomer {
            about: About {
                short_description: nothing(),
                long_description: None,
                description: None,
                sounds: None,
            },
            conditions: Conditions::new(self.drunk as i8, 0, 0),
            traits: Traits {
                flags: MonsterFlags(self.body.cast_unsigned()),
                alignment: 0,
                race: 0,
                attacks: 1,
                default_position: Position::Standing.into(),
                beat: 0,
            },
            causes: Causes::new(numbers, OwnFlags::OfRace, Effects::default()),
            energy: Energy::new(0, 0),
            life: Life::new(
                100,
                Coded::from_number(self.position as i8),
                0,
                levels(self.classes, self.level),
            ),
            feelings: Feelings::default(),
            money: Money::default(),
        }
    }
}

impl<'a> Ours<'a> {
    pub(crate) fn new(land: &'a Land, mover: usize) -> Ours<'a> {
        let (mut world, rooms) = lay_out(land);
        let (kinds, _) = land.kinds();
        let people = land.characters.iter().zip(kinds).enumerate();
        let people = people.map(|(n, (who, kind))| who.enter(kind, n, &mut world, rooms[who.room]));
        let characters: Vec<_> = people.collect();
        for (who, id) in land.characters.iter().zip(&characters) {
            if who.hunting {
                hunts(&mut world, *id);
            }
        }
        for (who, leader) in &land.follow {
            let (who, leader) = (characters[*who], characters[*leader]);
            world.follow(who, leader).unwrap();
        }
        for (who, is) in characters.iter().zip(&land.characters) {
            bind(&mut world, *who, is.flags().1);
        }
        for (rider, mount) in &land.mount {
            let (rider, mount) = (characters[*rider], characters[*mount]);
            seat(&mut world, rider, mount);
        }
        for (who, whom) in &land.fights {
            let (who, whom) = (characters[*who], characters[*whom]);
            world.start_fight(who, whom).unwrap();
        }
        for who in &land.holds {
            assert!(
                world.hold(characters[*who]),
                "{who} holds nobody: {land:#?}"
            );
        }
        // Whoever attacks them is nowhere, and has nothing else to do with the walk.
        for (who, id) in land.characters.iter().zip(&characters) {
            for _ in 0..who.attackers {
                let one = Character::new(0).newcomer(0);
                let one = world.enter_player(login("Attacker"), one, Player::default());
                world.start_fight(one, *id).unwrap();
            }
        }
        let things = land.things.iter().map(|thing| {
            let mut item = blank(ItemNumber(thing.number as i32));
            item.kind = thing.kind.into();
            (item.values[1], item.values[2]) = (thing.flags as i32, thing.key as i32);
            item.name = thing.names.as_str().into();
            item.short_description = item.name.clone();
            let place = match thing.is {
                ThingIs::CarriedBy(who) => Place::Carried(characters[who]),
                ThingIs::HeldBy(who) => Place::Worn(characters[who], Slot::Held),
                ThingIs::OnTheFloor(room) => Place::Room(rooms[room]),
            };
            world.add_item(item, place).unwrap()
        });
        let things = things.collect();
        Ours {
            land,
            things,
            in_mazes: match land.mazes {
                true => mazes(&world),
                false => BTreeSet::new(),
            },
            zones: EmptyZones::new(&mut world),
            // The highest that there is, for each who may fall off.
            random: Prepared::new(&[100; 64]),
            wakes: true,
            log: Vec::new(),
            world,
            rooms,
            numbers: characters.iter().copied().zip(0..).collect(),
            characters,
            mover,
            events: Vec::new(),
        }
    }

    fn place(&self, who: CharacterId) -> usize {
        self.numbers[&who]
    }

    fn event(&mut self, event: Event) {
        let number = self.events.len();
        self.events.push(event);
        for (after, then) in &self.land.then {
            match *then {
                _ if *after != number => {}
                Then::Go(who, room) => {
                    let (who, room) = (self.characters[who], self.rooms[room]);
                    // Nobody goes who is gone. What fades by this, and which zone wakes, is not part
                    // of the walk.
                    if let Some(zone) = self.world.sleeps_for(who, room) {
                        self.zones.wake(zone, &mut self.world);
                    }
                    let _ = self.world.enter(who, room);
                }
                Then::Gone(who) => self.gone(self.characters[who]),
            }
        }
    }

    fn part(&mut self, name: &str, who: CharacterId, number: i64) -> Fate {
        let who = self.place(who);
        self.event(Event::Part(name.to_string(), who, number));
        self.land.characters[who].fate
    }

    /// `extract_char`
    fn gone(&mut self, who: CharacterId) {
        let left = match self.world.extract_unsaved(who, Things::Go) {
            Ok((_, left)) => left,
            Err(CannotLeave::Gone) => return,
            Err(cannot) => panic!("{cannot:?}"),
        };
        // What whoever fought them reads is not part of the walk: `nobody_reads_it` in the driver.
        let told = self.events.len();
        fight::stop_all(self, left.ends);
        self.events.truncate(told);
    }

    /// Room.Info
    fn map(&self, who: CharacterId) -> Value {
        let text = game::client::panels::room(self, who);
        serde_json::from_str(&text).unwrap()
    }

    fn after(&mut self) -> After {
        let mut waits = Waits::default();
        waits.take(&mut self.world);
        let world = &self.world;
        assert_eq!(world.check(), Vec::<String>::new());
        let number = |who| self.place(who);
        let characters = self.characters.iter().map(|who| {
            let is = world.character(*who)?;
            let under = |(_, spell): &(&str, i16)| is.causes().effects().any_of(*spell);
            let effects = [("web", WEB), ("shield", SHIELD), ("camouflage", CAMOUFLAGE)];
            let effects = effects.into_iter().filter(under);
            Some(Now {
                leader: world.leader(*who).map(number),
                mount: world.mount(*who).map(number),
                rider: world.rider(*who).map(number),
                fights: world.opponent(*who).map(number),
                position: is.life().position().number().into(),
                moves: is.energy().movement().into(),
                hit_points: [
                    is.life().hit_points().into(),
                    world.numbers_of(*who)?.most_hit_points.into(),
                ],
                waits: waits.of(world, *who, self.land.characters[number(*who)].connected),
                affected: world.flags_of(*who)?.affected.0.cast_signed(),
                effects: effects.map(|(name, _)| name.to_string()).collect(),
                map: self.map(*who),
            })
        });
        let rooms = self.rooms.iter();
        After {
            people: rooms
                .map(|room| world.people(*room).map(number).collect())
                .collect(),
            characters: characters.collect(),
        }
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, room: RoomId) -> bool {
        let room = self.rooms.iter().position(|id| *id == room);
        room.is_some_and(|room| self.land.rooms[room].night)
    }
}

impl game::map::Survey for Ours<'_> {
    fn mazes(&self) -> &BTreeSet<RoomNumber> {
        &self.in_mazes
    }

    fn weather_report(&self) -> Report {
        self.land.report()
    }
}

impl Chances for Ours<'_> {
    /// Only whoever retreats asks for one, and whoever's mount goes its own way.
    fn random(&mut self) -> &mut impl Random {
        self
    }
}

impl Random for Ours<'_> {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        self.part("draw", self.characters[self.mover], 0);
        self.random.number(from, to)
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        self.random.number_range(from, to)
    }
}

impl Around for Ours<'_> {
    fn find(&self, _: &[u8], _: Where) -> Option<Target<'static>> {
        unreachable!("nobody is named");
    }

    fn myself(&self) -> CharacterId {
        self.characters[self.mover]
    }

    fn enemy(&self) -> Option<CharacterId> {
        self.world.opponent(self.myself())
    }

    fn aim(&self, _: CharacterId) -> Aim {
        unreachable!("nobody is named");
    }
}

impl game::actions::FileLog for Ours<'_> {
    fn file_log(&mut self, _: game::actions::Action<'_>) {}
}

impl UserScene for Ours<'_> {
    fn user(&self) -> User {
        User::of(&self.world, self.myself(), self.myself())
    }

    fn known(&self, skill: Skill) -> Known {
        Known(self.world.skill_of(self.myself(), skill).unwrap_or(0))
    }

    fn waits(&mut self, pulses: u32) {
        let me = self.myself();
        self.world.holds_back(me, pulses);
    }

    fn takes_mana(&mut self, mana: i32) {
        assert_eq!(mana, 0, "nobody pays for a retreat");
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Sweeps for Ours<'_> {
    fn wake(&mut self, zone: ZoneNumber) {
        let has_come = |(who, was): &(&CharacterId, &Character)| {
            let room = self.world.room_of(**who);
            let room = room.filter(|room| *room != self.rooms[was.room]);
            let room = room.and_then(|room| self.world.room(room));
            room.is_some_and(|room| room.zone == zone)
        };
        let people = self.characters.iter().zip(&self.land.characters);
        let there = people.filter(has_come).count();
        if !self.wakes && self.world.is_asleep(zone) {
            // The one asking is between rooms. Even a failed wake
            // sees this before their old place is restored.
            let mut between = self
                .characters
                .iter()
                .copied()
                .filter(|who| self.world.room_of(*who).is_none());
            assert_eq!(self.world.check(), Vec::<String>::new());
            let who = between.next().expect("a traveller");
            assert!(between.next().is_none());
            for room in &self.rooms {
                assert!(!self.world.people(*room).any(|here| here == who));
            }
        }
        if !self.wakes || self.zones.wake(zone, &mut self.world) {
            // No program moves or ends somebody here: they are between two rooms.
            self.events.push(Event::Wake(zone.0.into(), there));
        }
    }
}

impl Arrives for Ours<'_> {
    fn look(&mut self, who: CharacterId) {
        self.part("look", who, 0);
    }

    fn die(&mut self, who: CharacterId) {
        self.part("death", who, 0);
        let (mount, rider) = (self.world.mount(who), self.world.rider(who));
        for one in [mount, rider, Some(who)].into_iter().flatten() {
            self.gone(one);
        }
    }
}

impl Scene for Ours<'_> {
    fn special(&mut self, who: CharacterId, direction: Direction) -> bool {
        self.part("special", who, i64::from(direction.number()) + 1)
            .special
    }

    fn trap(&mut self, who: CharacterId, direction: Direction) -> bool {
        self.part("trap", who, i64::from(direction.number()) + 1)
            .trap
    }

    fn breaks_free(&mut self, who: CharacterId) -> bool {
        self.part("save", who, 0).saves
    }

    fn stumble(&mut self) -> Direction {
        let mover = self.characters[self.mover];
        Direction::ALL[self.part("stumble", mover, 0).stumbles]
    }

    // The server has two languages for programs, and asks for those of each.
    fn run_entry(&mut self, who: CharacterId) {
        self.part("entry", who, 0);
        if self.world.room_of(who).is_some() {
            self.part("entry2", who, 0);
        }
    }

    fn run_greetings(&mut self, who: CharacterId) {
        self.part("greet", who, 0);
        if self.world.room_of(who).is_some() {
            self.part("greet2", who, 0);
        }
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        match self.land.characters[self.place(who)].connected {
            true => Attention::Reads,
            false => Attention::Away,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        unreachable!("nobody tells all who play");
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let text = String::from_utf8(text.to_vec()).unwrap();
        let fades = text.starts_with("Some magic fades away from ");
        let tell = Event::Tell(self.place(who), text);
        match fades {
            // Whoever comes in is not yet done with it: nothing comes of what is read here.
            true => self.events.push(tell),
            false => self.event(tell),
        }
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {
        unreachable!("nobody watches");
    }

    fn keep(&mut self, line: LogLine<'_>) {
        assert!(!self.wakes, "nothing here is for the log");
        let line = String::from_utf8(line.text().to_vec());
        self.log.push(line.unwrap());
    }
}

/// `game::movement::walk`.
pub fn walked(land: &Land, who: usize, way: usize) -> Walked {
    let mut ours = Ours::new(land, who);
    let who = ours.characters[who];
    walk(&mut ours, who, Direction::ALL[way]);
    Walked {
        after: ours.after(),
        events: ours.events,
    }
}

/// What somebody types behind `retreat`, with the space before it, and the number that is drawn for it.
#[derive(Clone, Copy, Debug)]
pub struct Typed<'a> {
    pub draws: i64,
    pub behind: &'a str,
}

/// `game::attacking::retreat`.
pub fn retreated(land: &Land, who: usize, typed: Typed) -> Walked {
    let mut ours = Ours::new(land, who);
    // And then the highest for whoever may fall off, as on a walk.
    ours.random = Prepared::new(&[&[typed.draws - 1][..], &[100; 64]].concat());
    let line = format!("retreat{}", typed.behind);
    let actor = somebody(Position::Fighting, 1, 0);
    let me = ours.characters[who];
    types(&mut ours, actor, me, &line, |_| {}, retreat);
    Walked {
        after: ours.after(),
        events: ours.events,
    }
}

/// `game::movement::run`.
pub fn ran(land: &Land, who: usize, behind: &str) -> Walked {
    let mut ours = Ours::new(land, who);
    let me = ours.characters[who];
    run(&mut ours, me, behind.as_bytes());
    Walked {
        after: ours.after(),
        events: ours.events,
    }
}

/// The same in a game where no zone wakes, with what its log says.
pub fn walked_to_a_zone_that_sleeps_on(
    land: &Land,
    who: usize,
    way: usize,
) -> (Walked, Vec<String>) {
    let mut ours = Ours::new(land, who);
    ours.wakes = false;
    let who = ours.characters[who];
    walk(&mut ours, who, Direction::ALL[way]);
    let walked = Walked {
        after: ours.after(),
        events: ours.events,
    };
    (walked, ours.log)
}

/// `game::sight`.
pub fn sights(land: &Land) -> Sights {
    let mut ours = Ours::new(land, 0);
    let things = [ItemFlags(0), ItemFlags::INVISIBLE].map(|flags| {
        let mut thing = blank(ItemNumber::NONE);
        thing.flags = flags;
        let floor = Place::Room(ours.rooms[0]);
        ours.world.add_item(thing, floor).unwrap()
    });
    let all = &ours.characters;
    let view = Still {
        lights: ours.rooms.iter().map(|id| (*id, ours.light(*id))).collect(),
        ours: &ours,
    };
    let sees = |viewer| {
        all.iter()
            .map(|other| can_see(&view, viewer, *other))
            .collect()
    };
    Sights {
        sees: all.iter().map(|viewer| sees(*viewer)).collect(),
        room: all.iter().map(|who| can_see_room(&view, *who)).collect(),
        things: all
            .iter()
            .map(|who| things.map(|thing| can_see_item(&view, *who, thing)))
            .collect(),
    }
}

/// Nothing moves, so that the light of a room full of people is worked out once.
struct Still<'a> {
    ours: &'a Ours<'a>,
    lights: BTreeMap<RoomId, Light>,
}

impl View for Still<'_> {
    fn world(&self) -> &World {
        self.ours.world()
    }

    fn night(&self, room: RoomId) -> bool {
        self.ours.night(room)
    }

    fn light(&self, room: RoomId) -> Light {
        self.lights[&room]
    }
}

/// `game::map::mazes`.
pub fn in_mazes(land: &Land) -> Vec<usize> {
    let (world, rooms) = lay_out(land);
    let mazes = mazes(&world).into_iter();
    mazes
        .map(|maze| {
            rooms
                .iter()
                .position(|room| world.room(*room).unwrap().number() == maze)
                .unwrap()
        })
        .collect()
}
