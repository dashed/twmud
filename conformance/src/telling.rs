//! Who reads what: a small land that a test makes, something that is said or done there, and all that
//! everybody reads of it, in the C++ server (`drive/telling.c`) and in `game::telling`.

use std::fmt::Write;
use std::path::Path;

use game::aliases;
use game::asking;
use game::calendar::hour::Calendar;
use game::calendar::weather::Sky;
use game::calendar::{Clock, UnixTime};
use game::carrying;
use game::channels::log::LogLine;
use game::channels::{self, Announced};
use game::commands::{Command, CommandNumber, Handler};
use game::drinking;
use game::effects::lasting::Lasts;
use game::fame;
use game::fight;
use game::following::{by_magic, charm, part, stop};
use game::giving;
use game::gods::stat;
use game::guilds::{self, File};
use game::hunt;
use game::looking::{self, Eyes};
use game::movement::together;
use game::notes::{self, Note};
use game::oneself;
use game::pkill;
use game::player::away;
use game::random::generators::{Generators, Library, MitchellMoore};
use game::random::{Chances, Random};
use game::reading::{self, Help};
use game::session::{Pager, Reader};
use game::settings;
use game::sight::View;
use game::skills::Skill;
use game::socials;
use game::telling::{
    self, Attention, Audience, Connections, Line, Noticed, Pages, Phrase, Stage, Target, Telling,
    To,
};
use game::who::{self, Crowd};
use game::world::flags::AffectFlags;
use game::world::live::money::Purse;
use game::world::live::{
    Character, CharacterId, Duels, Guild, ItemId, Kind, Known, RoomId, Things, World,
};
use game::world::number::ZoneNumber;
use game::world::template::{Deeds, Writings};
use game::world::text::Text;
use game::zones::{Sweeps, wake_for};
use serde_json::Value;

use crate::boards;
use crate::commands::{hex, unhex};
use crate::drive::Program;
use crate::following;
use crate::land::{self, Land, NEW, or_none};
use crate::mail;
use crate::movement::flag::ACT_ISNPC;
use crate::notes::Notebook;
use crate::places::{NO_SKILL, effects_of, set_flags, without_the_last_empty};
use crate::rent::Auction;
use crate::save::Save;
use crate::shops::Goods;
use crate::speech::{self, Voices};
use crate::stat::More;
use crate::world::NOW;
use crate::zones::EmptyZones;

pub const PLR_BRIEF: i64 = 1;
pub const PLR_CONTINUOUS: i64 = 1 << 1;
pub const PLR_COLOR: i64 = 1 << 12;
pub const PLR_AUTOEXIT: i64 = 1 << 17;
pub const PLR_AFK: i64 = 1 << 18;

/// A land, and who listens in it.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub land: Land,
    /// Who plays, in the order in which they came. `None` is still at the login.
    pub connections: Vec<Option<usize>>,
    /// Those who write a text, if they are connected.
    pub writing: Vec<usize>,
    /// Monsters with a program for what others do.
    pub watching: Vec<usize>,
    /// Those whose kind has a special procedure. None of them is watching.
    pub special: Vec<usize>,
    /// Who follows whom. Each comes to the head of the list of the leader.
    pub follows: Vec<(usize, usize)>,
    /// What the first of the characters have blocked, as `COM_*` in channels.h. All others listen to
    /// everything.
    pub blocks: Vec<i32>,
    /// The gods have quests on.
    pub has_quests: bool,
}

/// Something that is said or done.
#[derive(Clone, Debug)]
pub enum Say {
    Act(Act),
    Send(How, Text),
    Do(Does),
}

/// Somebody types a command, and this behind it.
#[derive(Clone, Debug)]
pub struct Does {
    pub who: usize,
    pub command: Command,
    pub argument: Text,
}

#[derive(Clone, Debug)]
pub struct Act {
    pub to: To,
    pub hidden: bool,
    pub felt: bool,
    pub unnoticed: bool,
    pub actor: usize,
    pub item: Option<usize>,
    pub other: Other,
    pub text: Vec<Part>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Other {
    Nothing,
    Character(usize),
    Item(usize),
    Text(Text),
}

#[derive(Clone, Debug)]
pub enum Part {
    /// The game's own.
    Coded(String),
    Typed(Text),
}

/// Each is a function `send_to_...` of comm.c.
#[derive(Clone, Copy, Debug)]
pub enum How {
    One(usize),
    OneColored(usize),
    Room(usize),
    RoomColored(usize),
    RoomBut(usize, usize),
    RoomButColored(usize, usize),
    All,
    EvenWriters,
    Outdoors,
    Indoors,
    AllBut(usize),
}

/// How somebody comes into a room: by one of the functions of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// `char_to_room`, which all others call, too.
    Alone,
    /// With whom they ride.
    Walk,
    Goto,
    /// By the last of all characters.
    Summon,
}

/// The flags `AFF_` of everybody, and the effects of every item.
pub type Magic = (Vec<i64>, Vec<Vec<(i64, i64)>>);

