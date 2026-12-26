//! What the keeps of the clans have for whoever stands there, member or not: an altar at which gold makes
//! somebody better or worse, and a shop that gives a thing other words. `clan_altar` and
//! `clan_restring_shop` in spec_rooms.c. The forger stands elsewhere: [`forge`]. What a clan has for all of its
//! own is in [`copies`].
//!
//! Each says whether it takes a command.

pub mod copies;
pub mod forge;

use crate::channels::log::all_gods_read;
use rules::morals::MOST;

use crate::class::Class;
use crate::commands::{BOW, CommandNumber, begins, first_that_counts, whole};
use crate::find::unseen::real_names;
use crate::find::{self, Things, Wanted, is_named};
use crate::shops::LIST;
use crate::telling::{Audience, Line, Stage, Telling, pronoun};
use crate::world::live::CharacterId;
use crate::world::live::money::{Outside, Purse};

const RESTRING: CommandNumber = CommandNumber::of("restring");

/// So much goes from somebody's hand, and to nobody. False, and nothing changes, if they have less.
fn pays(game: &mut impl Stage, who: CharacterId, amount: u32) -> bool {
    let (hand, gone) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
    game.world_mut().pay(hand, gone, amount).is_ok()
}

/// The others in the room read this, also those who do not see who it is about.
fn tell_others(game: &mut impl Telling, who: CharacterId, line: Line) {
    if let Some(room) = game.world().room_of(who) {
        game.tell_room(room, line, &[who]);
    }
}

/// What somebody is really called, and `his`, `her` or `its`.
fn named(game: &impl Telling, who: CharacterId) -> (Vec<u8>, &'static [u8]) {
    let their = pronoun(game, who, ["its", "his", "her"]);
    (real_names(game.world(), who).to_vec(), their)
}

/// What it costs to become so much better or worse, and what a paladin pays for either.
const PRICE: u32 = 2_000_000;
const PRICE_FOR_PALADINS: u32 = 500_000;
const CHANGE: i32 = 350;

/// `bow good` and `bow evil`.
pub fn altar(
    game: &mut impl Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    let (word, _) = first_that_counts(argument);
    let (is_better, options): (_, &[&str]) = match (command, &word[..]) {
        (LIST, _) => (
            None,
            &[
                "You must BOW with the intentions of either evil or good.\n\r",
                "The cost is: 2 million coins per 350 alignment change.\n\r",
            ],
        ),
        (BOW, b"good") => (Some(true), &[]),
        (BOW, b"evil") => (Some(false), &[]),
        (BOW, _) => (
            None,
            &[
                "Your options are as follows:\n\r",
                "  bow evil\n\r",
                "  bow good\n\r",
                "Cost is 2 million coins per 350 alignment change.\n\r",
            ],
        ),
        _ => return false,
    };
    let classes = game.world().classes_of(who);
    let is_paladin = classes.is_some_and(|classes| classes.set.has(Class::Paladin));
    match is_better {
        Some(is_better) => bow(game, who, is_better, is_paladin),
        None => {
            for line in options {
                game.tell(who, line);
            }
            if is_paladin {
                let text = "Paladins however only need 500000 to become good.\n\r";
                game.tell(who, text);
            }
        }
    }
    true
}

fn bow(game: &mut impl Stage, who: CharacterId, is_better: bool, is_paladin: bool) {
    let is = game.world().character(who);
    let alignment = is.map_or(0, |is| is.traits().alignment);
    let refusal = match is_better {
        true if alignment == MOST => Some("You cant get any more good than you are...\n\r"),
        false if alignment == -MOST => Some("You can get any more evil than you are...\n\r"),
        _ => None,
    };
    if let Some(text) = refusal {
        return game.tell(who, text);
    }
    let price = if is_paladin {
        PRICE_FOR_PALADINS
    } else {
        PRICE
    };
    if !pays(game, who, price) {
        let text = "HA! You can't afford to pray to your diety!\n\r";
        return game.tell(who, text);
    }
    let by = if is_better { CHANGE } else { -CHANGE };
    game.world_mut().leans(who, by);
    game.tell(who, "You bow before the altar of your holy diety.\n\r");
    let (name, their) = named(game, who);
    let bows = [&name, &b" bows before the holy altar of "[..], their].concat();
    tell_others(
        game,
        who,
        Line::Plain(&[&bows[..], b" diety.\n\r"].concat()),
    );
    let (own, color, aura, end) = match is_better {
        true => (
            "$CWYou sense that your evil deads have been cleansed.\n\r",
            "$CW",
            " is enveloped in a holy aura for ",
            " goodness.\n\r",
        ),
        false => (
            "$CrYour goodness runs away like water as you grow more sinister.\n\r",
            "$Cr",
            " is enveloped in an evil black cloud for ",
            " sins.\n\r",
        ),
    };
    game.tell(who, Line::Colored(own.as_bytes()));
    let start = [color.as_bytes(), &name, aura.as_bytes()].concat();
    let text = [&start[..], their, end.as_bytes()].concat();
    tell_others(game, who, Line::Colored(&text));
}

