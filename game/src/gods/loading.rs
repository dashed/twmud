//! `load`: a god brings a monster or an item into the world, by the number of its kind or by its name.
//! `do_make` in act.wizard.c. And `duplicate`, which brings more like a monster that is there: `do_dup`.
//!
//! A god can also bring a player without a link and read rooms, texts and programs anew.

use super::building::{Reading, from_load};
use super::listings::listed;
use super::places::is_a_monster;
use super::through::has;
use super::whom::trust;
use crate::channels::log::{all_gods_read, the_file_has};
use crate::commands::{Group, begins, first_that_counts, halves, number, whole, without_sign};
use crate::find::{self, People, Wanted};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::program::CannotReread;
use crate::session::{CannotLoad, Name};
use crate::telling::{Act, Telling, To};
use crate::world::live::{Character, CharacterId, Count, Place, RoomId, World};
use crate::world::making::Chosen;
use crate::world::number::{ItemNumber, MonsterNumber};
use crate::world::template::{LoadError, Notice, Page, ProgramFile, Reloaded, TextFile};
use crate::world::trust::{GREAT_GOD, LORD};
use crate::zones::Sweeps;

/// A god has to have been given [`Group::Oload`] for these, whether they may be loaded or not: a board,
/// a sword that dances, what quests are about.
fn is_special(number: ItemNumber) -> bool {
    matches!(
        number.0,
        3095 | 4126..=4145 | 15831 | 22050 | 24000..=24010 | 29000
    )
}

enum How {
    Ordinary,
    Full,
    Random(Chosen),
}

/// What `load player` and `load file` ask of the server.
pub trait Loading: Making + Sweeps + Reading {
    /// Replace the functions and constants of these owners between turns.
    fn reread_programs(&mut self, which: ProgramFile<'_>) -> Result<Vec<Vec<u8>>, CannotReread>;

    /// Read only this file. Keep the table that was there if the new one cannot be read.
    fn reread(&mut self, file: TextFile) -> Result<Reloaded, LoadError>;

    /// Bring one player from a save, with all that is theirs. Nobody controls them.
    /// Wake their destination if needed. No room yet. `None` if there is no readable save.
    fn bring_player(
        &mut self,
        name: &Name,
        room: Option<RoomId>,
    ) -> Result<Option<CharacterId>, CannotLoad>;
}

/// `load mobile`, `load object` and the like. In a shape and in a borrowed monster a god does nothing
/// by it.
pub fn load(game: &mut impl Loading, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if is_a_monster(world, who) {
        return;
    }
    let (what, rest) = first_that_counts(argument);
    let (how, behind) = first_that_counts(rest);
    let has_all = has(world, who, Group::Oload);
    // Only an item can have a property, but this is asked first.
    let kind;
    let (word, finish) = if how == b"random" && !behind.is_empty() {
        if !has_all {
            game.tell(who, "You just don't have the skills quite yet.\n\r");
            return;
        }
        let (name, rest) = first_that_counts(behind);
        let property = match requested(rest) {
            Ok(property) => property,
            Err(why) => {
                game.tell(who, why);
                return;
            }
        };
        let name_of_god = game.world().name_of(who).unwrap_or_default();
        let log = [name_of_god, b" loaded random item."].concat();
        the_file_has(game, &log);
        kind = name;
        (&kind[..], How::Random(property))
    } else if how == b"full" && !behind.is_empty() && has_all {
        (whole(behind), How::Full)
    } else {
        (whole(rest), How::Ordinary)
    };
    let world = game.world();
    let is = |whole: &str| begins(&what, whole);
    if is("mobile") {
        monster(game, who, word);
    } else if is("object") {
        item(game, who, word, finish);
    } else if is("room") {
        from_load(game, who, word);
    } else if is("file") {
        if trust(world, who) >= LORD {
            return file(game, who, word);
        }
        game.tell(who, "Sorry, you cannot do this.\n\r");
    } else if is("player") {
        if has(world, who, Group::Pload) {
            player(game, who, word);
        } else {
            game.tell(who, "You want a player loaded, go log him in...\n\r");
        }
    } else {
        let usage = usage(world, who);
        game.tell(who, &usage);
    }
}

/// The property is a number, a whole name (some have several words), or
/// a request for a particular kind of Chaos.
fn requested(argument: &[u8]) -> Result<Chosen, &'static str> {
    let (first, rest) = first_that_counts(argument);
    let unknown = "Couldn't find a random load with that name.\n\r";
    if let Some(position) = without_sign(&first) {
        return Chosen::numbered(position).ok_or(unknown);
    }
    if first != b"chaos" {
        return Chosen::named(whole(argument)).ok_or(unknown);
    }
    let (_, rest) = first_that_counts(rest);
    let name = whole(rest);
    let kinds = [
        "fire",
        "cold",
        "electricity",
        "energy",
        "blunt",
        "pierce",
        "slash",
        "acid",
        "poison",
        "drain",
        "sleep",
        "charm",
        "non-magic",
        "hold",
        "bard",
    ];
    if !kinds.iter().any(|kind| begins(name, kind)) {
        return Err("Couldn't find a chaos load with that load.\n\r");
    }
    // The old command supplied an internal number in place of a position.
    Err("That chaos load couldn't be found.\n\r")
}