/// What happened, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Read(usize, Text),
    /// The program of a monster is told of it.
    Saw(usize, Seen),
    Log(Text),
    /// The programs of the monsters and of the room are told what somebody has said.
    Said(usize, Text),
    /// What belongs into this zone comes back.
    Wakes(usize),
    /// A board takes the command, so that nothing else does.
    Takes,
    /// Whoever typed a command gets no other one for so many pulses: `WAIT_STATE`.
    Waits(usize, u8),
    /// `SaveChar`, and whether they come back where they are now.
    Saved(usize, bool),
    /// What waits for a pulse of its own ends: `spevent_remove_all_char`
    Timers(usize),
    /// `extract_char`
    Gone(usize),
    /// A spell of something goes off, and is for whoever has it: how strong it is, and which `SPELL_TYPE_*`.
    LetsOut {
        who: usize,
        level: u8,
        source: i32,
        spell: u16,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub text: Text,
    pub actor: usize,
    pub item: Option<usize>,
    /// No text: a program does not get it.
    pub other: Other,
}

/// With whom somebody goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Company {
    pub leader: Option<usize>,
    /// From the head of the list.
    pub followers: Vec<usize>,
    pub heard_from: Option<Text>,
    /// The effects that charm them.
    pub charms: Vec<Charming>,
    /// `ACT_` of whether they attack others, and stay where they are.
    pub ways: i64,
    /// In hand.
    pub gold: i64,
}

/// An effect that charms somebody, as long as somebody else pays for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Charming {
    pub skill: i64,
    pub hours: i64,
    pub mana: i64,
    pub bonus: i64,
    pub caster: Option<usize>,
}

/// `ACT_SENTINEL`, `ACT_AGGRESSIVE` and `ACT_META_AGG`.
const WAYS: i64 = 1 << 1 | 1 << 5 | 1 << 15;

/// What the gods have set about duels, and what has been said about them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agreements {
    pub duels: Duels,
    /// For everybody, whether they have agreed to be attacked. A shape has not.
    pub agreed: Vec<bool>,
    /// For every item, whether nobody may loot it.
    pub spared: Vec<bool>,
}

