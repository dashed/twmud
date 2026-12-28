//! The Rust server through the steps of `spec/waking.spock`: a zone that sleeps, and three who want to
//! go there. What a step does there is done here by `game`, and how things are is read from its world.

use game::calendar::{Clock, EPOCH, UnixTime};
use game::channels::log::LogLine;
use game::newcomers::Parts;
use game::pulse::Heart;
use game::random::{Chances, Random};
use game::save::{InFile, Installed};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Pages, Stage};
use game::world::live::player::Player as Saved;
use game::world::live::{CannotEnter, CharacterId, RoomId, Things, Timer, World};
use game::world::number::{RoomNumber, ZoneNumber};
use game::world::template::{self, Files};
use game::zones::reset::Event as Resets;
use game::zones::sweep::Event as Sweeps;
use game::zones::{Event, Going, Zones};
use rules::position::Position;
use serde_json::{Value, json};

use crate::world::Seeded;
use crate::zones::new_player;
use crate::zones::small;

/// The last is a god at the start.
const PLAYERS: [&str; 3] = ["anna", "ben", "zeus"];
/// The zone that can be swept, of [`small::driven`], and one that is always there.
const STAGE: usize = 2;
const QUIET: usize = 1;
/// How often [`Zones::advance`] is asked until its reset is over: one is for the beginning, two for the
/// monster, and then there is nothing more.
const STEPS: i64 = 4;
const STANDING: i8 = Position::Standing as i8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mistake {
    None,
    /// Who wants to come in begins a reset of their own, also when one is on its way.
    BeginsAgain,
    /// The visitor changes to another office instead of leaving it.
    KeepsOffice,
}

pub struct Waking {
    mistake: Mistake,
    world: World,
    zones: Zones,
    heart: Heart<Timer>,
    random: Seeded,
    here: RoomId,
    outside: RoomId,
    players: [CharacterId; 3],
    wants: [bool; 3],
    waits: [bool; 3],
    going: Option<Going>,
    left: i64,
    /// The sweep ended, and the first step of the reset after it came with the same answer.
    came_early: bool,
}

impl Waking {
    pub fn new(mistake: Mistake) -> Waking {
        let mut files = Files::default();
        for (name, bytes) in small::files(&small::driven()) {
            files.insert(name, bytes);
        }
        let loaded = template::load(&files).unwrap_or_else(|e| panic!("{e}"));
        let mut world = World::new(loaded.definitions);
        let room = |zone| world.find_room(RoomNumber(small::room(zone, 0).into()));
        let (here, outside) = (room(STAGE).unwrap(), room(QUIET).unwrap());
        let mut zeus = Saved::default();
        zeus.rank.trust = 9;
        zeus.rank.god.commands = u32::MAX;
        let players = [
            new_player(&mut world, STANDING, false),
            new_player(&mut world, STANDING, false),
            crate::zones::visitor(&mut world, STANDING, zeus),
        ];
        for who in players {
            let _ = world.enter(who, outside).unwrap();
        }
        let mut zones = Zones::new(&world);
        let heart = Heart::start(EPOCH);
        let mut random = Seeded::new(1);
        let start = zones.start();
        let mut parts = Parts::new(&mut world, &heart, &mut random);
        while let Some(event) = zones.advance(&start, &mut parts) {
            drop(event);
        }
        Waking {
            mistake,
            world,
            zones,
            heart,
            random,
            here,
            outside,
            players,
            wants: [false; 3],
            waits: [false; 3],
            going: None,
            left: 0,
            came_early: false,
        }
    }

