//! What a reset does in `game`, in the words of `drive/zones.c`: what the two print must be the
//! same, line for line.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use game::calendar::UnixTime;
use game::class::{Class, Levels};
use game::effects::change::Flags;
use game::pulse::timers::Due;
use game::pulse::{Event, Heart, Phase};
use game::random::Random;
use game::sounds::{self, Heard, Sounding, Source};
use game::world::code::Coded;
use game::world::flags::{AffectFlags, DoorFlags};
use game::world::live::player::Player as Saved;
use game::world::live::{
    CharacterId, Dislikes, Item, Kind, Life, Place, RoomId, Slot, Things, World,
};
use game::world::making::{self, Rolled};
use game::world::number::{Direction, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::Definitions;
use game::world::text::Text;
use game::zones::reset::{self, Start};
use game::zones::{self, Going, Shown, Waiting, Zones, sweep};

use rules::position::Position;

use crate::places::unbound;
use crate::session::login;
use crate::shapes::a_warrior_in;
use crate::world::{NOW, Seeded};

pub mod small;

/// As the driver prints it: as it is.
fn text(text: &Text) -> Cow<'_, str> {
    String::from_utf8_lossy(text.as_bytes())
}

/// `print_item` in the driver.
pub fn item(item: &Item) -> String {
    let values: String = item.values.iter().map(|v| format!("{v} ")).collect();
    let effects = item.effects.iter();
    let effects: String = effects.map(|e| format!("{}:{} ", e.on, e.by)).collect();
    format!(
        "item {}|{}|{}|{}|{values}|{}|{}|{effects}",
        item.number(),
        text(&item.short_description),
        text(&item.name),
        item.flags.0,
        item.level,
        item.beat,
    )
}

/// What a test asks of both. The head of `drive/zones.c` says what each does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Time(i64),
    Start,
    Reset(ZoneNumber),
    Beat(u32),
    /// An hour begins, and nothing else happens in it.
    Hour,
    /// The timer of this zone goes off now, whenever it is due.
    Fire(ZoneNumber),
    Player {
        who: usize,
        room: RoomNumber,
        god: bool,
    },
    Idle(usize),
    /// Somebody new comes there, who can hear or not.
    Listener {
        who: usize,
        room: RoomNumber,
        shape: Shape,
        silenced: bool,
        /// As its number, as a file can have another.
        position: i8,
    },
    /// Who comes so many places behind the first in the room.
    Gone(RoomNumber, usize),
    /// What lies so many places behind the first in the room.
    Used(RoomNumber, usize),
    Door(RoomNumber, Direction, DoorFlags),
    Zones,
    State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Player,
    Monster,
    /// A player who looks like a monster, and is one for many things.
    PlayerAsMonster,
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Step::Time(time) => write!(f, "time {time}"),
            Step::Start => write!(f, "start"),
            Step::Reset(zone) => write!(f, "reset {}", zone.0),
            Step::Beat(pulses) => write!(f, "beat {pulses}"),
            Step::Hour => write!(f, "hour"),
            Step::Fire(zone) => write!(f, "fire {}", zone.0),
            Step::Player { who, room, god } => {
                write!(f, "player {who} {room} {}", i32::from(god))
            }
            Step::Idle(who) => write!(f, "idle {who}"),
            Step::Listener {
                who,
                room,
                shape,
                silenced,
                position,
            } => {
                let (shape, silenced) = (shape as i32, i32::from(silenced));
                write!(f, "listener {who} {room} {shape} {silenced} {position}")
            }
            Step::Gone(room, nth) => write!(f, "gone {room} {nth}"),
            Step::Used(room, nth) => write!(f, "used {room} {nth}"),
            Step::Door(room, exit, flags) => {
                write!(f, "door {room} {} {}", exit.number(), flags.0)
            }
            Step::Zones => write!(f, "zones"),
            Step::State => write!(f, "state"),
        }
    }
}

struct Player {
    is: CharacterId,
    connected: bool,
    god: bool,
}

/// What a timer is for here.
enum Timer {
    Zone(Waiting),
    Sound(Sounding),
}

impl From<Waiting> for Timer {
    fn from(waiting: Waiting) -> Timer {
        Timer::Zone(waiting)
    }
}

impl From<Sounding> for Timer {
    fn from(sounding: Sounding) -> Timer {
        Timer::Sound(sounding)
    }
}

fn is_there(world: &World, timer: &Timer) -> bool {
    match timer {
        Timer::Zone(_) => true,
        Timer::Sound(sounding) => sounding.source().is_there(world),
    }
}