/// The driver, with a scene laid out.
pub struct Server(pub(crate) Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    /// Stop at the first undefined operation, even if it leaves the words unchanged.
    pub fn checked(program: &Path) -> Server {
        let mut command = std::process::Command::new(program);
        Server(Program::start(
            command.env("UBSAN_OPTIONS", "halt_on_error=1"),
        ))
    }

    pub fn lay_out(&mut self, scene: &Scene) {
        let mut requests = scene.land.requests();
        let watching = scene.watching.iter();
        requests.extend(watching.map(|who| format!("be {who} kind 1")));
        let special = scene.special.iter();
        requests.extend(special.map(|who| format!("be {who} kind 0")));
        requests.extend(scene.connections.iter().map(|who| {
            let writes = who.is_some_and(|who| scene.writing.contains(&who));
            format!("connect {} {}", or_none(*who), i64::from(writes))
        }));
        let follows = scene.follows.iter();
        requests.extend(follows.map(|(who, leader)| format!("follow {who} {leader}")));
        let blocks = scene.blocks.iter().enumerate();
        requests.extend(blocks.map(|(who, blocks)| format!("blocks {who} {blocks}")));
        // There is a guild for each number that one can have.
        let people = scene.land.characters.iter().enumerate();
        let of_guilds = people.filter(|(_, who)| who.guild != 0);
        requests.extend(of_guilds.map(|(n, who)| format!("guild {n} {}", who.guild)));
        requests.push(format!("quests {}", i64::from(scene.has_quests)));
        for (n, item) in scene.land.items.iter().enumerate() {
            requests.extend(item.board.map(|number| format!("is_board {n} {number}")));
        }
        self.0.tell_all(&requests);
    }

    pub fn say(&mut self, say: &Say) -> Vec<Event> {
        let request = match say {
            Say::Act(act) => act_request(act),
            Say::Do(does) => {
                let argument = hex(does.argument.as_bytes());
                format!("do {} {} {argument}", does.command.name(), does.who)
            }
            Say::Send(how, text) => {
                let (function, a, b) = match *how {
                    How::One(who) => ("char", who, 0),
                    How::OneColored(who) => ("char_formatted", who, 0),
                    How::Room(room) => ("room", room, 0),
                    How::RoomColored(room) => ("room_formatted", room, 0),
                    How::RoomBut(room, who) => ("room_except", room, who),
                    How::RoomButColored(room, who) => ("room_except_formatted", room, who),
                    How::All => ("all", 0, 0),
                    How::EvenWriters => ("all_regardless", 0, 0),
                    How::Outdoors => ("outdoor", 0, 0),
                    How::Indoors => ("indoor", 0, 0),
                    How::AllBut(who) => ("except", who, 0),
                };
                format!("send {function} {a} {b} {}", hex(text.as_bytes()))
            }
        };
        self.events(&request)
    }

    /// What is told of magic that fades when somebody comes into a room.
    pub fn come(&mut self, way: Way, who: usize, room: usize) -> Vec<Event> {
        let way = match way {
            Way::Alone => "alone",
            Way::Walk => "walk",
            Way::Goto => "goto",
            Way::Summon => "summon",
        };
        self.events(&format!("come {way} {who} {room}"))
    }

    /// The server reads all saves in this folder, as it does when it starts.
    pub fn knows_everybody_in(&mut self, lib: &Path) {
        self.events(&format!("saves {}", lib.display()));
    }

    /// In this folder are the files of boards.
    pub fn has_boards_in(&mut self, folder: &Path) {
        self.0.tell(&format!("shelf {}", folder.display()));
    }

    /// Somebody types this command and argument in front of a board.
    pub fn at_board(&mut self, who: usize, command: CommandNumber, argument: &[u8]) -> Vec<Event> {
        self.events(&format!("board {} {who} {}", command.0, hex(argument)))
    }

    /// They have written this on a board, and end it.
    pub fn posts(&mut self, who: usize, text: &[u8]) -> Vec<Event> {
        self.events(&format!("posts {who} {}", hex(text)))
    }

    pub(crate) fn events(&mut self, request: &str) -> Vec<Event> {
        let events: Value = serde_json::from_str(&self.0.ask(request)).expect("events");
        let events = events.as_array().unwrap().iter();
        events.filter_map(event).collect()
    }

    /// Somebody presses return, to read the next page.
    pub fn next_page(&mut self, who: usize) -> Vec<Event> {
        self.events(&format!("next {who}"))
    }

    /// Sets the clock and the weather.
    pub fn begin(&mut self, calendar: &Calendar) {
        let (clock, weather) = (calendar.shows(), calendar.weather);
        let sky = match weather.sky() {
            Sky::Cloudless => 0,
            Sky::Cloudy => 1,
            Sky::Raining => 2,
            Sky::Lightning => 3,
        };
        let (hour, day, month) = (clock.hour(), clock.day(), clock.month().number());
        let change = weather.change();
        self.0
            .tell(&format!("sky {hour} {day} {month} {sky} {change}"));
    }

    /// For each class and level that of a man and that of a woman.
    pub fn titles(&mut self) -> Vec<Text> {
        let all: Vec<String> = serde_json::from_str(&self.0.ask("titles")).expect("titles");
        all.iter().map(|text| unhex(text).into()).collect()
    }

    /// Reads what socials show, for good.
    pub fn read_deeds(&mut self, lib: &Path) {
        self.0.ask(&format!("deeds {}", lib.display()));
    }

    /// Reads the news, the help and the like, until the next ones are read.
    pub fn read_texts(&mut self, lib: &Path) {
        self.0.tell(&format!("texts {}", lib.display()));
    }

    /// What random numbers come next: see [`seeded`].
    pub fn seed(&mut self, seed: u32) {
        self.0.tell(&format!("seed {seed}"));
    }

    pub fn magic(&mut self) -> Magic {
        let magic = self.0.ask("magic");
        let (flags, items): Magic = serde_json::from_str(&magic).expect("flags and effects");
        let items = items.into_iter().map(without_the_last_empty);
        (flags, items.collect())
    }

    /// Everybody has the hit points, mana and movement there that they have in this world.
    pub fn takes_points_of(&mut self, ours: &Ours) {
        for (n, who) in ours.land.characters.iter().enumerate() {
            let is = ours.world().character(*who).expect("they are there");
            let (life, energy) = (is.life(), is.energy());
            let mind = ours.world().abilities_of(*who).unwrap().intelligence();
            for (what, points) in [
                ("int", mind.into()),
                ("hit", life.hit_points()),
                ("mana", energy.mana().into()),
                ("move", energy.movement().into()),
            ] {
                self.0.tell(&format!("be {n} {what} {points}"));
            }
        }
    }

    /// Somebody obeys this one from now on, as after a spell.
    pub fn charm(&mut self, who: usize, leader: usize) -> Vec<Event> {
        self.events(&format!("charm {who} {leader}"))
    }

    /// The spell that charms somebody is over.
    pub fn wears_off(&mut self, who: usize) -> Vec<Event> {
        self.events(&format!("wears_off {who}"))
    }

    /// The parting on loss of a link. The character stays.
    pub fn loses_link(&mut self, who: usize) -> Vec<Event> {
        self.events(&format!("part {who}"))
    }

    /// Somebody leaves the world.
    pub fn leaves(&mut self, who: usize) -> Vec<Event> {
        self.events(&format!("gone {who}"))
    }

    /// Who follows whom, was told something by whom and is charmed by what. None for those who are
    /// gone.
    pub fn company(&mut self) -> Vec<Option<Company>> {
        let company: Value = serde_json::from_str(&self.0.ask("company")).expect("company");
        let one = |one: &Value| {
            let number = |of: &Value| usize::try_from(of.as_i64().unwrap()).ok();
            let followers = one[1].as_array()?.iter();
            let charming = |of: &Value| {
                let count = |n: usize| of[n].as_i64().unwrap();
                Charming {
                    skill: count(0),
                    hours: count(1),
                    mana: count(2),
                    bonus: count(3),
                    caster: number(&of[4]),
                }
            };
            Some(Company {
                leader: number(&one[0]),
                followers: followers.map(|of| number(of).unwrap()).collect(),
                heard_from: one[2].as_str().map(|name| unhex(name).into()),
                charms: one[3].as_array().unwrap().iter().map(charming).collect(),
                ways: one[4].as_i64().unwrap() & WAYS,
                gold: one[5].as_i64().unwrap(),
            })
        };
        company.as_array().unwrap().iter().map(one).collect()
    }

    /// Who listens to what, and writes on what.
    pub fn voices(&mut self) -> Voices {
        Voices::read(&self.0.ask("voices"))
    }

    /// There is no such guild any more.
    pub fn close_guild(&mut self, guild: Guild) {
        self.0.tell_all(&[format!("closes {}", guild.number())]);
    }

    pub fn agreements(&mut self) -> Agreements {
        let (duels, agreed, spared) = serde_json::from_str(&self.0.ask("duels")).unwrap();
        Agreements {
            duels: Duels::from_number(duels),
            agreed,
            spared,
        }
    }

    /// What is said of an auction or an election.
    pub fn announce(&mut self, what: Announced, text: &[u8]) -> Vec<Event> {
        let what = match what {
            Announced::Auction => "auction",
            Announced::Vote => "vote",
        };
        self.events(&format!("announce {what} {}", hex(text)))
    }

    /// How many bytes of memory it has and has not given back.
    pub fn held(&mut self) -> i64 {
        self.0.ask("held").trim().parse().unwrap()
    }

    /// `format_string`
    pub fn colored(&mut self, text: &[u8], sees: bool) -> Text {
        let request = format!("colored {} {}", i64::from(sees), hex(text));
        unhex(self.0.ask(&request).trim_matches('"')).into()
    }

    /// What `strcpy`, `strcat` and `sprintf` leave of these two texts in an array of 8 bytes, the
    /// length that `sprintf` answers, and what lies behind the array then. After that the first four
    /// through a pointer to an array with enough room. Last, an array that is written from itself:
    /// see `fits` in `drive/telling.c`.
    pub fn fits(&mut self, first: &str, second: &str) -> Vec<String> {
        let request = format!("fits {} {}", hex(first.as_bytes()), hex(second.as_bytes()));
        let answer = self.0.ask(&request);
        let answer: serde_json::Value = serde_json::from_str(&answer).unwrap();
        let text = |one: &serde_json::Value| match one.as_str() {
            Some(text) => String::from_utf8(unhex(text)).unwrap(),
            None => one.to_string(),
        };
        answer.as_array().unwrap().iter().map(text).collect()
    }
}