fn file(game: &mut impl Loading, who: CharacterId, word: &[u8]) {
    use TextFile::{Actions, Messages, Page as Plain, Poses, Topics};

    const USAGE: &str = concat!(
        "Usage: load file <filename>\n\r",
        "  where <filename> is one of these: actions, motd, help, helptable, info,\n\r",
        "  credits, message, news, policy, poses, twstory, mobprog2, objprog2, roomprog2, zoneprog2 or imotd\n\r",
    );
    if word.is_empty() {
        return game.tell(who, USAGE);
    }

    // One word that counts, but any fill words in front still belong to the name.
    let (_, behind) = first_that_counts(word);
    let name = &word[..word.len() - behind.len()];
    let is = |file: &str| begins(name, file);
    let (file, told) = if is("actions") || is("socials") {
        (Actions, "Actions/Socials re-loaded.\n\r")
    } else if is("motd") {
        (Plain(Page::Notice(Notice::Today)), "MOTD re-loaded.\n\r")
    } else if is("imotd") {
        (
            Plain(Page::Notice(Notice::TodayForGods)),
            "IMOTD re-loaded.\n\r",
        )
    } else if is("help") {
        (Plain(Page::Help), "Help re-loaded.\n\r")
    } else if is("helptable") {
        (Topics, "Help Table Reloaded\n\r")
    } else if is("credits") {
        (Plain(Page::Credits), "Credits re-loaded.\n\r")
    } else if is("info") {
        (Plain(Page::Info), "Info re-loaded.\n\r")
    } else if is("message") {
        (Messages, "Messages re-loaded.\n\r")
    } else if is("news") {
        (Plain(Page::Notice(Notice::News)), "News re-loaded.\n\r")
    } else if is("policy") {
        (Plain(Page::Policy), "Policy re-loaded.\n\r")
    } else if is("poses") {
        (Poses, "Poses re-loaded.\n\r")
    } else if is("twstory") {
        (Plain(Page::Story), "TWStory re-loaded.\n\r")
    } else {
        let which = if is("mobprog2") {
            ProgramFile::Monsters
        } else if is("objprog2") {
            ProgramFile::Items
        } else if is("roomprog2") {
            ProgramFile::Rooms
        } else if is("zoneprog2") {
            ProgramFile::Zones
        } else if is("smobprog2") {
            ProgramFile::Monster(behind)
        } else {
            return game.tell(who, "I don't recognize that name.\n\r");
        };
        match game.reread_programs(which) {
            Ok(messages) => {
                for message in messages {
                    all_gods_read(game, &message);
                }
            }
            Err(CannotReread::Running) => game.tell(who, "A program is still running.\n\r"),
            Err(CannotReread::NoNumberOrName) => {
                game.tell(who, "Couldn't break apart arguments! (long, string)\n\r")
            }
        }
        return;
    };
    let name = file.name();
    match game.reread(file) {
        Ok(size) => {
            if let Some(warning) = size.warning(name) {
                all_gods_read(game, &warning);
            }
            game.tell(who, told);
        }
        Err(why) => {
            let why = file.why(&why);
            let line = format!("The file {name} was not loaded: {why}. The old texts stay.");
            all_gods_read(game, &line);
            game.tell(who, &format!("{line}\n\r"));
        }
    }
}

fn player(game: &mut impl Loading, who: CharacterId, word: &[u8]) {
    const NONE: &str = "No player by that name.\n\r";
    if word.is_empty() {
        return game.tell(who, "Load who?\n\r");
    }
    let Some(name) = Name::typed(word) else {
        return game.tell(who, NONE);
    };
    let room = game.world().room_of(who);
    let other = match game.bring_player(&name, room) {
        Ok(Some(one)) => one,
        Ok(None) => return game.tell(who, NONE),
        Err(CannotLoad::IsAtTheMenu) => {
            return game.tell(who, "That would be bad.  They're at the menu.\n\r");
        }
        Err(CannotLoad::IsInTheWorld) => {
            game.tell(who, "That would be bad.  They're already playing.\n\r");
            if let Some(one) = find::unseen::player(game.world(), word) {
                game.tell(one, "You feel a cold chill up your spine.\n\r");
            }
            return;
        }
    };
    if let Some(room) = room {
        let _ = come_into(game, other, room);
    }
    let act = |text| Act::new(text, who).towards(other).hidden();
    game.act(
        &act("You wave your hands and out of the smoke steps $N!"),
        To::Actor,
    );
    game.act(
        &act("$n waves $s hands and out of the smoke steps $N!"),
        To::Room,
    );
}