/// Something wrong in what has the zones, for a test that must notice it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    None,
    /// Nobody looks whether somebody plays in a zone that is due.
    LooksForNobody,
    /// Nobody asks for a reset before a mortal goes into a zone that was swept.
    OpensNothing,
    /// Whoever begins something takes one step of it, and leaves the rest.
    StopsHalfway,
}

/// A game in which nothing happens but what zones do, and what a [`Step`] says.
pub struct Game {
    pub mistake: Mistake,
    pub world: World,
    pub zones: Zones,
    heart: Heart<Timer>,
    random: Seeded,
    now: UnixTime,
    players: BTreeMap<usize, Player>,
    noted: Vec<String>,
}

impl Game {
    /// After `load` in the driver.
    pub fn new(definitions: Definitions, seed: u64) -> Game {
        let world = World::new(definitions);
        let now = UnixTime(1);
        Game {
            mistake: Mistake::None,
            zones: Zones::new(&world),
            world,
            heart: Heart::start(now),
            random: Seeded::new(seed),
            now,
            players: BTreeMap::new(),
            noted: Vec::new(),
        }
    }

    /// What the driver prints for this.
    pub fn does(&mut self, step: Step) -> Vec<String> {
        match step {
            Step::Time(time) => self.now = UnixTime(time),
            Step::Start => {
                let going = self.zones.start();
                self.goes_on(going);
            }
            Step::Reset(zone) => {
                let (world, random) = (&self.world, &mut self.random);
                let reset = self.zones.reset(zone, world, &self.heart, random);
                self.goes_on(reset);
            }
            Step::Beat(pulses) => (0..pulses).for_each(|_| self.beat()),
            Step::Hour => self.hour(),
            Step::Fire(zone) => {
                let its = |what: &Timer| matches!(what, Timer::Zone(of) if of.zone() == zone);
                let timer = {
                    let mut all = self.heart.timers().waiting();
                    all.find(|(_, what)| its(what)).map(|(timer, _)| timer)
                };
                let what = timer.and_then(|timer| self.heart.cancel(timer));
                if let Some(Timer::Zone(waiting)) = what {
                    self.due(waiting);
                }
            }
            Step::Player { who, room, god } => self.player(who, room, god),
            Step::Idle(who) => {
                if let Some(player) = self.players.get_mut(&who) {
                    player.connected = false;
                }
            }
            Step::Listener {
                who,
                room,
                shape,
                silenced,
                position,
            } => {
                let is = match shape {
                    Shape::Player => self.new_player(position),
                    _ => self.new_shape(position, shape == Shape::PlayerAsMonster),
                };
                if silenced {
                    self.world
                        .effects_mut(is)
                        .unwrap()
                        .set(unbound(Flags::affected(AffectFlags::SILENCE)));
                }
                let (connected, god) = (true, false);
                self.players.insert(who, Player { is, connected, god });
                let _ = self.world.enter(is, self.room(room)).unwrap();
            }
            Step::Gone(room, nth) => {
                let room = self.room(room);
                let who = self.world.people(room).nth(nth);
                if let Some(who) = who.filter(|who| self.monster(*who).is_some()) {
                    self.ends(who);
                }
            }
            Step::Used(room, nth) => {
                let lies = Place::Room(self.room(room));
                let item = self.world.items_in(lies).nth(nth);
                item.and_then(|item| self.world.remove_item(item));
            }
            Step::Door(room, exit, flags) => {
                let room = self.room(room);
                let room = self.world.room_mut(room).unwrap();
                room.exits[exit].as_mut().unwrap().flags = flags;
            }
            Step::Zones => self.noted = self.zones(),
            Step::State => {
                self.noted = self.state();
                let next = self.random.number_range(0, 1023);
                self.noted.push(format!("next {next}"));
            }
        }
        std::mem::take(&mut self.noted)
    }

    fn room(&self, number: RoomNumber) -> RoomId {
        let room = self.world.find_room(number);
        room.unwrap_or_else(|| panic!("there is no room {number}"))
    }

    fn monster(&self, who: CharacterId) -> Option<MonsterNumber> {
        match self.world.character(who)?.kind() {
            Kind::Monster(number) => Some(number),
            Kind::Player => None,
        }
    }

    fn note(&mut self, what: impl fmt::Display) {
        self.noted.push(format!("{what} @{}", self.random.drawn));
    }

    // ---- What whoever has the zones does with what they say ----

    fn beat(&mut self) {
        self.heart.begin(self.now);
        while let Some(event) = self.heart.advance(|timer| is_there(&self.world, timer)) {
            let (world, heart, random) = (&self.world, &mut self.heart, &mut self.random);
            match event {
                Event::Timer { what, .. } => match what {
                    Timer::Zone(waiting) => self.due(waiting),
                    Timer::Sound(sounding) => {
                        let heard = sounds::due(sounding, world, heart, random);
                        self.hear(heard);
                    }
                },
                Event::Phase(Phase::Zones) => self.hour(),
                Event::Phase(_) => {}
            }
        }
    }