fn act_request(act: &Act) -> String {
    let to = match act.to {
        To::Actor => 1,
        To::Other => 2,
        To::Room => 4,
        To::Elsewhere => 8 | 16,
        To::Gods => 32 | 64,
    };
    let flags = [act.hidden, act.felt, act.unnoticed];
    let flags: i64 = flags
        .iter()
        .zip([1, 2, 4])
        .map(|(on, bit)| i64::from(*on) * bit)
        .sum();
    let other = match &act.other {
        Other::Nothing => "none -".to_string(),
        Other::Character(who) => format!("character {who}"),
        Other::Item(item) => format!("item {item}"),
        Other::Text(text) => format!("text {}", hex(text.as_bytes())),
    };
    let mut request = format!(
        "act {to} {flags} {} {} {other}",
        act.actor,
        or_none(act.item)
    );
    for part in &act.text {
        let (kind, text) = match part {
            Part::Coded(text) => ('c', text.as_bytes()),
            Part::Typed(text) => ('t', text.as_bytes()),
        };
        write!(request, " {kind}:{}", hex(text)).unwrap();
    }
    request
}

/// Nothing for what only the C++ server says: that it does not know a color, to its log and to the
/// gods, each time that somebody reads it.
fn event(event: &Value) -> Option<Event> {
    let text: Text = unhex(event[1].as_str().unwrap()).into();
    let number = |value: &Value| match value.as_i64().unwrap() {
        -1 => None,
        number => Some(usize::try_from(number).expect("somebody who is there")),
    };
    let who = number(&event[2]);
    Some(match event[0].as_str().unwrap() {
        // Nobody notices an empty text.
        "read" if text.as_bytes().is_empty() => return None,
        "read" => Event::Read(who.expect("they play"), text),
        "saw" => {
            let item = |value: &Value| match value.as_i64() {
                Some(-2) => Some(NEW),
                _ => number(value),
            };
            let other = &event[5];
            let other = match other[0].as_str() {
                Some("character") => Other::Character(number(&other[1]).unwrap()),
                Some("item") => Other::Item(item(&other[1]).unwrap()),
                _ => Other::Nothing,
            };
            let seen = Seen {
                text,
                actor: number(&event[3]).unwrap(),
                item: item(&event[4]),
                other,
            };
            Event::Saw(who.unwrap(), seen)
        }
        "log" => Event::Log(text),
        "takes" => Event::Takes,
        "said" => Event::Said(number(&event[3]).expect("somebody said it"), text),
        "wake" => Event::Wakes(String::from_utf8_lossy(text.as_bytes()).parse().unwrap()),
        "waits" => {
            let pulses = String::from_utf8_lossy(text.as_bytes()).parse();
            Event::Waits(who.expect("they play"), pulses.unwrap())
        }
        "save" => Event::Saved(who.expect("somebody who is there"), !text.is_empty()),
        "timers" => Event::Timers(who.expect("somebody who is there")),
        "gone" => Event::Gone(who.expect("somebody who is there")),
        "spell" => {
            let text = String::from_utf8_lossy(text.as_bytes());
            let numbers: Vec<i32> = text.split(' ').map(|word| word.parse().unwrap()).collect();
            let [level, source, spell] = numbers[..] else {
                panic!("a level, a kind and a number: {text}");
            };
            Event::LetsOut {
                who: who.expect("somebody who is there"),
                level: level.try_into().unwrap(),
                source,
                spell: spell.try_into().unwrap(),
            }
        }
        "mistake" => return None,
        kind => panic!("{kind}"),
    })
}

