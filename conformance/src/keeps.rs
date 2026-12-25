//! The keeps of the clans in a small land: what the C++ server does (`drive/keeps.h`), and the same in the
//! world of `game`.

use game::clans;
use game::commands::CommandNumber;
use game::newcomers::Gives;
use game::sight::View;
use game::world::live::money::Purse;
use game::world::live::{CharacterId, ItemId, Place};
use game::world::making::{exact_item, varied_item};
use game::world::number::ItemNumber;
use game::world::text::Text;

use crate::bank::Visit;
use crate::commands::{hex, unhex};
use crate::telling::{Event, Ours, Server};

/// What stands in the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Altar = 0,
    /// The shop that gives a thing other words.
    Names = 1,
    Forger = 2,
}

/// Of each character the alignment, the coins in hand and in the bank, and the experience, and of each
/// thing the words that mean it, its name, and how it lies there.
pub type State = (Vec<[i64; 4]>, Vec<[Text; 3]>);

/// Something that somebody carries, and all that the forger decides about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forged {
    pub kind: i32,
    pub words: Text,
    pub name: Text,
    pub cost: i32,
    pub rent: i32,
    pub weight: i32,
    pub level: i64,
    pub flags: u64,
    pub encumbrance: i64,
    pub values: [i32; 4],
    pub effects: [(i16, i64); 5],
}

/// For each character the coins in hand and what they carry, and the kinds of what lies in the room.
pub type Forge = (Vec<(i64, Vec<Forged>)>, Vec<i32>);

impl Server {
    pub fn lies(&mut self, kind: i32) {
        self.0.tell(&format!("lies {kind}"));
    }

    pub fn state_of_forge(&mut self) -> Forge {
        type Row = (
            i32,
            String,
            String,
            i32,
            i32,
            i32,
            i64,
            u64,
            i64,
            [i32; 4],
            [(i16, i64); 5],
        );
        let answer = self.0.ask("of_forge");
        let (people, floor): (Vec<(i64, Vec<Row>)>, Vec<i32>) =
            serde_json::from_str(&answer).unwrap_or_else(|why| panic!("{why}: {answer}"));
        let thing = |row: Row| {
            let (kind, words, name, cost, rent, weight, level, flags, encumbrance, values, effects) =
                row;
            let [words, name] = [words, name].map(|text| Text::from(unhex(&text)));
            Forged {
                kind,
                words,
                name,
                cost,
                rent,
                weight,
                level,
                flags,
                encumbrance,
                values,
                effects,
            }
        };
        let person = |(coins, all): (i64, Vec<Row>)| (coins, all.into_iter().map(thing).collect());
        (people.into_iter().map(person).collect(), floor)
    }

    /// What happens there, and whether it took what was typed.
    pub fn visits_keep(&mut self, keep: Keep, visit: &Visit) -> (Vec<Event>, bool) {
        let argument = hex(visit.argument.as_bytes());
        let request = format!(
            "keep {} {} {} {argument}",
            keep as u8, visit.who, visit.command
        );
        let events = self.events(&request);
        (events, self.0.ask("served") == "1")
    }

    pub fn state_of_keep(&mut self) -> State {
        let answer = self.0.ask("of_keep");
        let (people, things): (_, Vec<[String; 3]>) =
            serde_json::from_str(&answer).unwrap_or_else(|why| panic!("{why}: {answer}"));
        let read = |texts: [String; 3]| texts.map(|text| Text::from(unhex(&text)));
        (people, things.into_iter().map(read).collect())
    }
}

impl Gives for Ours<'_> {
    fn gets_new(&mut self, who: CharacterId, kind: ItemNumber) -> Option<ItemId> {
        let kind = self.land.world.item_kinds().find(kind)?.clone();
        let item = varied_item(&kind, &mut self.random);
        self.land.world.add_item(item, Place::Carried(who)).ok()
    }
}

impl Ours<'_> {
    pub fn lies(&mut self, kind: i32) {
        let world = &mut self.land.world;
        let kind = world.item_kinds().find(ItemNumber(kind));
        let item = exact_item(&kind.expect("one of the goods").clone(), &mut self.random);
        let room = world.room_of(self.land.characters[0]).expect("somewhere");
        let comes = world.add_item(item, Place::Room(room));
        comes.expect("the room is there");
    }

    pub fn state_of_forge(&self) -> Forge {
        let world = self.world();
        let thing = |item: ItemId| {
            let is = world.item(item).expect("it is there");
            Forged {
                kind: is.number().0,
                words: is.name.clone(),
                name: is.short_description.clone(),
                cost: is.cost,
                rent: is.rent.number(),
                weight: is.weight(),
                level: is.level,
                flags: is.flags.0,
                encumbrance: is.encumbrance,
                values: is.values,
                effects: is.effects.map(|effect| (effect.on, effect.by)),
            }
        };
        let person = |who: &CharacterId| {
            let coins = world.gold_in(Purse::Hand(*who)).unwrap_or_default();
            let all = world.items_in(Place::Carried(*who));
            (coins, all.map(thing).collect())
        };
        let room = world.room_of(self.land.characters[0]).expect("somewhere");
        let floor = world.items_in(Place::Room(room));
        let floor = floor.filter_map(|item| Some(world.item(item)?.number().0));
        let people = self.land.characters.iter().map(person).collect();
        (people, floor.collect())
    }

    pub fn visits_keep(&mut self, keep: Keep, visit: &Visit) -> (Vec<Event>, bool) {
        let who = self.land.characters[visit.who];
        let (command, argument) = (CommandNumber(visit.command), visit.argument.as_bytes());
        let took = match keep {
            Keep::Altar => clans::altar(self, who, command, argument),
            Keep::Names => clans::renames(self, who, command, argument),
            Keep::Forger => clans::forge::command(self, who, command, argument),
        };
        (self.happened(), took)
    }

    pub fn state_of_keep(&self) -> State {
        let world = self.world();
        let person = |who: &CharacterId| {
            let is = world.character(*who).expect("they are there");
            let [hand, bank] = [Purse::Hand(*who), Purse::Bank(*who)]
                .map(|purse| world.gold_in(purse).unwrap_or_default());
            let alignment = is.traits().alignment.into();
            [alignment, hand, bank, is.life().experience()]
        };
        let thing = |item: &ItemId| {
            let is = world.item(*item).expect("it is there");
            [&is.name, &is.short_description, &is.description].map(Text::clone)
        };
        let people = self.land.characters.iter().map(person).collect();
        (people, self.land.items.iter().map(thing).collect())
    }
}
