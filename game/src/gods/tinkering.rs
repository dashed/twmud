//! What a god does by hand with a thing: `make`, which makes one out of words, `fiddle`, which changes the
//! numbers of one, and `inscribe`, which writes a spell into a book. `do_generate`, `do_fiddle` and
//! `do_inscribe_spellbook` in act.wizard.c.

use super::places::is_a_monster;
use super::whom::trust;
use crate::commands::{begins, first_that_counts, halves, number, whole};
use crate::find::{self, Things, Wanted};
use crate::newcomers::{self, Making};
use crate::player::MOST_TRUST;
use crate::skills::Skill;
use crate::spells::writes_a_page;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::{ItemFlags, WearFlags};
use crate::world::live::{CharacterId, ItemId, ItemTraits, Place, Rent, World};
use crate::world::making::of_no_kind;
use crate::world::number::ItemNumber;

/// `make WORDS`: a thing with no use that is called so, which no save keeps.
pub fn make(game: &mut impl Making, who: CharacterId, argument: &[u8]) {
    let words = whole(argument);
    if words.is_empty() {
        return game.tell(who, "Generate what?\r\n");
    }
    let mut item = of_no_kind(ItemNumber::NONE);
    item.name = [b"createobj ", words].concat().as_slice().into();
    item.description = Some([words, b" has been left here."].concat().as_slice().into());
    item.short_description = words.into();
    item.kind = ItemKind::Other.into();
    item.wear = WearFlags::TAKE.with(WearFlags::HOLD);
    item.rent = Rent::NONE;
    item.weight = 1.into();
    let _ = newcomers::known_item(item, Place::Carried(who), &mut game.parts());
    let act = Act::new("$n skillfully creates something!\r\n", who);
    game.act(&act, To::Room);
    game.tell(who, "You skillfully create something! \r\n");
}

/// How often a page can be read that a god has written. No other one is as good.
const BY_A_GOD: i32 = 2000;

/// `inscribe BOOK SPELL`
pub fn inscribe(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let (book, spell) = halves(argument);
    if argument.is_empty() {
        let text = "Syntax: inscribe <object name> <spell name>\n";
        return game.tell(who, text);
    }
    let book = find::item(game, who, Wanted::read(book), Things::Anywhere);
    let (Some(book), Some(spell)) = (book, Skill::named(spell)) else {
        let text = "Huh...you want to write what on where?  Sorry, try again.\n\r";
        return game.tell(who, text);
    };
    let book = game.world_mut().item_mut(book);
    let text = match book.is_some_and(|book| writes_a_page(book, spell, BY_A_GOD)) {
        true => "You scribble down some notes on the page.\n\r",
        false => "Sorry, there are no more pages to write on.  Get a new book!\n\r",
    };
    game.tell(who, text);
}

/// A number of a thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Nobody may write these two: of which kind it is, and where it lies.
    Kind,
    Room,
    Flags,
    Value(usize),
    Weight,
    Cost,
    Rent,
    /// What an effect of it changes, and by how much.
    On(usize),
    By(usize),
    Type,
    Wear,
    Level,
}

/// How a god calls them. The beginning of a word means the first that begins so.
const PARTS: [(&str, Part); 23] = [
    ("id", Part::Kind),
    ("room", Part::Room),
    ("restrictions", Part::Flags),
    ("val1", Part::Value(0)),
    ("val2", Part::Value(1)),
    ("val3", Part::Value(2)),
    ("val4", Part::Value(3)),
    ("weight", Part::Weight),
    ("value", Part::Cost),
    ("rent", Part::Rent),
    ("af1type", Part::On(0)),
    ("af1am", Part::By(0)),
    ("af2type", Part::On(1)),
    ("af2am", Part::By(1)),
    ("af3type", Part::On(2)),
    ("af3am", Part::By(2)),
    ("af4type", Part::On(3)),
    ("af4am", Part::By(3)),
    ("af5type", Part::On(4)),
    ("af5am", Part::By(4)),
    ("type", Part::Type),
    ("wear", Part::Wear),
    ("level", Part::Level),
];

impl Part {
    fn named(word: &[u8]) -> Option<Part> {
        let mut parts = PARTS.iter();
        parts.find_map(|(name, part)| begins(word, name).then_some(*part))
    }

