//! The emperor who hands out the ring of the hero, the ring itself, and the wraith who fetches it, in a small land: what the C++ server
//! does (`drive/hero.h`), and the same in the world of `game`.

pub mod training;

use game::commands::CommandNumber;
use game::hero_ring;
use game::monsters::{Procedure, wraiths};
use game::sight::View;
use game::world::live::CharacterId;

use crate::commands::hex;
use crate::telling::{Event, Ours, Scene, Server};

/// Somebody types the command with this number, and this behind it.
#[derive(Clone, Debug)]
pub struct Visit {
    /// The emperor, if it is to him, and none if it is to a ring.
    pub emperor: Option<usize>,
    pub who: usize,
    pub command: u16,
    pub argument: String,
}

/// The hit points, the mana, the movement and the experience of each character.
pub type Powers = Vec<[i64; 4]>;

/// Of everybody, the room, or -1, and the position.
pub type Whereabouts = Vec<[i32; 2]>;

impl Server {
    pub fn torments(&mut self, owner: usize, who: usize, command: u16) -> bool {
        self.0.ask(&format!("torment {owner} {who} {command}")) == "1"
    }

    pub fn may_bar(&mut self, who: usize, guard: usize, number: u16) -> (Vec<Event>, bool) {
        let events = self.events(&format!("bar {who} {guard} {number}"));
        (events, self.0.ask("served") == "1")
    }

    pub fn in_the_saddle(&mut self) -> Vec<[i32; 2]> {
        serde_json::from_str(&self.0.ask("saddle")).expect("mounts and riders")
    }

    /// After [`Server::stocks`], which forgets all things: each is there, and of the kind that the scene
    /// says.
    pub fn knows_kinds(&mut self, scene: &Scene) {
        for (n, item) in scene.land.items.iter().enumerate() {
            let kind = item.of.unwrap_or(-1);
            self.0.tell(&format!("of_kind {n} {kind}"));
        }
    }

    /// One offer to Mallune's avatar, including which command was typed.
    pub fn offers(
        &mut self,
        avatar: usize,
        who: usize,
        command: u16,
        argument: &[u8],
    ) -> (Vec<Event>, bool) {
        let argument = hex(argument);
        let events = self.events(&format!("offer {avatar} {who} {command} {argument}"));
        (events, self.0.ask("served") == "1")
    }

    /// What happens, and whether it was taken.
    pub fn asks_for_the_ring(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let emperor = visit.emperor.map_or(-1, |emperor| emperor as i32);
        let argument = hex(visit.argument.as_bytes());
        let request = format!("ring {emperor} {} {} {argument}", visit.who, visit.command);
        let events = self.events(&request);
        (events, self.0.ask("served") == "1")
    }

    /// The same for a turn of the wraith, who is this character.
    pub fn lets_hunt(&mut self, wraith: usize) -> (Vec<Event>, bool) {
        let events = self.events(&format!("wraith {wraith}"));
        (events, self.0.ask("served") == "1")
    }

    /// The address itself never leaves the server.
    pub fn remembers(&mut self, wraith: usize) -> bool {
        self.0.ask(&format!("remembers {wraith}")) == "1"
    }

    pub fn whereabouts(&mut self) -> Whereabouts {
        serde_json::from_str(&self.0.ask("whereabouts")).expect("two numbers for each")
    }

    pub fn powers(&mut self) -> Powers {
        serde_json::from_str(&self.0.ask("powers")).expect("four numbers for each")
    }
}

impl Ours<'_> {
    pub fn may_bar(&mut self, who: usize, number: u16) -> (Vec<Event>, bool) {
        let who = self.land.characters[who];
        let took = game::monsters::blockers::command(self, who, CommandNumber(number));
        (self.happened(), took)
    }

    pub fn in_the_saddle(&self) -> Vec<[i32; 2]> {
        let number = |who| self.land.number(who) as i32;
        let world = self.world();
        let about = |who: &CharacterId| {
            [world.mount(*who), world.rider(*who)].map(|id| id.map_or(-1, number))
        };
        self.land.characters.iter().map(about).collect()
    }

    pub fn asks_for_the_ring(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let command = CommandNumber(visit.command);
        let took = match visit.emperor {
            Some(emperor) => {
                let emperor = self.land.characters[emperor];
                hero_ring::emperor(self, emperor, who, command)
            }
            None => hero_ring::ring(self, who, command, visit.argument.as_bytes()),
        };
        (self.happened(), took)
    }

    pub fn lets_hunt(&mut self, wraith: usize) -> (Vec<Event>, bool) {
        let did = wraiths::in_peace(self, self.land.characters[wraith]);
        let is_all = matches!(did, Ok(Procedure::Everything(_)));
        (self.happened(), is_all)
    }

    pub fn whereabouts(&self) -> Whereabouts {
        let world = self.world();
        let place = |who: &CharacterId| {
            let room = world.room_of(*who);
            let place = self.land.rooms.iter().position(|one| Some(*one) == room);
            let is = world.character(*who).expect("they are there");
            let position = is.life().position().number();
            [place.map_or(-1, |place| place as i32), position.into()]
        };
        self.land.characters.iter().map(place).collect()
    }

    pub fn powers(&self) -> Powers {
        let powers = |who: &CharacterId| {
            let is = self.world().character(*who).expect("they are there");
            let (life, energy) = (is.life(), is.energy());
            let left = [energy.mana(), energy.movement()].map(i64::from);
            [
                life.hit_points().into(),
                left[0],
                left[1],
                life.experience(),
            ]
        };
        self.land.characters.iter().map(powers).collect()
    }
}