    fn hour(&mut self) {
        let (world, random) = (&self.world, &mut self.random);
        self.zones.hour(world, &mut self.heart, random);
    }

    fn hear(&mut self, heard: Vec<Heard>) {
        for Heard { by, text } in heard {
            let who = self.players.iter().find(|(_, player)| player.is == by);
            let text = text.iter().map(|&byte| match byte {
                b' '..=b'~' => char::from(byte),
                _ => '/',
            });
            let line = format!("hears {} {}", who.unwrap().0, text.collect::<String>());
            self.noted.push(line);
        }
    }

    fn due(&mut self, waiting: Waiting) {
        let zone = waiting.zone();
        let plays = |who| self.players.values().any(|p| p.is == who && p.connected);
        let empty = !self.world.players_in(zone).any(plays);
        let empty = empty || self.mistake == Mistake::LooksForNobody;
        let (world, heart, random) = (&self.world, &mut self.heart, &mut self.random);
        let going = self.zones.due(waiting, empty, world, heart, random);
        self.goes_on(going);
    }

    fn player(&mut self, who: usize, room: RoomNumber, god: bool) {
        let room = self.room(room);
        let before = self.players.get(&who).map(|player| player.is);
        let is = before.unwrap_or_else(|| self.new_player(Position::Standing as i8));
        let connected = true;
        self.players.insert(who, Player { is, connected, god });
        self.world.leave(is);
        self.enters(is, room);
    }

    /// Nothing makes a player yet, so this is a monster that becomes one.
    fn new_player(&mut self, position: i8) -> CharacterId {
        let kind = self.world.monster_kinds().iter().next().unwrap();
        let random = &mut Seeded::new(0);
        let (_, mut somebody) = making::monster(kind, Rolled::new(kind, random), NOW, random);
        let hit_points = somebody.life.hit_points();
        somebody.life = Life::new(
            hit_points,
            Coded::from_number(position),
            0,
            Levels::one(Class::Warrior, 1),
        );
        self.world
            .enter_player(login("Somebody"), somebody, Saved::default())
    }

    fn new_shape(&mut self, position: i8, is_player: bool) -> CharacterId {
        let kind = self.world.monster_kinds().iter().next().unwrap().number;
        let who = self.world.new_monster(kind, NOW, &mut self.random).unwrap();
        let position = Coded::from_number(position).known().unwrap();
        assert!(self.world.take_position(who, position));
        if is_player {
            a_warrior_in(&mut self.world, who, 1);
        }
        who
    }

    fn enters(&mut self, who: CharacterId, room: RoomId) {
        let god = self.players.values().any(|p| p.is == who && p.god);
        let zone = self.world.room(room).unwrap().zone;
        if !god && self.mistake != Mistake::OpensNothing {
            let (world, random) = (&self.world, &mut self.random);
            if let Some(reset) = self.zones.visit(zone, world, &self.heart, random) {
                self.goes_on(reset);
            }
        }
        let _ = self.world.enter(who, room).unwrap();
    }

    fn goes_on(&mut self, going: Going) {
        loop {
            let (world, heart) = (&mut self.world, &mut self.heart);
            match self.zones.advance(&going, world, heart, &mut self.random) {
                None => return,
                Some(zones::Event::Reset(reset::Event::Begins(zone, start))) => {
                    let first = i32::from(start == Start::First);
                    self.noted.push(format!("reset {} {first}", zone.0));
                }
                Some(zones::Event::Reset(event)) => self.note(self.in_words(&event)),
                Some(zones::Event::Sweep(event)) => self.sweeps(event),
            }
            if self.mistake == Mistake::StopsHalfway {
                return;
            }
        }
    }

    fn in_words(&self, event: &reset::Event) -> String {
        let kind = |who| self.monster(who).unwrap();
        let item = |item| self.world.item(item).unwrap().number();
        match event {
            reset::Event::Begins(..) => unreachable!("it has a line of its own"),
            reset::Event::Made(who) => format!("made {}", kind(*who)),
            reset::Event::Arrived(who, _) => {
                let room = self.world.room_of(*who).unwrap();
                format!("arrived {}", self.world.room(room).unwrap().number())
            }
            reset::Event::Follows { leader, .. } => format!("follows {}", kind(*leader)),
            reset::Event::Worn { slot, item: it, .. } => {
                format!("worn {} {}", item(*it), slot.number())
            }
            reset::Event::Zapped { item: it, .. } => format!("zapped {}", item(*it)),
            reset::Event::Complaint(complaint) => format!("log {complaint}"),
        }
    }