/// What a thing gets other words for costs.
const WORDS: u32 = 5_000_000;

/// Which words of a thing somebody can change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Names,
    Short,
    Long,
}

impl Field {
    const ALL: [(Field, &'static str); 3] = [
        (Field::Names, "name"),
        (Field::Short, "short"),
        (Field::Long, "long"),
    ];

    /// The longest text that it takes: `objlen`.
    fn room(self) -> usize {
        match self {
            Field::Names => 30,
            Field::Short => 60,
            Field::Long => 256,
        }
    }
}

const HOW: &str =
    "In order to restring, type:\n\r\trestring <item name> <short | long | name> <desc>\n\r";

/// `restring sword short a long sword`, for something that they wear.
pub fn renames(
    game: &mut impl Stage,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    match command {
        LIST => {
            let offer = "You may restring any item that you have equipped for 5 million coins per field.\n\r";
            game.tell(who, offer);
            game.tell(who, HOW);
        }
        RESTRING => restring(game, who, argument),
        _ => return false,
    }
    true
}

fn restring(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, rest) = first_that_counts(argument);
    let (field, rest) = first_that_counts(rest);
    let words = whole(rest);
    if name.is_empty() || field.is_empty() || words.is_empty() {
        return game.tell(who, HOW);
    }
    let is_meant = |(_, whole): &(Field, &str)| begins(&field, whole);
    let Some((field, _)) = Field::ALL.into_iter().find(is_meant) else {
        let text =
            "In order to restring, type restring <item name> <short | long | name> <desc>\n\r";
        return game.tell(who, text);
    };
    let Some(item) = find::item(game, who, Wanted::read(&name), Things::Worn) else {
        let text = [b"You have no item named ", &name[..], b" equipped.\n\r"].concat();
        return game.tell(who, &text);
    };
    let has = game.world().gold_in(Purse::Hand(who)).unwrap_or_default();
    if has < WORDS.into() {
        let text = "The Shopkeeper says, 'You can't afford to restring the item! \
                    It costs 5000000 coins.'\n\r";
        return game.tell(who, text);
    }
    // Quests and trivia give tokens, which are worth something.
    let has_word = |word: &[u8]| is_named(word, words);
    let is_token = has_word(b"token") && (has_word(b"quest") || has_word(b"trivia"));
    if is_token && field != Field::Long {
        return punish(game, who, words);
    }
    if !pays(game, who, WORDS) {
        return;
    }
    let mut words = words;
    if words.len() > field.room() {
        words = &words[..field.room()];
        let start = "String too long - truncated to:\n\r\t";
        game.tell(who, &[start.as_bytes(), words, b"\n\r"].concat());
    }
    if let Some(item) = game.world_mut().item_mut(item) {
        let text = match field {
            Field::Names => &mut item.name,
            Field::Short => &mut item.short_description,
            Field::Long => &mut item.description,
        };
        *text = words.into();
    }
    let (name, their) = named(game, who);
    let own = "The Shopkeeper takes your item, and fiddles with it for a minute.\n\r";
    game.tell(who, own);
    let end = b"'s item, and fiddles with it for a minute.\n\r";
    let text = [b"The Shopkeeper takes ", &name[..], end].concat();
    tell_others(game, who, Line::Plain(&text));
    for own in [
        "The Shopkeeper smiles and says, 'Your item has been successfully restrung.'\n\r",
        "The Shopkeeper takes away 5000000 of your coins, and gives your your item back.\n\r",
    ] {
        game.tell(who, own);
    }
    let start = [b"The Shopkeeper gives ", &name[..], b" ", their].concat();
    let text = [&start[..], b" item back, restrung.\n\r"].concat();
    tell_others(game, who, Line::Plain(&text));
}

/// Somebody wanted to make a token, and has no gold and no experience any more. They keep their levels.
fn punish(game: &mut impl Stage, who: CharacterId, words: &[u8]) {
    let text = "The gods strike you down for trying to create that which cannot be made.\n\r";
    game.tell(who, text);
    let (name, _) = named(game, who);
    let tried = b" tried to string an object to: ";
    all_gods_read(
        game,
        &[b"ILLEGAL RESTRING: ", &name[..], tried, words].concat(),
    );
    let end = b" for his attempt to outsmart the gods.\n\r";
    let text = [b"   The Gods strike down ", &name[..], end].concat();
    game.tell_all(&text, Audience::AllBut(who));
    let world = game.world_mut();
    for purse in [Purse::Hand(who), Purse::Bank(who)] {
        let all = world.gold_in(purse).unwrap_or_default();
        let paid = world.pay(purse, Purse::Outside(Outside::Spent), all as u32);
        debug_assert!(paid.is_ok(), "this is what they have");
    }
    world.has_no_experience(who);
}
