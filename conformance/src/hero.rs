//! The emperor who hands out the ring of the hero, and the ring itself, in a small land: what the C++ server
//! does (`drive/hero.h`), and the same in the world of `game`.

use game::commands::CommandNumber;
use game::hero_ring;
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

impl Server {
    /// After [`Server::stocks`], which forgets all things: each is there, and of the kind that the scene
    /// says.
    pub fn knows_kinds(&mut self, scene: &Scene) {
        for (n, item) in scene.land.items.iter().enumerate() {
            let kind = item.of.unwrap_or(-1);
            self.0.tell(&format!("of_kind {n} {kind}"));
        }
    }

    /// What happens, and whether it was taken.
    pub fn asks_for_the_ring(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let emperor = visit.emperor.map_or(-1, |emperor| emperor as i32);
        let argument = hex(visit.argument.as_bytes());
        let request = format!("ring {emperor} {} {} {argument}", visit.who, visit.command);
        let events = self.events(&request);
        (events, self.0.ask("served") == "1")
    }

    pub fn powers(&mut self) -> Powers {
        serde_json::from_str(&self.0.ask("powers")).expect("four numbers for each")
    }
}

impl Ours<'_> {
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
