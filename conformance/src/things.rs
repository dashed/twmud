//! Where all things are in a small land, for the commands that move them: what the C++ server says
//! (`drive/things.h`), and the same in the world of `game`.

use game::carrying::{self, Handling, Loot};
use game::commands::CommandNumber;
use game::decay::How;
use game::giving::{self, Gift};
use game::newcomers::{Making, Parts};
use game::program::Handled;
use game::pulse::Heart;
use game::random::Random;
use game::sight::View;
use game::slot::Slot;
use game::spells::working::Goal;
use game::spells::{LetsOut, Unleashed};
use game::world::live::money::Purse;
use game::world::live::{Alms, CharacterId, Condition, ItemId, Place, Timer};

use game::drinking;

use crate::bank::Visit;
use crate::commands::hex;
use crate::places::NO_SKILL;
use crate::telling::{Event, Ours, Server};
use crate::world::parts;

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

    /// From here on the spells that are in [food](FOR_MEALS) are only told.
    pub fn is_quiet(&mut self) {
        self.0.tell("quiet");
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

/// What somebody carries, from the first to the last: its name, how many hours it has, and whether it fades
/// then.
pub type Lent = Vec<(String, i32, bool)>;
/// The spells that food may have in it, besides numbers that are none.
pub const FOR_MEALS: [i64; 3] = [3, 16, 28];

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

    /// A night of chaos begins, or is over.
    pub fn set_chaos(&mut self, is_on: bool) {
        self.0.tell(&format!("chaos {}", u8::from(is_on)));
    }

    pub fn lent(&mut self, who: usize) -> Lent {
        serde_json::from_str(&self.0.ask(&format!("lent {who}"))).expect("three of each")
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
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.land.world, &mut self.random)
    }
}

/// There are no traps in a land, and no programs of things.
impl carrying::Scene for Ours<'_> {
    fn springs(&mut self, _: CharacterId, _: ItemId) -> bool {
        false
    }
}

impl giving::Scene for Ours<'_> {
    fn has_got(&mut self, _: CharacterId, _: CharacterId, _: Gift) {}
}

impl Handling for Ours<'_> {
    fn handled(&mut self, _: CharacterId, _: ItemId, _: Handled) {}
}

/// What the spells in food do is a matter of their own. Here it is only told that they go off.
impl LetsOut for Ours<'_> {
    fn lets_out(&mut self, spell: Unleashed) {
        let working = spell.working();
        let who = self.land.number(working.caster);
        assert_eq!(working.on, Some(Goal::Somebody(working.caster)));
        self.events.push(Event::LetsOut {
            who,
            level: working.level,
            source: working.source as i32,
            spell: working.spell.number(),
        });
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

    pub fn set_chaos(&mut self, is_on: bool) {
        self.land.world.set_chaos(is_on);
    }

    /// The timers of all that was lent are those of one heart, which is of no use after this.
    pub fn lent(&mut self, who: usize, heart: &mut Heart<Timer>) -> Lent {
        let world = &mut self.land.world;
        heart.hears(world);
        let fades = |item: ItemId| {
            let is_its =
                |what: &Timer| matches!(what, Timer::Decay(decays) if decays.item() == item);
            let timers = heart.timers().waiting();
            let timers = timers.filter(|(_, what)| is_its(what)).count();
            let how = world.item(item).and_then(|item| item.perishes());
            (timers, how) == (1, Some(How::Fades))
        };
        let carried = world.items_in(Place::Carried(self.land.characters[who]));
        let is = carried.map(|item| {
            let is = world.item(item).expect("it is carried");
            (
                hex(is.short_description.as_bytes()),
                is.hours(),
                fades(item),
            )
        });
        is.collect()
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