    fn sweeps(&mut self, event: sweep::Event) {
        match event {
            sweep::Event::Cleans(room) => {
                let room = self.world.room(room).unwrap().number();
                self.note(format_args!("cleans {room}"));
            }
            sweep::Event::Ends(who) => {
                self.note(format_args!("ends {}", self.monster(who).unwrap()));
                self.ends(who);
            }
            sweep::Event::Removes(item) => {
                let number = self.world.item(item).unwrap().number();
                self.note(format_args!("removes {number}"));
                self.world.remove_item(item);
            }
            sweep::Event::Banishes(who) => {
                self.note("log clean_one_room: Sending character to the void");
                self.note("banishes");
                let void = self.room(RoomNumber(0));
                self.world.leave(who);
                self.enters(who, void);
            }
        }
    }

    /// `extract_char`.
    fn ends(&mut self, who: CharacterId) {
        let things = Things::Go;
        let _ = self.world.extract_character(who, things).unwrap();
    }

    // ---- What there is, as the driver prints it ----

    fn zones(&self) -> Vec<String> {
        let line = |(zone, shown): (ZoneNumber, Shown)| {
            let (age, swept) = (shown.age.unwrap_or(-1), i32::from(shown.is_swept));
            format!("zone {} {age} {swept} {}", zone.0, shown.cycle.0)
        };
        self.zones.show().map(line).collect()
    }

    fn state(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for (id, room) in self.world.rooms() {
            let exits = Direction::ALL.into_iter().filter_map(|exit| {
                let door = room.exits[exit].as_ref()?;
                Some(format!(" {}:{}", exit.number(), door.flags.0))
            });
            lines.push(format!(
                "room {}{}",
                room.number(),
                exits.collect::<String>()
            ));
            for who in self.world.people(id) {
                self.print_somebody(who, &mut lines);
            }
            self.print_items("here", Place::Room(id), &mut lines);
        }
        for (timer, what) in self.heart.timers().waiting() {
            let Due::Pulse(tick) = timer.due() else {
                continue;
            };
            if !is_there(&self.world, what) {
                continue;
            }
            let what = match what {
                Timer::Zone(waiting) => format!("zone {}", waiting.zone().0),
                Timer::Sound(sounding) => match sounding.source() {
                    Source::Monster(who) => format!("monster {}", self.monster(who).unwrap()),
                    Source::Item(item) => {
                        format!("item {}", self.world.item(item).unwrap().number())
                    }
                },
            };
            lines.push(format!("timer {} {what}", tick.of_the_hour().number()));
        }
        lines
    }

    fn print_somebody(&self, who: CharacterId, lines: &mut Vec<String>) {
        let Some(kind) = self.monster(who) else {
            lines.push("player".to_owned());
            return;
        };
        let one = self.world.character(who).unwrap();
        let flags = self.world.flags_of(who).unwrap();
        let leader = self
            .world
            .leader(who)
            .and_then(|leader| self.monster(leader));
        lines.push(format!(
            "monster {kind}|{}|{}|{}|{}|{}|{}|{}|{}|",
            self.world.money(who).unwrap().in_hand(),
            one.life().experience(),
            one.traits().beat,
            one.traits().flags.0,
            i32::from(flags.affected.has(AffectFlags::CHARM)),
            leader.map_or(-1, |leader| i64::from(leader.0)),
            dislikes(one.feelings().hates()),
            dislikes(one.feelings().fears()),
        ));
        for slot in (0..).map_while(Slot::from_number) {
            let place = Place::Worn(who, slot);
            self.print_items(&format!("{} worn", slot.number()), place, lines);
        }
        self.print_items("carried", Place::Carried(who), lines);
    }

    fn print_items(&self, place_name: &str, place: Place, lines: &mut Vec<String>) {
        for id in self.world.items_in(place) {
            lines.push(format!(
                "{place_name} {}",
                item(&self.world.item_as_saved(id).unwrap())
            ));
            let before = lines.len();
            self.print_items("in it", Place::Inside(id), lines);
            if lines.len() > before {
                lines.push("out".to_owned());
            }
        }
    }
}

/// `print_dislikes` in the driver, without the bar behind it.
fn dislikes(them: &Dislikes) -> String {
    let all = [
        ("sex", them.sex),
        ("race", them.race),
        ("class", them.class.map(i32::from)),
        ("evil", them.evil),
        ("good", them.good),
        ("kind", them.kind),
    ];
    let one = |(what, which): (&str, Option<i32>)| Some(format!("{what} {} ", which?));
    all.into_iter().filter_map(one).collect()
}