/// Both generators, the first as `srandom` leaves it.
pub fn seeded(seed: u32) -> Generators {
    Generators::new(Library::seeded(seed), MitchellMoore::at(UnixTime(0)))
}

/// The same scene in the world of `game`.
pub struct Ours<'a> {
    pub(crate) scene: &'a Scene,
    pub land: land::Ours<'a>,
    pub(crate) events: Vec<Event>,
    pub(crate) voices: speech::Ours,
    pub boards: boards::Ours,
    pub mail: mail::Ours,
    zones: EmptyZones,
    /// What a command needs besides.
    pub deeds: Option<&'a Deeds>,
    pub calendar: Option<&'a Calendar>,
    pub writings: Option<&'a Writings>,
    /// What the guilds have written, and whether they can: see [`guilds`](crate::guilds).
    pub(crate) files: Vec<(File, Vec<u8>)>,
    pub cannot_write: Vec<guilds::File>,
    pub notebook: Notebook,
    /// For whom an [inn](crate::rent) has no room now.
    pub auction: Auction,
    /// What only [`stat`](crate::stat) shows.
    pub(crate) more: Option<&'a More>,
    pub random: Generators,
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Ours<'a> {
        Ours::with_goods(scene, &scene.land.goods())
    }

    pub fn with_goods(scene: &'a Scene, goods: &Goods) -> Ours<'a> {
        Self::with_limits(scene, goods, &[])
    }

    pub(crate) fn with_limits(
        scene: &'a Scene,
        goods: &Goods,
        limits: &[(game::world::number::ItemNumber, i32)],
    ) -> Ours<'a> {
        let mut land = land::Ours::with_limits(&scene.land, goods, limits);
        for (who, leader) in &scene.follows {
            let [id, leader] = [*who, *leader].map(|who| land.characters[who]);
            land.world.follow(id, leader).expect("no circle");
            let flags = AffectFlags(scene.land.characters[*who].affected.cast_unsigned());
            set_flags(&mut land.world, id, flags);
        }
        Ours {
            scene,
            zones: EmptyZones::new(&mut land.world),
            voices: speech::Ours::new(scene, &mut land),
            land,
            events: Vec::new(),
            boards: boards::Ours::default(),
            mail: mail::Ours::default(),
            deeds: None,
            calendar: None,
            writings: None,
            files: Vec::new(),
            cannot_write: Vec::new(),
            notebook: Notebook::default(),
            auction: [None; 2],
            more: None,
            random: seeded(0),
        }
    }

    /// These are the saves that there are.
    pub fn knows_everybody(&mut self, saves: &[Save]) {
        let mut known = Known::default();
        for save in saves {
            let read = game::save::read(&save.encode()).expect("a whole save");
            known.add(read.accept_losses().0.save());
        }
        away::everybody_is_known(&mut self.land.world, known);
    }

    /// What has happened since somebody asked last.
    pub fn happened(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn say(&mut self, say: &Say) -> Vec<Event> {
        match say {
            Say::Act(act) => self.act_out(act),
            Say::Send(how, text) => self.send_out(*how, text.as_bytes()),
            Say::Do(does) => self.obey(does),
        }
        std::mem::take(&mut self.events)
    }

    fn obey(&mut self, does: &Does) {
        let who = self.land.characters[does.who];
        let (deeds, calendar, writings) = (self.deeds, self.calendar, self.writings);
        let deeds = || deeds.expect("the texts of the files");
        let calendar = || calendar.expect("a clock");
        let writings = || writings.expect("the news and the help");
        let argument = does.argument.as_bytes();
        match does.command.handler() {
            Handler::Action => {
                socials::act_out(self, deeds(), who, does.command.number(), argument);
            }
            Handler::Insult => socials::insult(self, who, argument),
            Handler::Pose => socials::pose(self, deeds(), who),
            Handler::Get => carrying::get(self, who, argument),
            Handler::Drop => carrying::drop_things(self, who, argument),
            Handler::Put => carrying::put(self, who, argument),
            Handler::Junk => carrying::junk(self, who, argument),
            Handler::Donate => carrying::donate(self, who, argument),
            Handler::Give => giving::give(self, who, argument),
            Handler::Eat => drinking::eat(self, who, argument),
            Handler::Drink => drinking::drink(self, who, argument),
            Handler::Pour => drinking::pour(self, who, argument),
            Handler::Sip => drinking::sip(self, who, argument),
            Handler::Taste => drinking::taste(self, who, argument),
            Handler::Bet => game::casino::bet(self, who, argument),
            Handler::Peek => game::casino::peek(self, who),
            Handler::Stay => game::casino::stay(self, who),
            Handler::Sit => game::posture::takes(self, who, game::posture::Posture::Sit),
            Handler::Stand => game::posture::takes(self, who, game::posture::Posture::Stand),
            Handler::Look => looking::look(self, who, argument),
            Handler::Examine => looking::examine(self, who, argument),
            Handler::Exits => looking::exits(self, who),
            Handler::Inventory => looking::inventory(self, who),
            Handler::Equipment => looking::equipment(self, who),
            Handler::Calculate => asking::calculate(self, who, argument),
            Handler::Time => asking::time(self, who, calendar().shows()),
            Handler::Weather => asking::weather(self, who, calendar().weather),
            Handler::Terrain => asking::terrain(self, who),
            Handler::Levels => asking::levels(self, who, argument),
            Handler::Commands => asking::commands(self, who),
            Handler::Wizhelp => asking::gods_commands(self, who),
            Handler::Consider => {
                let special = &self.scene.special;
                let has_procedure = |world: &World, who| {
                    let kind = world.character(who).map(|is| is.kind());
                    matches!(kind, Some(Kind::Monster(kind)) if special.contains(&(kind.0 as usize - 1)))
                };
                fight::consider(self, who, argument, has_procedure);
            }
            Handler::Guild => guilds::commands::guild(self, who, argument),
            Handler::Where => looking::whereabouts(self, who, argument),
            Handler::Who => {
                let in_zone = does.command.name() == "whozone";
                who::who(self, who, argument, in_zone);
            }
            Handler::Farlook => looking::far_look(self, who, argument),
            Handler::Scan => {
                let pulses = looking::scan(self, who, argument);
                // Who has to wait is the same for all commands, and not asked here: no god does,
                // and nobody without a connection or as a monster.
                let plays = self.scene.connections.contains(&Some(does.who));
                let is_mortal = self.land.about(who).trust == 0;
                let is_player = |is: &Character| is.is_player();
                if plays && is_mortal && self.world().character(who).is_some_and(is_player) {
                    self.events.push(Event::Waits(does.who, pulses));
                }
            }
            Handler::Spells => asking::spells(self, who, does.command.name() == "allskills"),
            Handler::Help => {
                let help = Help::new(&writings().help, &writings().topics);
                reading::help(self, who, argument, &help);
            }
            Handler::Helptopics => {
                let help = Help::new(&writings().help, &writings().topics);
                reading::topics(self, who, &help);
            }
            Handler::Player => looking::player(self, who, argument),
            Handler::Score => oneself::score(self, who),
            Handler::Stat => stat::stat(self, who, argument),
            Handler::Herolist => fame::heroes(self, who),
            Handler::Wizlist => fame::gods_by_trust(self, who),
            Handler::Wizlistnew => fame::gods_by_position(self, who),
            Handler::Pkill => pkill::pkill(self, who, argument),
            Handler::Gold => oneself::gold(self, who),
            Handler::Myspells => oneself::spells(self, who),
            Handler::Mysongs => oneself::songs(self, who),
            Handler::OngoingMana => oneself::leeches(self, who),
            Handler::Affect => oneself::affects(self, who),
            Handler::Attribute => oneself::attributes(self, who),
            Handler::Name => oneself::name(self, who, argument),
            Handler::Alias => aliases::alias(self, who, argument),
            Handler::Unalias => aliases::unalias(self, who, argument),
            Handler::Title => oneself::title(self, who, argument),
            Handler::Color | Handler::More | Handler::Plrtog => {
                settings::turns(self, who, does.command.number());
            }
            Handler::Flags => settings::flags(self, who),
            Handler::Mask => settings::mask(self, who),
            Handler::Points => oneself::points(self, who),
            Handler::Bug => notes::note(self, who, argument, Note::Bug),
            Handler::Idea => notes::note(self, who, argument, Note::Idea),
            Handler::Typo => notes::note(self, who, argument, Note::Typo),
            Handler::Wizrep => notes::note(self, who, argument, Note::Report),
            Handler::Viewfile => notes::view(self, who, argument, writings()),
            Handler::Zones => reading::zones(self, who, argument, &writings().guides),
            Handler::News => reading::read(self, who, &writings().news),
            Handler::Policy => reading::read(self, who, &writings().policy),
            Handler::Credits => reading::read(self, who, &writings().credits),
            Handler::Info => reading::read(self, who, &writings().info),
            Handler::ReadMotd => reading::read(self, who, &writings().today),
            Handler::ReadImotd => reading::read(self, who, &writings().today_for_gods),
            Handler::Twstory => reading::read(self, who, &writings().story),
            handler => {
                let number = does.command.number();
                let is_known = following::obey(self, who, handler, number, argument)
                    || speech::obey(self, who, handler, number, argument);
                assert!(is_known, "nobody does {handler:?} here");
            }
        }
    }

    /// Somebody comes into a room, and whom they ride after them if they walk.
    pub fn come(&mut self, way: Way, who: usize, room: usize) -> Vec<Event> {
        let who = self.land.characters[who];
        let mount = self.land.world.mount(who).filter(|_| way == Way::Walk);
        together(self, |ours| {
            for who in [Some(who), mount].into_iter().flatten() {
                let from = ours.land.world.room_of(who);
                let to = ours.land.rooms[room];
                wake_for(ours, who, to);
                let entered = ours.land.world.enter(who, to);
                assert_eq!(ours.arrived(entered.expect("both are there")), from);
            }
        });
        std::mem::take(&mut self.events)
    }

    pub fn charm(&mut self, who: usize, leader: usize) -> Vec<Event> {
        let [who, leader] = [who, leader].map(|who| self.land.characters[who]);
        let by_magic = by_magic(self.world(), who, leader, Skill::Charm, 0);
        // Whoever cannot follow is not charmed.
        let _ = charm(self, who, leader, by_magic.expect("both are there"));
        std::mem::take(&mut self.events)
    }

    /// What they read of the spell itself is not here.
    pub fn wears_off(&mut self, who: usize) -> Vec<Event> {
        stop(self, self.land.characters[who]);
        std::mem::take(&mut self.events)
    }

    pub fn loses_link(&mut self, who: usize) -> Vec<Event> {
        game::following::stop_all(self, self.land.characters[who]);
        self.happened()
    }

    pub fn leaves(&mut self, who: usize) -> Vec<Event> {
        let who = self.land.characters[who];
        part(self, who);
        let gone = self.land.world.extract_unsaved(who, Things::Go);
        let (_, left) = gone.expect("they are there, and live");
        assert!(left.followers.is_empty(), "each of them has read of it");
        fight::stop_all(self, left.ends);
        std::mem::take(&mut self.events)
    }

    pub fn agreements(&self) -> Agreements {
        let world = &self.land.world;
        let has_agreed = |who: &CharacterId| {
            let player = world.character(*who).and_then(|is| is.player());
            player.is_some_and(|player| player.kills.flags & 1 != 0)
        };
        let is_spared = |item: &ItemId| world.item(*item).is_some_and(|is| is.no_loot != 0);
        Agreements {
            duels: world.duels(),
            agreed: self.land.characters.iter().map(has_agreed).collect(),
            spared: self.land.items.iter().map(is_spared).collect(),
        }
    }

    /// As [`Server::company`].
    pub fn voices(&self) -> Voices {
        self.voices.voices(&self.land)
    }

    pub fn announce(&mut self, what: Announced, text: &[u8]) -> Vec<Event> {
        channels::announce(self, what, text);
        self.happened()
    }

    pub fn company(&self) -> Vec<Option<Company>> {
        let world = self.world();
        let number = |who| self.land.number(who);
        let one = |who: &CharacterId| {
            let is = world.character(*who)?;
            let effects = is
                .causes()
                .effects()
                .list()
                .iter()
                .map(|(_, effect)| effect);
            let charms = effects
                .filter(|effect| effect.charms() && effect.of != NO_SKILL)
                .map(|effect| Charming {
                    skill: effect.of.into(),
                    hours: effect.left.into(),
                    mana: match effect.lasts {
                        Lasts::Mana { cost, .. } => cost.into(),
                        Lasts::Hours | Lasts::Rounds => 0,
                    },
                    bonus: effect.bonus.into(),
                    // The server has the body that acts there, and here it is always their own one.
                    caster: effect.caster.map(|who| number(world.body_of(who))),
                });
            Some(Company {
                leader: world.leader(*who).map(number),
                followers: world.followers(*who).map(number).collect(),
                heard_from: is.heard_from().cloned(),
                charms: charms.collect(),
                ways: is.traits().flags.0.cast_signed() & WAYS,
                gold: world.gold_in(Purse::Hand(*who)).unwrap(),
            })
        };
        self.land.characters.iter().map(one).collect()
    }

    pub fn magic(&self) -> Magic {
        let world = &self.land.world;
        let flags = |who: &CharacterId| {
            let flags = world.flags_of(*who);
            flags.map_or(0, |flags| flags.affected.0.cast_signed())
        };
        let effects = |item: &ItemId| effects_of(&world.item(*item).unwrap().effects);
        let (characters, items) = (&self.land.characters, &self.land.items);
        (
            characters.iter().map(flags).collect(),
            items.iter().map(effects).collect(),
        )
    }

    fn act_out(&mut self, act: &Act) {
        let mut text = Phrase::from("");
        for part in &act.text {
            text = match part {
                // As if it were in our source.
                Part::Coded(coded) => text.then(coded.clone().leak()),
                Part::Typed(typed) => text.words(typed.as_bytes()),
            };
        }
        let ours = telling::Act {
            text,
            actor: self.land.characters[act.actor],
            item: act.item.map(|item| self.land.items[item]),
            other: match &act.other {
                Other::Nothing => telling::Other::Nothing,
                Other::Character(who) => telling::Other::Character(self.land.characters[*who]),
                Other::Item(item) => telling::Other::Item(self.land.items[*item]),
                Other::Text(text) => telling::Other::Text(text.as_bytes()),
            },
            hidden: act.hidden,
            felt: act.felt,
            unnoticed: act.unnoticed,
        };
        self.act(&ours, act.to);
    }

    fn send_out(&mut self, how: How, text: &[u8]) {
        let (plain, colored) = (Line::Plain(text), Line::Colored(text));
        let somebody = |who: usize| self.land.characters[who];
        let room = |room: usize| self.land.rooms[room];
        match how {
            How::One(who) => self.tell(somebody(who), plain),
            How::OneColored(who) => self.tell(somebody(who), colored),
            How::Room(place) => self.tell_room(room(place), plain, &[]),
            How::RoomColored(place) => self.tell_room(room(place), colored, &[]),
            How::RoomBut(place, who) => self.tell_room(room(place), plain, &[somebody(who)]),
            How::RoomButColored(place, who) => {
                self.tell_room(room(place), colored, &[somebody(who)]);
            }
            How::All => self.tell_all(plain, Audience::Everybody),
            How::EvenWriters => self.tell_all(plain, Audience::EvenWriters),
            How::Outdoors => self.tell_all(plain, Audience::Outdoors),
            How::Indoors => self.tell_all(plain, Audience::Indoors),
            How::AllBut(who) => self.tell_all(plain, Audience::AllBut(somebody(who))),
        }
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        self.land.world()
    }

    fn night(&self, room: RoomId) -> bool {
        self.land.night(room)
    }
}