    /// `values` are those of the thing with its coins, if it is a pile.
    fn of(self, thing: &ItemTraits, values: [i32; 4]) -> i64 {
        match self {
            // What somebody carries lies in no room.
            Part::Kind | Part::Room => -1,
            Part::Flags => thing.flags.0.cast_signed(),
            Part::Value(which) => values[which].into(),
            Part::Weight => thing.weight().into(),
            Part::Cost => thing.cost.into(),
            Part::Rent => thing.rent.number().into(),
            Part::On(which) => thing.effects[which].on.into(),
            Part::By(which) => thing.effects[which].by,
            Part::Type => thing.kind.number().into(),
            Part::Wear => i64::from(thing.wear.0),
            Part::Level => thing.level,
        }
    }

    /// What does not fit is cut, as in the server.
    fn becomes(self, thing: &mut ItemTraits, number: i32) {
        match self {
            Part::Kind | Part::Room => {}
            Part::Flags => thing.flags = ItemFlags(i64::from(number).cast_unsigned()),
            Part::Value(which) => thing.values[which] = number,
            Part::Weight => thing.weight = number.max(1).into(),
            Part::Cost => thing.cost = number,
            Part::Rent => thing.rent = number.into(),
            Part::On(which) => thing.effects[which].on = number as i16,
            Part::By(which) => thing.effects[which].by = number.into(),
            Part::Type => thing.kind = Coded::from_number(number as i8),
            Part::Wear => thing.wear = WearFlags(number),
            Part::Level => thing.level = number.into(),
        }
    }
}

const USAGE: [&str; 6] = [
    "Usage: fiddle obj_name field parameter\n\r",
    "Usage: fiddle obj_name list  field\n\r",
    "Fields are: id, room, wear, type, restrictions, \n\r",
    "            val1, val2, val3, val4, weight, value,\n\r",
    "            rent, af1type, af1am - af5type, af5am\n\r",
    "            and level.\n\r",
];

/// `fiddle THING FIELD NUMBER` and `fiddle THING list FIELD`, for something that the god carries.
pub fn fiddle(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    if argument.is_empty() {
        for line in USAGE {
            game.tell(who, line);
        }
        return;
    }
    let (thing, rest) = first_that_counts(argument);
    let (word, rest) = first_that_counts(rest);
    let (next, _) = first_that_counts(rest);
    let (field, becomes) = match begins(&word, "list") {
        true => (next, None),
        false => (word, Some(number(&next).unwrap_or(0))),
    };
    let Some(thing) = find::item(game, who, Wanted::read(&thing), Things::Carried) else {
        return game.tell(who, "Can't find such a thing here..\n\r");
    };
    let text = match (Part::named(&field), becomes) {
        (None, _) => "You what ? - what are you on!\n\r".to_owned(),
        (Some(Part::Kind), _) => "sorry! - id field disabled\n\r".to_owned(),
        (Some(Part::Room), Some(_)) => "sorry! - room field disabled\n\r".to_owned(),
        (Some(part), None) => format!("Value is {}\n\r", number_of(game.world(), thing, part)),
        (Some(part), Some(number)) => {
            let keeps = is_for_quests(game.world(), who);
            game.world_mut()
                .remodels(thing, |thing| part.becomes(thing, number));
            let text = format!(
                "Value is is now {}\n\r",
                number_of(game.world(), thing, part)
            );
            if !keeps && let Some(thing) = game.world_mut().item_mut(thing) {
                thing.rent = Rent::NONE;
            }
            text
        }
    };
    game.tell(who, &text);
}

fn number_of(world: &World, thing: ItemId, part: Part) -> i64 {
    let (is, values) = (world.item(thing), world.values_as_saved(thing));
    is.zip(values).map_or(0, |(is, values)| part.of(is, values))
}

/// What anybody else has fiddled with is kept by no inn.
fn is_for_quests(world: &World, who: CharacterId) -> bool {
    /// `HEAD_QUESTOR`
    const HEAD_QUESTOR: i32 = 1 << 3;
    let player = world.character(who).and_then(|is| is.player());
    let position = player.map_or(0, |player| player.rank.god.position);
    trust(world, who) == MOST_TRUST.into() || position & HEAD_QUESTOR != 0
}
