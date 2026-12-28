//! What an hour does to everybody in a small land, in the C++ server (`drive/recovery.c`) and in
//! `game::recovery`. What the two say of it must be the same, line for line.

use std::path::Path;

use game::calendar::hour::{Calendar, Disaster, Event as Hour};
use game::calendar::weather::Sky;
use game::calendar::{Clock, UnixTime};
use game::channels::log::LogLine;
use game::decay::{self, How};
use game::effects::change::Flags;
use game::lightning::Lightning;
use game::movement::Arrives;
use game::pulse::{Event as Beat, Heart, PULSES_IN_AN_HOUR, Phase};
use game::random::{Chances, Random};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Stage, Telling};
use game::world::code::Coded;
use game::world::flags::RoomFlags;
use game::world::live::{CharacterId, Condition, ItemId, Place, RoomId, Settled, Timer, World};
use game::world::number::ZoneNumber;
use game::zones::Sweeps;
use game::{disasters, recovery};
use rules::flags::{Immunities, Immunity};

use crate::commands::hex;
use crate::drive::Program;
use crate::places::unbound;
use crate::telling::{self, Event};
use crate::world::{NOW, Seeded};

/// Everybody has vitals here.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub listeners: telling::Scene,
    /// The zone and the sector of each room.
    pub lies: Vec<(u16, i8)>,
    /// What each item is.
    pub things: Vec<Thing>,
    /// Who follows whom.
    pub follows: Vec<(usize, usize)>,
    /// How each character stands lightning.
    pub shields: Vec<Shield>,
    pub seed: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shield {
    None,
    Resists,
    IsImmune,
}

impl Shield {
    /// What does nothing to them, and what only half.
    fn flags(self) -> (Immunities, Immunities) {
        let has = |shield| {
            if self == shield {
                Immunities::ELEC
            } else {
                Immunities::default()
            }
        };
        (has(Shield::IsImmune), has(Shield::Resists))
    }
}

/// A moment in which lightning may strike.
#[derive(Clone, Copy, Debug)]
pub struct Storm {
    pub seed: u64,
    pub sky: Sky,
    /// There are peaceful rooms.
    pub peace: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Thing {
    /// The number of its [`game::world::code::ItemKind`].
    pub kind: i8,
    pub timer: i32,
    pub light: i32,
    /// The timer runs by itself, too.
    pub decays: Option<How>,
}

pub struct Server(Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    pub fn lay_out(&mut self, scene: &Scene) {
        let mut requests = scene.listeners.land.requests();
        for (room, (zone, sector)) in scene.lies.iter().enumerate() {
            requests.push(format!("lies {room} {zone} {sector}"));
        }
        for (item, is) in scene.things.iter().enumerate() {
            requests.push(format!(
                "thing {item} {} {} {}",
                is.kind, is.timer, is.light
            ));
            if let Some(how) = is.decays {
                requests.push(format!("decays {item} {}", how as i32));
            }
        }
        for (who, leader) in &scene.follows {
            requests.push(format!("follow {who} {leader}"));
        }
        for (who, shield) in scene.shields.iter().enumerate() {
            let (immune, resists) = shield.flags();
            requests.push(format!("shield {who} {} {}", immune.0, resists.0));
        }
        for who in scene.listeners.connections.iter().flatten() {
            requests.push(format!("connect {who}"));
            if scene.listeners.writing.contains(who) {
                requests.push(format!("writes {who}"));
            }
        }
        requests.push(format!("seed {}", scene.seed));
        self.0.tell_all(&requests);
    }

    pub fn hour(&mut self) -> Vec<String> {
        self.0.lines("hour")
    }

    pub fn disaster(&mut self, what: Disaster, hour: i64, limit: u32) -> Vec<String> {
        let which = what.number();
        self.0.lines(&format!("disaster {which} {hour} {limit}"))
    }

    pub fn storm(&mut self, storm: Storm) -> Vec<String> {
        self.0.tell(&format!("seed {}", storm.seed));
        let sky = match storm.sky {
            Sky::Cloudless => 0,
            Sky::Cloudy => 1,
            Sky::Raining => 2,
            Sky::Lightning => 3,
        };
        self.0
            .lines(&format!("storm {} {sky}", i32::from(storm.peace)))
    }
}

/// 300 pulses: what comes back and goes on in the first of an hour, and what decays when it is due. No
/// effect gets older.
pub fn an_hour(game: &mut (impl recovery::Scene + decay::Fading), heart: &mut Heart<Timer>) {
    for _ in 0..PULSES_IN_AN_HOUR {
        heart.begin(game.now());
        while let Some(event) = heart.next(game.world_mut()) {
            match event {
                Beat::Phase(Phase::Regeneration) => recovery::hour(game),
                Beat::Timer {
                    what: Timer::Decay(what),
                    ..
                } => decay::due(what, game),
                Beat::Timer { .. } | Beat::Phase(_) => {}
            }
        }
    }
}

/// The same in the world of `game`.
pub struct Ours<'a> {
    scene: &'a Scene,
    inner: telling::Ours<'a>,
    random: Seeded,
    heart: Heart<Timer>,
    lightning: Lightning,
    /// Who idles or dies.
    noted: Vec<String>,
}