impl Chances for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.land.world
    }
}

impl game::actions::FileLog for Ours<'_> {
    fn file_log(&mut self, action: game::actions::Action<'_>) {
        let game::actions::Action::Unknown(topic) = action else {
            unreachable!("only do_help here")
        };
        // This is the label the C++ driver gives these bytes, not part of the actual file.
        let line = [b"No help on: ", topic].concat();
        self.events.push(Event::Log(line.into()));
    }
}

impl Pages for Ours<'_> {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        if self.attention(who) == Attention::Away {
            return;
        }
        if self.land.about(who).flags & PLR_CONTINUOUS != 0 {
            return self.tell(who, Line::Colored(text));
        }
        let reader = Reader {
            colors: self.world().sees_colors(who),
            pages: true,
            compact: false,
        };
        let (page, _) = Pager::show(text.into(), reader);
        self.send(who, &page);
    }
}

impl Crowd for Ours<'_> {
    fn idle(&self, who: CharacterId) -> i32 {
        self.land.about(who).own.as_ref().map_or(0, |own| own.idle)
    }
}

impl Clock for Ours<'_> {
    fn now(&self) -> UnixTime {
        NOW
    }
}

impl game::gods::building::Editing for Ours<'_> {
    fn writes_in_room(&mut self, _: CharacterId, _: game::gods::building::RoomText) {
        unreachable!("this comparison has no room edits")
    }

    fn stops_writing_in(&mut self, _: &game::gods::building::Replaced) {}
}

