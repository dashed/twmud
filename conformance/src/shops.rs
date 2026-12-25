//! Keepers and customers in a small land: what the C++ server does (`drive/shops.h`), and the same in
//! the world of `game`.

use std::path::Path;

use game::commands::CommandNumber;
use game::newcomers;
use game::pulse::Heart;
use game::random::generators::{Generators, Library, MitchellMoore};
use game::shops;
use game::sight::View;
use game::socials;
use game::sounds::Sounding;
use game::telling::Stage;
use game::world::code::Coded;
use game::world::flags::ItemFlags;
use game::world::live::CharacterId;
use game::world::live::Place;
use game::world::live::money::{Outside, Purse};
use game::world::making::exact_item;
use game::world::number::ItemNumber;
use game::world::text::Text;

use crate::commands::hex;
use crate::telling::{Event, Ours, Server};
use crate::world::NOW;

/// What kinds of items there are, and the shops, as the files of the world have them but for their
/// last line. The keeper with the number N + 1 is character N of the land.
#[derive(Clone, Debug)]
pub struct Goods {
    pub items: String,
    pub shops: String,
}

/// One kind of item, for whoever does not care, and no shop.
impl Default for Goods {
    fn default() -> Goods {
        Goods {
            items: "#1\nthing~\na thing~\nA thing.~\n~\n12 0 1\n0 0 0 0\n1 1 0\n0 0 0\n".into(),
            shops: String::new(),
        }
    }
}

impl Goods {
    /// The end of each of the files.
    pub(crate) fn file(text: &str) -> String {
        format!("{text}$~\n")
    }
}

/// Something that somebody carries, and what it is like. All else is as with others of its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ware {
    pub number: i32,
    pub cost: i32,
    pub weight: i32,
    pub kind: i8,
    pub level: i64,
    pub flags: u64,
    pub values: [i32; 4],
}

/// The coins in somebody's hand, and what they carry.
pub type Has = (i64, Vec<Ware>);

/// Somebody types the command with this number, and this behind it, where a keeper is.
#[derive(Clone, Debug)]
pub struct Trade {
    pub keeper: usize,
    pub who: usize,
    pub command: u16,
    pub argument: Text,
}

impl Server {
    /// After the land is laid out. The files are written to `dir`.
    pub fn stocks(&mut self, goods: &Goods, dir: &Path) {
        for (name, text) in [
            ("tinyworld.obj", &goods.items),
            ("tinyworld.shp", &goods.shops),
        ] {
            std::fs::write(dir.join(name), Goods::file(text)).expect("a file in our directory");
        }
        self.0.tell(&format!("shops {}", dir.display()));
    }

    /// The random numbers from here on: see [`Ours::chances`].
    pub fn chances(&mut self, seed: u32) {
        self.0.tell(&format!("chances {seed}"));
    }

    pub fn opens(&mut self, keeper: usize) {
        self.0.tell(&format!("opens {keeper}"));
    }

    pub fn carries(&mut self, who: usize, ware: &Ware) {
        let Ware {
            number,
            cost,
            weight,
            kind,
            level,
            flags,
            values: [a, b, c, d],
        } = ware;
        self.0.tell(&format!(
            "ware {who} {number} {cost} {weight} {kind} {level} {flags} {a} {b} {c} {d}"
        ));
    }

    pub fn has_coins(&mut self, who: usize, coins: u32) {
        self.0.tell(&format!("coins {who} {coins}"));
    }

    /// What happens, and whether the keeper took it.
    pub fn trades(&mut self, trade: &Trade) -> (Vec<Event>, bool) {
        let Trade {
            keeper,
            who,
            command,
            argument,
        } = trade;
        let argument = hex(argument.as_bytes());
        let events = self.events(&format!("trades {keeper} {who} {command} {argument}"));
        (events, self.0.ask("took") == "1")
    }

    /// What each of the characters has.
    pub fn wares(&mut self) -> Vec<Has> {
        type Row = (i32, i32, i32, i8, i64, u64, i32, i32, i32, i32);
        let all: Vec<(i64, Vec<Row>)> = serde_json::from_str(&self.0.ask("wares")).expect("wares");
        let ware = |(number, cost, weight, kind, level, flags, a, b, c, d): Row| Ware {
            number,
            cost,
            weight,
            kind,
            level,
            flags,
            values: [a, b, c, d],
        };
        let has = |(coins, wares): (i64, Vec<Row>)| (coins, wares.into_iter().map(ware).collect());
        all.into_iter().map(has).collect()
    }
}

impl shops::Scene for Ours<'_> {
    fn hour(&self) -> u8 {
        self.calendar.expect("a clock").shows().hour()
    }

    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]) {
        let deeds = self.deeds.expect("the texts of the files");
        socials::act_out(self, deeds, who, command, argument);
    }

    /// `stories.rs` compares when each server saves, and what.
    fn saves(&mut self, _: CharacterId) {}
}

impl Ours<'_> {
    pub fn chances(&mut self, seed: u32) {
        self.random = Generators::new(Library::seeded(seed), MitchellMoore::at(NOW));
    }

    pub fn opens(&mut self, keeper: usize) {
        let keeper = self.land.characters[keeper];
        let heart: &mut Heart<Sounding> = &mut Heart::start(NOW);
        newcomers::opens(keeper, &mut self.land.world, heart, &mut self.random);
    }

    pub fn carries(&mut self, who: usize, ware: &Ware) {
        let who = self.land.characters[who];
        let kind = self.world().item_kinds().find(ItemNumber(ware.number));
        let kind = kind.expect("one of the goods").clone();
        let mut item = exact_item(&kind, &mut self.random);
        item.cost = ware.cost;
        item.weight = ware.weight;
        item.kind = Coded::from_number(ware.kind);
        item.level = ware.level;
        item.flags = ItemFlags(ware.flags);
        item.values = ware.values;
        let comes = self.world_mut().add_item(item, Place::Carried(who));
        comes.expect("they carry what they like");
    }

    pub fn has_coins(&mut self, who: usize, coins: u32) {
        let (hand, new) = (
            Purse::Hand(self.land.characters[who]),
            Purse::Outside(Outside::New),
        );
        let has = self.world().gold_in(hand).expect("they are there") as u32;
        let world = self.world_mut();
        world.pay(hand, new, has).expect("they have it");
        world.pay(new, hand, coins).expect("there is room for it");
    }

    pub fn trades(&mut self, trade: &Trade) -> (Vec<Event>, bool) {
        let [keeper, who] = [trade.keeper, trade.who].map(|who| self.land.characters[who]);
        let command = CommandNumber(trade.command);
        let argument = trade.argument.as_bytes();
        let took = shops::command(self, keeper, who, command, argument);
        (self.happened(), took)
    }

    pub fn wares(&self) -> Vec<Has> {
        let world = self.world();
        let has = |who: &CharacterId| {
            let coins = world.gold_in(Purse::Hand(*who)).expect("they are there");
            let wares = world.items_in(Place::Carried(*who));
            let wares = wares.filter_map(|item| world.item(item)).map(|item| Ware {
                number: item.number().0,
                cost: item.cost,
                weight: item.weight,
                kind: item.kind.number(),
                level: item.level,
                flags: item.flags.0,
                values: item.values,
            });
            (coins, wares.collect())
        };
        self.land.characters.iter().map(has).collect()
    }
}