    /// Whether this step was possible.
    pub fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let who = args.first().map(|name| {
            let place = PLAYERS.iter().position(|one| one == name);
            place.unwrap_or_else(|| panic!("nobody is called {name}"))
        });
        match (action, who) {
            ("wants_in", Some(who)) => self.wants_in(who),
            ("tries", Some(who)) => self.tries(who),
            ("leaves", Some(who)) => self.leaves(who),
            ("becomes_mortal", Some(who)) => self.becomes_mortal(who),
            ("goes_on", None) => self.goes_on(),
            ("clears", None) => self.clears(),
            _ => panic!("no such step: {action} {args:?}"),
        }
    }

    /// A mortal is left in an ordinary room in the stage zone. Either the game
    /// forgot them or they reentered. Count resets and ask whether the zone sleeps.
    /// The separate two-server comparison uses room zero itself.
    pub fn sweeps_around_somebody(reenters: bool) -> (usize, bool) {
        let mut game = Waking::new(Mistake::None);
        assert!(game.wants_in(0) && game.tries(0));
        while game.goes_on() {}
        assert!(game.tries(0) && game.is_in(0) && game.clears());
        let mut told = Vec::new();
        game.sweeps_and_keeps(reenters, &mut told);
        assert!(game.is_in(0));
        let count = |what| told.iter().filter(|told| **told == what).count();
        assert_eq!(count("banishes"), 1);
        let resets = count("begins");
        (resets, game.world.is_asleep(game.zone()))
    }

    fn sweeps_and_keeps(&mut self, reenters: bool, told: &mut Vec<&'static str>) {
        while let Some(event) = self.advance() {
            told.push(match event {
                Event::Sweep(Sweeps::Banishes(_)) => "banishes",
                Event::Reset(Resets::Begins(..)) => "begins",
                _ => "",
            });
            assert!(told.len() < 99, "it goes on for ever: {told:?}");
            match event {
                Event::Sweep(Sweeps::Banishes(who)) if reenters => {
                    // `movement::come_into`
                    let zone = self.zone();
                    let sweep = self.going.take();
                    let (zones, mut parts) = self.zones_and_parts();
                    self.going = zones.visit(zone, &mut parts);
                    self.sweeps_and_keeps(reenters, told);
                    self.going = sweep;
                    let _ = self.world.enter(who, self.here).unwrap();
                }
                Event::Sweep(Sweeps::Banishes(_)) | Event::Reset(_) => {}
                Event::Sweep(event) => self.sweeps(event),
            }
        }
    }

    pub fn state(&self) -> Value {
        let set = |is: &dyn Fn(usize) -> bool| -> Vec<&str> {
            let all = (0..PLAYERS.len()).filter(|who| is(*who));
            all.map(|who| PLAYERS[who]).collect()
        };
        json!({
            "closes": self.closes(),
            "sleeps": self.world.is_asleep(self.zone()),
            "left": self.left,
            "is_in": set(&|who| self.is_in(who)),
            "wants": set(&|who| self.wants[who]),
            "waits": set(&|who| self.waits[who]),
            "gods": set(&|who| self.is_god(who)),
        })
    }

    fn zone(&self) -> ZoneNumber {
        ZoneNumber(STAGE as u16)
    }

    fn closes(&self) -> bool {
        !self.world.is_open(self.zone()) && !self.world.is_asleep(self.zone())
    }

    fn is_in(&self, who: usize) -> bool {
        self.world.room_of(self.players[who]) == Some(self.here)
    }

    fn is_god(&self, who: usize) -> bool {
        let who = self.world.character(self.players[who]).unwrap();
        who.player().unwrap().is_god()
    }

    fn wants_in(&mut self, who: usize) -> bool {
        if self.is_in(who) {
            return false;
        }
        self.wants[who] = true;
        true
    }

    /// As `movement::come_into` does, but others come before the zone is awake.
    fn tries(&mut self, who: usize) -> bool {
        if !self.wants[who] {
            return false;
        }
        match self.world.enter(self.players[who], self.here) {
            Ok(_) => (self.wants[who], self.waits[who]) = (false, false),
            Err(CannotEnter::Gone) => panic!("{} is gone", PLAYERS[who]),
            Err(CannotEnter::Asleep(zone)) => {
                self.waits[who] = true;
                let begins_again = self.mistake == Mistake::BeginsAgain;
                let (zones, mut parts) = self.zones_and_parts();
                self.going = match begins_again {
                    true => Some(zones.reset(zone, &mut parts)),
                    false => zones.visit(zone, &mut parts),
                };
                assert!(self.going.is_some(), "it can be woken");
                if self.left == 0 {
                    self.left = STEPS;
                }
            }
        }
        true
    }

    fn leaves(&mut self, who: usize) -> bool {
        if !self.is_in(who) {
            return false;
        }
        let _ = self.world.enter(self.players[who], self.outside).unwrap();
        true
    }

    /// The model only changes a rank outside the zone or while the zone is open.
    /// The command acts on the same visitor, in the same room.
    fn becomes_mortal(&mut self, who: usize) -> bool {
        let is_open = self.world.is_open(self.zone());
        if !self.is_god(who) || self.is_in(who) && !is_open {
            return false;
        }
        let visitor = self.players[who];
        let room = self.world.room_of(visitor).unwrap();
        let change: &[u8] = match self.mistake {
            Mistake::KeepsOffice => b"init self builder",
            _ => b"init self noposition",
        };
        game::gods::powers::wizset(self, visitor, change);
        assert_eq!(self.world.room_of(visitor), Some(room));
        true
    }

    fn zones_and_parts(&mut self) -> (&mut Zones, Parts<'_, Seeded>) {
        let parts = Parts::new(&mut self.world, &self.heart, &mut self.random);
        (&mut self.zones, parts)
    }

    fn advance(&mut self) -> Option<Event> {
        let going = self.going.take()?;
        let (zones, mut parts) = self.zones_and_parts();
        let event = zones.advance(&going, &mut parts);
        self.going = Some(going);
        event
    }

    fn goes_on(&mut self) -> bool {
        if self.closes() {
            // All of the sweep.
            while self.closes() {
                match self.advance() {
                    Some(Event::Sweep(event)) => self.sweeps(event),
                    Some(Event::Reset(event)) => {
                        self.came_early = matches!(event, Resets::Begins(..))
                    }
                    None => {}
                }
            }
            return true;
        }
        if self.left == 0 {
            return false;
        }
        let is_over = !std::mem::take(&mut self.came_early) && self.advance().is_none();
        self.left = if is_over { 0 } else { (self.left - 1).max(1) };
        true
    }

    fn sweeps(&mut self, event: Sweeps) {
        match event {
            Sweeps::Cleans(_) => {}
            Sweeps::Ends(who) => drop(self.world.extract_character(who, Things::Go).unwrap()),
            Sweeps::Removes(item) => drop(self.world.remove_item(item)),
            Sweeps::Banishes(who) => drop(self.world.enter(who, self.outside).unwrap()),
        }
    }

    /// Its timer goes off, and nobody plays there.
    fn clears(&mut self) -> bool {
        let is_busy = self.left > 0 || self.waits.contains(&true);
        if is_busy || !self.world.is_open(self.zone()) {
            return false;
        }
        let its = |what: &Timer| matches!(what, Timer::Zone(of) if of.zone().0 == STAGE as u16);
        let timer = (0..9).find_map(|_| {
            self.heart.hears(&mut self.world);
            let mut all = self.heart.timers().waiting();
            let timer = all.find(|(_, what)| its(what)).map(|(timer, _)| timer);
            drop(all);
            if timer.is_none() {
                let (zones, mut parts) = self.zones_and_parts();
                zones.hour(&mut parts);
            }
            timer
        });
        let what = self.heart.cancel(timer.expect("it grows too old"));
        let Some(Timer::Zone(waiting)) = what else {
            unreachable!("it is the timer of the zone")
        };
        let (zones, mut parts) = self.zones_and_parts();
        self.going = Some(zones.due(waiting, true, &mut parts));
        true
    }
}

impl View for Waking {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Waking {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Away
    }

    fn playing(&self) -> Vec<CharacterId> {
        Vec::new()
    }

    fn send(&mut self, _: CharacterId, _: &[u8]) {}

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {}

    fn keep(&mut self, _: LogLine<'_>) {}
}

impl Pages for Waking {
    fn page(&mut self, _: CharacterId, _: &[u8]) {}
}

impl Clock for Waking {
    fn now(&self) -> UnixTime {
        crate::world::NOW
    }
}

impl Chances for Waking {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Waking {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl game::player::saving::Saving for Waking {
    fn keeps(&mut self, _: game::player::ToWrite) -> Result<Installed, InFile> {
        Err(InFile::Last)
    }
}