impl game::gods::purging::Scene for Ours<'_> {
    fn leaves_the_auction(&mut self, _: CharacterId) {
        assert_eq!(self.auction, [None; 2]);
    }

    fn purged(&mut self, who: CharacterId, _: &game::session::Name) {
        assert!(self.land.world.character(who).is_none());
        self.events.push(Event::Gone(self.land.number(who)));
    }
}

impl Eyes for Ours<'_> {
    fn follow_trail(&mut self, who: CharacterId) {
        // They read it, and go nowhere by it.
        let _ = hunt::look_for_the_trail(self, who);
    }
}

impl Sweeps for Ours<'_> {
    fn wake(&mut self, zone: ZoneNumber) {
        if self.zones.wake(zone, &mut self.land.world) {
            self.events.push(Event::Wakes(zone.0.into()));
        }
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        let who = self.land.number(who);
        let connected = self.scene.connections.contains(&Some(who));
        // Another text ends the one that they write (0292), and `IS_WRITING` does not know of paper.
        let wrote = self.voices.papers[who].is_some();
        let writes = self.scene.writing.contains(&who) && !wrote || self.boards.writes(who);
        match (connected, writes) {
            (false, _) => Attention::Away,
            (true, false) => Attention::Reads,
            (true, true) => Attention::Writes,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let who = self.scene.connections.iter().rev().flatten();
        who.map(|who| self.land.characters[*who]).collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        assert_ne!(self.attention(who), Attention::Away, "nobody gets this");
        if text.is_empty() {
            return;
        }
        self.events
            .push(Event::Read(self.land.number(who), text.into()));
    }

    fn watches(&self, who: CharacterId) -> bool {
        let monster = self.land.about(who).body & ACT_ISNPC != 0;
        monster && self.scene.watching.contains(&self.land.number(who))
    }

    fn noticed(&mut self, who: CharacterId, what: Noticed) {
        let seen = Seen {
            text: what.text.into(),
            actor: self.land.number(what.actor),
            item: what.item.map(|item| self.land.item_number(item)),
            other: match what.other {
                None => Other::Nothing,
                Some(Target::Character(who)) => Other::Character(self.land.number(who)),
                Some(Target::Item(item)) => Other::Item(self.land.item_number(item)),
            },
        };
        self.events.push(Event::Saw(self.land.number(who), seen));
    }

    fn keep(&mut self, line: LogLine<'_>) {
        self.events.push(Event::Log(line.text().into()));
    }
}
