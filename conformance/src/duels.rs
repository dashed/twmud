//! Who may attack whom in a small land, in the C++ server (`drive/duels.c`) and in `game`.

use std::path::Path;

use game::program::{Owner, Value};
use game::world::live::{CannotAttack, Duels, Guild};
use game::world::text::Text;

use crate::commands::hex;
use crate::drive::Program;
use crate::land::{Land, Ours};

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub land: Land,
    /// Who follows whom.
    pub follows: Vec<(usize, usize)>,
    /// What the gods have set: `PKILLABLE`.
    pub setting: i32,
    /// The numbers of the guilds that there are, of [`GUILDS`].
    pub guilds: Vec<i32>,
    /// The value of the variable `ctf_team` of some of them.
    pub teams: Vec<(usize, Membership)>,
    /// An empty room the gods remove after the programs have named their teams.
    pub remove: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum Membership {
    Number(i64),
    Colour(&'static str),
    Character(usize),
    Item(usize),
    Room(usize),
}

/// The numbers that a guild can have.
pub const GUILDS: std::ops::RangeInclusive<i32> = 1..=25;

/// All guilds that there can be.
pub fn all_guilds() -> impl Iterator<Item = Guild> {
    GUILDS.map(|number| Guild::from_number(number).expect("a number of a guild"))
}

/// What a guild is called in a scene.
pub fn name_of(guild: Guild) -> Text {
    format!("G{}", guild.number()).as_str().into()
}

pub struct Server(Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    pub fn lay_out(&mut self, scene: &Scene) {
        let mut requests = scene.land.requests();
        for (who, leader) in &scene.follows {
            requests.push(format!("follow {who} {leader}"));
        }
        for guild in GUILDS {
            let is_there = i32::from(scene.guilds.contains(&guild));
            requests.push(format!("guild {guild} {is_there}"));
        }
        for (who, team) in &scene.teams {
            requests.push(match team {
                Membership::Number(n) => format!("team {who} {n}"),
                Membership::Colour(colour) => format!("colour {who} {}", hex(colour.as_bytes())),
                Membership::Character(id) => format!("team_of {who} character {id}"),
                Membership::Item(id) => format!("team_of {who} item {id}"),
                Membership::Room(id) => format!("team_of {who} room {id}"),
            });
        }
        if let Some(room) = scene.remove {
            requests.push(format!("remove {room}"));
        }
        requests.push(format!("set {}", scene.setting));
        self.0.tell_all(&requests);
    }

    /// Whether this one may attack each of them.
    pub fn may_attack(&mut self, who: usize) -> Vec<bool> {
        let answer = self.0.ask(&format!("may {who}"));
        answer.chars().map(|may| may == '1').collect()
    }
}

/// Whether each of them may attack each of them, by `game`.
pub fn ours(scene: &Scene) -> Vec<Vec<Result<(), CannotAttack>>> {
    let mut ours = Ours::new(&scene.land);
    let world = &mut ours.world;
    for (who, leader) in &scene.follows {
        let [who, leader] = [who, leader].map(|n| ours.characters[*n]);
        world.follow(who, leader).expect("there is no circle");
    }
    for guild in &scene.guilds {
        let guild = Guild::from_number(*guild).unwrap();
        world.found_guild(guild, name_of(guild));
    }
    world.allow_duels(Duels::from_number(scene.setting));
    let all = &ours.characters;
    for (who, team) in &scene.teams {
        let value = match team {
            Membership::Number(n) => Value::Number(*n),
            Membership::Colour(colour) => Value::text(colour.as_bytes()),
            Membership::Character(id) => Value::Character(Some(ours.characters[*id])),
            Membership::Item(id) => Value::Item(Some(ours.items[*id])),
            Membership::Room(id) => Value::Room(Some(ours.rooms[*id])),
        };
        world.leaves_variable(Owner::Character(all[*who]), b"ctf_team", value);
    }
    if let Some(room) = scene.remove {
        world.remove_room(ours.rooms[room]).expect("an empty room");
    }
    let of = |who| {
        all.iter()
            .map(|whom| world.may_attack(who, *whom))
            .collect()
    };
    all.iter().map(|who| of(*who)).collect()
}
