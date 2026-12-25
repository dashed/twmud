//! Where all things are in a small land, for the commands that move them: what the C++ server says
//! (`drive/things.h`), and the same in the world of `game`.

use game::carrying::{self, Handling, Loot};
use game::commands::CommandNumber;
use game::program::Handled;
use game::random::Random;
use game::sight::View;
use game::slot::Slot;
use game::telling::Making;
use game::world::live::money::Purse;
use game::world::live::{Alms, CharacterId, Condition, ItemId, Place, World};

use game::drinking;

use crate::bank::Visit;
use crate::commands::hex;
use crate::places::NO_SKILL;
use crate::telling::{Event, Ours, Server};

/// What lies in each room, what each character carries, what they wear from the first slot to the last,
/// and what is in each item, each from the first to the last. What is new is -1 minus the first of its
/// values, which for a pile are the coins.
pub type Stores = [Vec<Vec<i64>>; 4];

impl Server {
    /// Whoever plays can be saved from here on, or if it does not work, nobody. In Rust they can from the
    /// beginning, and [`mail::Ours`](crate::mail::Ours) has to be told.
    pub fn has_a_disk(&mut self, works: bool) {
        self.0.tell(&format!("disk {}", i32::from(works)));
    }

    /// The killer takes this out of a corpse, which is an item of the land.
    pub fn loots(&mut self, killer: usize, what: Loot, corpse: usize) -> Vec<Event> {
        let what: &[u8] = match what {
            Loot::Everything => b"all",
            Loot::Gold => b"all.gold-coins",
        };
        self.events(&format!("loots {killer} {} {corpse}", hex(what)))
    }

    pub fn stores(&mut self) -> Stores {
        serde_json::from_str(&self.0.ask("stores")).expect("four lists of lists")
    }
}

/// The words of an item, its four values and what it weighs. None for one that is gone.
pub type Meal = Option<(String, [i32; 4], i32)>;
/// How drunk, full and quenched somebody is, and what they are under: the spell, the hours, what it
/// changes, by how much, and its flags.
pub type Eater = ([i8; 3], Vec<(i16, i16, i8, i64, i64)>);

impl Server {
    /// What happens when somebody types this where a fountain is, and whether that took it.
    pub fn at_a_fountain(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let Visit {
            who,
            command,
            argument,
        } = visit;
        let argument = hex(argument.as_bytes());
        let events = self.events(&format!("fountain {who} {command} {argument}"));
        (events, self.0.ask("served") == "1")
    }

    /// What a god has set for whoever begs there.
    pub fn set_alms(&mut self, alms: Alms) {
        self.0.tell(&format!("alms {} {}", alms.level, alms.gold));
    }

    pub fn experience(&mut self, who: usize) -> i64 {
        let experience = self.0.ask(&format!("learned {who}"));
        experience.parse().expect("a number")
    }

    pub fn meals(&mut self) -> (Vec<Meal>, Vec<Eater>) {
        serde_json::from_str(&self.0.ask("meals")).expect("what there is of each")
    }
}

impl Making for Ours<'_> {
    fn parts(&mut self) -> (&mut World, &mut impl Random) {
        (&mut self.land.world, &mut self.random)
    }
}

/// There are no traps in a land, and no programs of things.
impl carrying::Scene for Ours<'_> {
    fn springs(&mut self, _: CharacterId, _: ItemId) -> bool {
        false
    }
}

impl Handling for Ours<'_> {
    fn handled(&mut self, _: CharacterId, _: ItemId, _: Handled) {}
}

/// No food in a land has a spell.
impl drinking::Scene for Ours<'_> {
    fn begins(&mut self, _: CharacterId, spell: i64, _: ItemId) {
        panic!("a spell in food: {spell}");
    }

    fn lends(&mut self, _: CharacterId, _: u8) {
        panic!("a night of chaos");
    }
}

impl Ours<'_> {
    pub fn at_a_fountain(&mut self, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let (command, argument) = (CommandNumber(visit.command), visit.argument.as_bytes());
        let took = drinking::at_a_fountain(self, who, command, argument);
        (self.happened(), took)
    }

    pub fn set_alms(&mut self, alms: Alms) {
        self.land.world.set_alms(alms);
    }

    pub fn experience(&self, who: usize) -> i64 {
        let is = self.world().character(self.land.characters[who]);
        is.expect("nobody goes").life().experience()
    }

    pub fn meals(&self) -> (Vec<Meal>, Vec<Eater>) {
        let meal = |item: &ItemId| {
            let is = self.world().item(*item)?;
            Some((hex(is.name.as_bytes()), is.values, is.weight()))
        };
        let eater = |who: &CharacterId| {
            let is = self.world().character(*who).expect("nobody goes");
            let feels = [Condition::Drunk, Condition::Full, Condition::Quenched];
            // What binds them to others is a flag in the server, and an effect of no skill here.
            let effects = is.causes().effects().list().iter();
            let under = effects.filter(|(_, effect)| effect.of != NO_SKILL);
            let under = under.map(|(_, effect)| {
                let change = effect.change;
                (effect.of, effect.left, change.on, change.by, change.flags)
            });
            (
                feels.map(|which| is.conditions().of(which)),
                under.collect(),
            )
        };
        let (items, people) = (self.land.items.iter(), self.land.characters.iter());
        (items.map(meal).collect(), people.map(eater).collect())
    }

    pub fn loots(&mut self, killer: usize, what: Loot, corpse: usize) -> Vec<Event> {
        let (killer, corpse) = (self.land.characters[killer], self.land.items[corpse]);
        carrying::loots(self, killer, what, corpse);
        self.happened()
    }

    pub fn stores(&self) -> Stores {
        let world = self.world();
        let which = |item: ItemId| {
            let known = self.land.items.iter().position(|one| *one == item);
            let coins = || {
                let first = || world.item(item).expect("it is there").values[0].into();
                -1 - world.gold_in(Purse::Pile(item)).unwrap_or_else(first)
            };
            known.map_or_else(coins, |n| n as i64)
        };
        let all = |place| world.items_in(place).map(which).collect::<Vec<_>>();
        let (rooms, characters) = (self.land.rooms.iter(), self.land.characters.iter());
        let worn = |who: &CharacterId| {
            let worn = Slot::ALL.iter().filter_map(|slot| world.worn(*who, *slot));
            worn.map(which).collect()
        };
        [
            rooms.map(|room| all(Place::Room(*room))).collect(),
            characters
                .clone()
                .map(|who| all(Place::Carried(*who)))
                .collect(),
            characters.map(worn).collect(),
            self.land
                .items
                .iter()
                .map(|item| all(Place::Inside(*item)))
                .collect(),
        ]
    }
}