fn monster(game: &mut (impl Making + Sweeps), who: CharacterId, word: &[u8]) {
    let kinds = game.world().monster_kinds();
    let Some((_, kind)) = listed(kinds, word, MonsterNumber) else {
        return game.tell(who, "There is no such monster.\n\r");
    };
    let Ok(one) = newcomers::monster(kind.entry(), &mut game.parts()) else {
        return game.tell(who, "Internal Errors Occured\n\r");
    };
    if let Some(room) = game.world().room_of(who) {
        // It stays nowhere if nobody can come here.
        let _ = come_into(game, one, room);
    }
    let act = |text| Act::new(text, who).towards(one);
    game.act(&act("$n has summoned $N from the ether!"), To::Room);
    game.act(&act("You load $N."), To::Actor);
}

fn item(game: &mut impl Making, who: CharacterId, word: &[u8], finish: How) {
    let world = game.world();
    let kinds = world.item_kinds();
    let Some((_, kind)) = listed(kinds, word, ItemNumber) else {
        return game.tell(who, "There is no such object.\n\r");
    };
    let entry = kind.entry();
    if !has(world, who, Group::Oload) {
        if is_special(kind.number) {
            return game.tell(who, "*cackle*  Your not a TACO!\n\r");
        }
        if !world.item_count(entry).is_some_and(Count::has_room) {
            let text = "It takes REAL power to make non-loading items\n\r";
            return game.tell(who, text);
        }
    }
    let hand = Place::Carried(who);
    let made = match finish {
        How::Ordinary => newcomers::item(entry, hand, &mut game.parts()),
        How::Full => newcomers::exact_item(entry, hand, &mut game.parts()),
        How::Random(choice) => newcomers::with_property(game, entry, hand, choice),
    };
    let Ok(item) = made else {
        return game.tell(who, "Internal Errors Occured.\n\r");
    };
    let act = |text| Act::new(text, who).with(item);
    game.act(&act("$n grabs $p from nothingness!"), To::Room);
    game.act(&act("You now have $p."), To::Actor);
}

/// What there is to load, as far as they may.
fn usage(world: &World, who: CharacterId) -> String {
    let own = trust(world, who);
    let lines = [
        (true, "Usage: load (object|mobile) (number|name)\n\r"),
        (true, "       load room start [end [filename]]\n\r"),
        (
            own > LORD,
            "       load object random (number|name) randomload\n\r",
        ),
        (own > GREAT_GOD, "       load file <filename>\n\r"),
        (
            has(world, who, Group::Pload),
            "       load player <player_name>\n\r",
        ),
    ];
    let lines = lines.into_iter().filter(|(may, _)| *may);
    lines.map(|(_, line)| line).collect()
}

/// More than so many come of nobody at once.
const MOST_COPIES: i32 = 50;

/// `duplicate NAME [NUMBER]`: so many more like this monster, wherever it is, come to the god.
pub fn duplicate(game: &mut (impl Making + Sweeps), who: CharacterId, argument: &[u8]) {
    let (name, behind) = halves(argument);
    // One, if it begins with something else.
    let copies = Some(behind).filter(|behind| behind.first().is_some_and(u8::is_ascii_digit));
    let copies = copies.and_then(number).unwrap_or(1).min(MOST_COPIES);
    if argument.is_empty() {
        return game.tell(who, "Syntax: dup <mob> <number of copies>\n");
    }
    let Some(like) = find::person(game, who, Wanted::read(name), People::World) else {
        return game.tell(who, "Can't find a mob by that name in the world\n\r");
    };
    let is_player = |is: &Character| is.is_player();
    if game.world().character(like).is_none_or(is_player) {
        return game.tell(who, "No mobile by that name in the world\n\r");
    }
    // Dup deliberately looks the number up again, even for zero copies.
    let world = game.world();
    if let Some(entry) = world.character(like).and_then(Character::monster_entry)
        && world.monster_kinds().find(entry.number()).is_none()
    {
        return game.tell(who, "There is no such monster.\n\r");
    }
    for _ in 0..copies {
        let Some(copy) = newcomers::monster_like(like, &mut game.parts()) else {
            return game.tell(who, "Internal Errors Occured\n\r");
        };
        if let Some(room) = game.world().room_of(who) {
            // It stays nowhere if nobody can come here.
            let _ = come_into(game, copy, room);
        }
    }
    game.tell(who, "Copies made.\n\r");
}