impl<'a> Ours<'a> {
    pub fn new(scene: &'a Scene) -> Ours<'a> {
        let mut inner = telling::Ours::new(&scene.listeners);
        let land = &mut inner.land;
        for (room, &(zone, sector)) in land.rooms.iter().zip(&scene.lies) {
            let room = land.world.room_mut(*room).unwrap();
            room.zone = ZoneNumber(zone);
            room.sector = Coded::from_number(sector);
        }
        for (&id, is) in land.items.iter().zip(&scene.things) {
            let item = land.world.item_mut(id).unwrap();
            item.kind = Coded::from_number(is.kind);
            item.values[2] = is.light;
            match is.decays {
                Some(how) => assert!(decay::begin(id, how, is.timer, &mut land.world)),
                // It only has the hours, as something out of a save.
                None => drop(land.world.perishes_in(id, How::Rots, is.timer)),
            }
        }
        for &(who, leader) in &scene.follows {
            let (who, leader) = (land.characters[who], land.characters[leader]);
            land.world.follow(who, leader).unwrap();
        }
        for (&who, shield) in land.characters.iter().zip(&scene.shields) {
            let (immune, resistant) = shield.flags();
            land.world.effects_mut(who).unwrap().set(unbound(Flags {
                immunity: Immunity {
                    immune,
                    resistant,
                    ..Immunity::default()
                },
                ..Flags::default()
            }));
        }
        Ours {
            scene,
            inner,
            random: Seeded::new(scene.seed),
            heart: Heart::start(NOW),
            lightning: Lightning::default(),
            noted: Vec::new(),
        }
    }

    pub fn hour(&mut self) -> Vec<String> {
        let mut heart = std::mem::replace(&mut self.heart, Heart::start(NOW));
        an_hour(self, &mut heart);
        self.heart = heart;
        self.lines()
    }

    pub fn storm(&mut self, storm: Storm) -> Vec<String> {
        self.world_mut().keeps_peace(storm.peace);
        self.random = Seeded::new(storm.seed);
        let mut lightning = self.lightning;
        lightning.may_strike(storm.sky, self);
        self.lightning = lightning;
        self.lines()
    }

    /// The clock asks the same questions in order through the weather programs.
    pub fn disaster(&mut self, what: Disaster, hour: i64) -> Vec<String> {
        // The extra rooms of the miniature world are holes in the other server.
        let land = &mut self.inner.land;
        let others = land.world.rooms().map(|(room, _)| room);
        let others: Vec<_> = others.filter(|id| !land.rooms.contains(id)).collect();
        for room in others {
            land.world.room_mut(room).unwrap().flags = RoomFlags::NO_TRAVEL_IN;
        }
        let now = UnixTime(crate::calendar::at_hour(hour - 1));
        let mut calendar = Calendar::start(now, &mut Seeded::new(0)).unwrap();
        calendar.disaster_ordered = what.number();
        loop {
            let event = calendar.advance(&mut self.random, |_| false).unwrap();
            match event {
                Hour::Told(told) => self.tell_all(told.line, told.to),
                Hour::Logged(_) => {}
                Hour::Disaster(comes) => {
                    assert_eq!(comes, what);
                    disasters::strike(self, comes);
                }
                Hour::WeatherPrograms(stroke) => {
                    let land = &self.inner.land;
                    for (id, _) in land.world.characters() {
                        let (who, hour) = (land.number(id), stroke.number());
                        self.noted.push(format!("program {who} {hour}"));
                        self.noted.push(format!("program2 {who} {hour}"));
                    }
                    break;
                }
                _ => panic!("a different hour {event:?}"),
            }
        }
        let land = &self.inner.land;
        for (who, &id) in land.characters.iter().enumerate() {
            let room = land
                .world
                .room_of(id)
                .map_or(-1, |r| land.room_number(r) as i64);
            self.noted.push(format!("room {who} {room}"));
        }
        self.lines()
    }

    fn sees(&mut self, event: &str, who: CharacterId) {
        let land = &self.inner.land;
        let room = land.room_number(land.world.room_of(who).unwrap());
        let who = land.number(who);
        self.noted.push(format!("{event} {who} {room}"));
    }

    /// How all is now, and what was read since the last time.
    fn lines(&mut self) -> Vec<String> {
        let mut lines = std::mem::take(&mut self.noted);
        let read = self.inner.happened();
        let land = &self.inner.land;
        for (n, &id) in land.characters.iter().enumerate() {
            let who = land.world.character(id).unwrap();
            let has = |which| who.conditions().of(which);
            lines.push(format!(
                "character {n} {} {} {} {} {} {} {} {} {} {}",
                who.life().hit_points(),
                who.energy().mana(),
                who.energy().movement(),
                who.life().position().number(),
                has(Condition::Drunk),
                has(Condition::Full),
                has(Condition::Quenched),
                land.world.flags_of(id).unwrap().affected.0.cast_signed(),
                land.world
                    .leader(id)
                    .map_or(-1, |leader| land.number(leader) as i64),
                land.world.abilities_of(id).unwrap().constitution(),
            ));
        }
        for (n, &id) in land.items.iter().enumerate() {
            let Some(item) = land.world.item(id) else {
                lines.push(format!("item {n} gone"));
                continue;
            };
            let place = match land.world.place(id) {
                None => "nowhere".to_string(),
                Some(Place::Room(room)) => format!("room {}", land.room_number(room)),
                Some(Place::Carried(who)) => format!("carried {}", land.number(who)),
                Some(Place::Worn(who, slot)) => {
                    format!("worn {} {}", land.number(who), slot.number())
                }
                Some(Place::Inside(around)) => format!("inside {}", land.item_number(around)),
                Some(Place::Lot(_)) => "for sale".to_string(),
            };
            let there = land.world.place(id).into_iter();
            let mut there = there.flat_map(|place| land.world.items_in(place));
            there.find(|other| *other == id);
            let next = there
                .next()
                .map_or(-1, |next| land.item_number(next) as i64);
            let (timer, light) = (item.hours(), item.values[2]);
            lines.push(format!("item {n} {timer} {light} before {next} {place}"));
        }
        for listener in self.scene.listeners.connections.iter().flatten() {
            for event in &read {
                if let Event::Read(who, text) = event
                    && who == listener
                {
                    lines.push(format!("read {who} \"{}\"", hex(text.as_bytes())));
                }
            }
        }
        lines.push(format!("drawn {}", self.random.drawn));
        lines.push(format!("next {}", self.random.number_range(0, 1023)));
        lines
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        self.inner.world()
    }

    fn night(&self, room: RoomId) -> bool {
        self.inner.night(room)
    }
}

impl Connections for Ours<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        self.inner.attention(who)
    }

    fn playing(&self) -> Vec<CharacterId> {
        self.inner.playing()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        self.inner.send(who, text);
    }

    fn watches(&self, who: CharacterId) -> bool {
        self.inner.watches(who)
    }

    fn noticed(&mut self, who: CharacterId, what: Noticed) {
        self.inner.noticed(who, what);
    }

    fn keep(&mut self, line: LogLine<'_>) {
        self.inner.keep(line);
    }
}

impl Chances for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Ours<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.inner.land.world
    }
}

impl Clock for Ours<'_> {
    fn now(&self) -> UnixTime {
        NOW
    }
}

/// Nobody sells anything here.
impl decay::Fading for Ours<'_> {
    fn removed_from_sale(&mut self, _: ItemId) -> bool {
        false
    }
}

impl Sweeps for Ours<'_> {
    fn wake(&mut self, _: ZoneNumber) {}
}

impl Arrives for Ours<'_> {
    fn look(&mut self, who: CharacterId) {
        self.sees("look", who);
    }

    fn die(&mut self, who: CharacterId) {
        self.sees("trap", who);
    }
}

impl recovery::Scene for Ours<'_> {
    fn idles(&mut self, who: CharacterId) {
        let who = self.inner.land.number(who);
        self.noted.push(format!("idles {who}"));
    }
}

impl game::fight::WithoutKiller for Ours<'_> {
    /// They are there again with one hit point, as in the driver.
    fn dies(&mut self, death: Settled) {
        let who = self.inner.land.number(death.who());
        self.noted.push(format!("dies {who}"));
        if death.is_for_the_morgue() {
            self.noted.push(format!("morgue {who}"));
        }
        self.inner.land.world.revive(death);
    }
}
