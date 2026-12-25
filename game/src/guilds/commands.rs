//! `guild` and all that it does: `do_guild` in guilds.c. Gods found the guilds and make somebody the
//! master of one, who takes in its members and says who may take its gold.

use super::file::{LONGEST_DESCRIPTION, LONGEST_NAME};
use super::log::shown;
use super::{Scene, keep};
use crate::commands::{begins, first_that_counts, number};
use crate::find::{self, People, Wanted};
use crate::player::saving::save;
use crate::telling::{Line, Pages, Stage, Telling};
use crate::world::live::guilds::log::Entry;
use crate::world::live::money::Purse;
use crate::world::live::{CharacterId, Guild, Kind, Role};

/// What a guild pays for each new member: `GUILD_GCOST_INIT`.
pub const NEW_MEMBER: u32 = 5_000_000;
/// The level from which on somebody can be taken in without a god.
const GROWN_UP: u8 = 50;

/// What may be typed behind `guild`. The beginning of a word is enough, and more than one can begin with
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    Found,
    Close,
    Reopen,
    Describe,
    MakeMaster,
    TakeIn,
    Promote,
    Demote,
    EndMaster,
    Balance,
    Charge,
    Last,
}

use What::*;

/// The words, in the order in which the server looks at them.
const WORDS: [(What, &str); 12] = [
    (Found, "add"),
    (Close, "delete"),
    (Reopen, "undelete"),
    (Describe, "description"),
    (MakeMaster, "gm"),
    (TakeIn, "initiate"),
    (Promote, "premote"),
    (Demote, "demote"),
    (EndMaster, "ungm"),
    (Balance, "balance"),
    (Charge, "charge"),
    (Last, "last"),
];

/// What somebody is who types it. In another shape they are no god, but what they are in their guild.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Rank {
    is_god: bool,
    is_master: bool,
    is_assistant: bool,
}

impl Rank {
    fn of(game: &impl Stage, who: CharacterId) -> Rank {
        let world = game.world();
        let role = world.role_of(who);
        Rank {
            is_god: world.rank(who).trust != 0,
            is_master: role == Some(Role::Master),
            is_assistant: role == Some(Role::Assistant),
        }
    }

    fn may(self, what: What) -> bool {
        match what {
            Found | Close | Reopen | MakeMaster | EndMaster | Balance | Charge => self.is_god,
            Describe | TakeIn | Promote | Demote => self.is_god || self.is_master,
            Last => self.is_god || self.is_master || self.is_assistant,
        }
    }
}

/// The number that is typed there, and 0 if none is: `atoi`.
fn typed_number(argument: &[u8]) -> i32 {
    number(argument).unwrap_or(0)
}

/// Somebody types `guild` and this behind it.
pub fn guild(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if argument.is_empty() {
        let text = "Thou must type GUILD HELP if thou dost not know thy commands.";
        return game.tell(who, text);
    }
    let rank = Rank::of(game, who);
    let (word, behind) = first_that_counts(argument);
    if begins(&word, "list") {
        return list(game, who, rank);
    }
    if begins(&word, "help") {
        return help(game, who, rank);
    }
    let (first, rest) = first_that_counts(behind);
    let is_meant = |(what, whole): &(What, &str)| begins(&word, whole) && rank.may(*what);
    for (what, _) in WORDS.into_iter().filter(is_meant) {
        match what {
            Found => return found(game, who, &first),
            Close => {
                // Only here does the server go on, and a `d` begins two more words.
                if !close(game, who, &first) {
                    return;
                }
            }
            Reopen => return reopen(game, who, &first),
            Describe => return describe(game, who, &first, rest),
            MakeMaster => return make_master(game, who, &first, rest),
            TakeIn => return take_in(game, who, rank, &first, rest),
            Promote => return promote(game, who, rank, &first, rest),
            Demote => return demote(game, who, rank, &first),
            EndMaster => return end_master(game, who, &first),
            Balance => return balance(game, who, &first),
            Charge => return charge(game, who, &first, rest),
            Last => return last(game, who, rank, &first),
        }
    }
}

fn list(game: &mut impl Pages, who: CharacterId, rank: Rank) {
    let mut text = b"###   Guild Name    Description\n\r\
                     ---   ---------- ------------------------------\n\r"
        .to_vec();
    let mut count = 0;
    for (guild, is_open, about) in game.world().guilds() {
        if !is_open && !rank.is_god {
            continue;
        }
        count += 1;
        text.extend(format!("{:3}   ", guild.number()).as_bytes());
        for (column, width) in [(&about.name, 10), (&about.description, 30)] {
            let end = text.len() + width.max(column.as_bytes().len());
            text.extend_from_slice(column.as_bytes());
            text.resize(end, b' ');
            text.push(b' ');
        }
        text.extend(b"  ");
        let state = match (rank.is_god, is_open) {
            (false, _) => "",
            (true, true) => "[ACTIVE] ",
            (true, false) => "[*DELETED*]",
        };
        text.extend([state.as_bytes(), b"\n\r"].concat());
    }
    let most = Guild::all().count();
    text.extend(format!("\n\rTotal guilds: {count} of {most}\n\r").as_bytes());
    game.page(who, &text);
}

const HELP: &str = "Guild Commands are: \n\r";
const FOR_ALL: [&str; 2] = [
    "  guild help - this display\n\r",
    "  guild list - lists all guilds\n\r",
];
const FOR_GODS: [&str; 10] = [
    "  guild add [guildname] - add a new guild \n\r",
    "  guild delete [slot number] - delete a guild\n\r",
    "  guild undelete [slot number] - undeletes a guild.\n\r",
    "  guild desc [slot number] [desc] - Set a Description.\n\r",
    "  guild gm [player] [slot number] - Create a guildmaster.\n\r",
    "  guild ungm [player] - Delete a guildmaster.\n\r",
    "  guild initiate [player] [slot number] - Add a member.\n\r",
    "  guild premote [player] - Premote to assisant.\n\r",
    "  guild demote [player] - Demote.\n\r",
    "  guild last - Last transaction on your account.\n\r",
];
const FOR_MASTERS: [&str; 5] = [
    "  guild desc [slot number] [desc] - Set a Description.\n\r",
    "  guild initiate [player] - Add a member.\n\r",
    "  guild premote [player] - Premote to assisant.\n\r",
    "  guild demote [player] - Demote.\n\r",
    "  guild last - Last transaction on your account.\n\r",
];
const FOR_ASSISTANTS: [&str; 2] = [
    "  guild initiate [player] - Add a member.\n\r",
    "  guild last - Last transaction on your account.\n\r",
];

fn help(game: &mut impl Telling, who: CharacterId, rank: Rank) {
    let more: &[&str] = match rank {
        Rank { is_god: true, .. } => &FOR_GODS,
        Rank {
            is_master: true, ..
        } => &FOR_MASTERS,
        Rank {
            is_assistant: true, ..
        } => &FOR_ASSISTANTS,
        _ => &[],
    };
    for line in [&[HELP], &FOR_ALL[..], more].concat() {
        game.tell(who, line);
    }
}

fn found(game: &mut impl Scene, who: CharacterId, name: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "You must specify a guild name.");
    }
    if name.len() > LONGEST_NAME {
        return game.tell(who, "Guild name too long.\n\r");
    }
    let Some(guild) = game.world().free_guild() else {
        game.tell(who, "Sorry, there are no empty guild slots.\n\r");
        return game.log(b"Attempt to add new guild to full table - expand? ");
    };
    let number = guild.number();
    let text = format!("Found an empty slot at #{number} - adding.\n\r");
    game.tell(who, text.as_bytes());
    let name = name.to_ascii_uppercase();
    game.world_mut().found_guild(guild, name.clone().into());
    if !keep(game) {
        return game.tell(who, "Unable to write to guild file!\n\r");
    }
    let end = format!(" at slot {number}.");
    game.log(&[b"New Guild: ", &name[..], end.as_bytes()].concat());
}

/// False if it was not closed.
fn close(game: &mut impl Scene, who: CharacterId, typed: &[u8]) -> bool {
    if typed.is_empty() {
        game.tell(who, "You must specify a guild number to delete.");
        return false;
    }
    let Some(guild) = Guild::from_number(typed_number(typed)) else {
        game.tell(who, "Sorry, thats not a valid guild number.\n\r");
        return false;
    };
    if !game.world().is_guild_open(guild) {
        game.tell(who, "That is not an active guild.\n\r");
        return false;
    }
    game.world_mut().close_guild(guild);
    game.tell(who, "Guild deleted.\n\r");
    keep(game);
    game.log(format!("Guild # {} deleted.", guild.number()).as_bytes());
    true
}

fn reopen(game: &mut impl Scene, who: CharacterId, typed: &[u8]) {
    if typed.is_empty() {
        return game.tell(who, "Sorry, thats not a valid guild number.\n\r");
    }
    let Some(guild) = Guild::from_number(typed_number(typed)) else {
        return game.tell(who, "That is not a valid slot number.\n\r");
    };
    let world = game.world_mut();
    if world.is_guild_open(guild) || world.about_guild(guild).is_none() {
        let text = "Sorry you can only restore deleted guilds.\n\r";
        return game.tell(who, text);
    }
    world.reopen_guild(guild);
    keep(game);
    game.tell(who, "Guild updated successfully.\n\r");
}

/// The server lets the master of a guild describe any other one as well.
fn describe(game: &mut impl Scene, who: CharacterId, typed: &[u8], description: &[u8]) {
    let guild = Guild::from_number(typed_number(typed));
    let is_open = guild.is_some_and(|guild| game.world().is_guild_open(guild));
    let refusal = match guild {
        _ if typed.is_empty() => "You need to specify a slot number.\n\r",
        _ if description.is_empty() => "Need a description after the slot number.\n\r",
        None => "That is not a valid slot number.\n\r",
        Some(_) if !is_open => "Sorry you can only set descriptions on active guilds.\n\r",
        Some(_) if description.len() > LONGEST_DESCRIPTION => {
            "Sorry, your description is too long.\n\r"
        }
        Some(guild) => {
            if let Some(about) = game.world_mut().about_guild_mut(guild) {
                about.description = description.into();
            }
            keep(game);
            return game.log(b"Guild desc updated sucessfully.");
        }
    };
    game.tell(who, refusal);
}

const NO_SUCH_GUILD: &str = "Thats an invalid guild number.(Player guilds > 0)\n\r";
const NOBODY: &str = "I cannot find that person anywhere.\n\r";
const NO_NUMBER: &str = "Need to specify a guild number after the player name\n\r";

/// Whom somebody means by a word, if they see anybody like that.
fn meant(game: &impl Scene, who: CharacterId, name: &[u8]) -> Option<CharacterId> {
    find::person(game, who, Wanted::read(name), People::HereOrInTheWorld)
}

fn is_player(game: &impl Scene, who: CharacterId) -> bool {
    let is = game.world().character(who);
    is.is_some_and(|is| is.kind() == Kind::Player)
}

/// What has been done is written down, told, and then whoever has done it is saved. The server does not
/// save the one whom it is about.
fn done(game: &mut impl Scene, who: CharacterId, name: &[u8], log: &str, told: &str) {
    game.log(&[name, log.as_bytes()].concat());
    game.tell(who, told);
    save(game, who, false);
}

fn make_master(game: &mut impl Scene, who: CharacterId, name: &[u8], typed: &[u8]) {
    if name.is_empty() {
        let text = "Need to specify WHO to make a guildmaster.\n\r";
        return game.tell(who, text);
    }
    if typed.is_empty() {
        return game.tell(who, NO_NUMBER);
    }
    let Some(guild) = Guild::from_number(typed_number(typed)) else {
        return game.tell(who, NO_SUCH_GUILD);
    };
    let Some(other) = meant(game, who, name) else {
        return game.tell(who, NOBODY);
    };
    if !is_player(game, other) {
        let text = "Cannot make a mobile into a guildmaster.\n\r";
        return game.tell(who, text);
    }
    let world = game.world_mut();
    world.enters_guild(other, Some(guild), Role::Master);
    let log = format!(" entered as guildmaster of guild #{}.", guild.number());
    done(game, who, name, &log, "Ok, they're now a guildmaster.\n\r");
}

/// The guild that a god has typed, or that somebody is in who is no god.
fn of(game: &impl Scene, who: CharacterId, rank: Rank, typed: &[u8]) -> Option<Guild> {
    match rank.is_god {
        true => Guild::from_number(typed_number(typed)),
        false => game.world().guild_of(who),
    }
}

/// Somebody is a member from now on, whatever they were before, and the guild pays for it. If a god does
/// it, the guild may have debts afterwards.
fn take_in(game: &mut impl Scene, who: CharacterId, rank: Rank, name: &[u8], typed: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "Need to specify WHO to initiate.\n\r");
    }
    if typed.is_empty() && !rank.is_master {
        return game.tell(who, NO_NUMBER);
    }
    let Some(guild) = of(game, who, rank, typed) else {
        return game.tell(who, NO_SUCH_GUILD);
    };
    let purse = Purse::Guild(guild);
    let has = game.world().gold_in(purse).unwrap_or_default();
    if !rank.is_god && has < NEW_MEMBER.into() {
        return game.tell(who, "Deposit some gold!\n\r");
    }
    let Some(other) = meant(game, who, name) else {
        return game.tell(who, NOBODY);
    };
    if !is_player(game, other) {
        let text = "Cannot initiate a mobile into a guild.\n\r";
        return game.tell(who, text);
    }
    let level = game.world().character(other).map(|is| is.life().level());
    if !rank.is_god && level.is_some_and(|level| level < GROWN_UP) {
        let text = "I'm sorry...only gods can initiate people under level 50...\n\r";
        return game.tell(who, text);
    }
    let world = game.world_mut();
    if world.guild_owes(guild, NEW_MEMBER).is_err() {
        return game.tell(who, "Deposit some gold!\n\r");
    }
    world.enters_guild(other, Some(guild), Role::Member);
    let log = format!(" initiated into guild #{}.", guild.number());
    done(game, who, name, &log, "Ok, now they're initiated.\n\r");
}

fn promote(game: &mut impl Scene, who: CharacterId, rank: Rank, name: &[u8], typed: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "Need to specify WHO to premote.\n\r");
    }
    if typed.is_empty() && rank.is_god {
        return game.tell(who, NO_NUMBER);
    }
    let Some(guild) = of(game, who, rank, typed) else {
        return game.tell(who, NO_SUCH_GUILD);
    };
    let Some(other) = meant(game, who, name) else {
        return game.tell(who, NOBODY);
    };
    if game.world().guild_of(other) != Some(guild) {
        return game.tell(who, "That player is not in your guild.\n\r");
    }
    let world = game.world_mut();
    world.enters_guild(other, Some(guild), Role::Assistant);
    let log = format!(" entered as assistant of guild #{}.", guild.number());
    let told = "Ok, they're premoted to an assistant.\n\r";
    done(game, who, name, &log, told);
}

fn demote(game: &mut impl Scene, who: CharacterId, rank: Rank, name: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "Need to specify WHO to demote.\n\r");
    }
    let own = game.world().guild_of(who);
    if own.is_none() && !rank.is_god {
        return game.tell(who, NO_SUCH_GUILD);
    }
    let Some(other) = meant(game, who, name) else {
        return game.tell(who, NOBODY);
    };
    if !rank.is_god && game.world().guild_of(other) != own {
        return game.tell(who, "That player is not in your guild.\n\r");
    }
    game.world_mut().loses_role(other);
    // The server says 5 for each guild when a god does it.
    let number = own.filter(|_| !rank.is_god).map_or(5, Guild::number);
    let log = format!(" demoted in guild #{number}.");
    done(game, who, name, &log, "Ok, they're now demoted.\n\r");
}

/// A master is in no guild any more, and not only no master.
fn end_master(game: &mut impl Scene, who: CharacterId, name: &[u8]) {
    if name.is_empty() {
        game.tell(who, "Need to tell me who to unmake gm.\n\r");
    }
    let Some(other) = meant(game, who, name) else {
        let text = "I'm sorry, I cannot find that person anywhere.\n\r";
        return game.tell(who, text);
    };
    if game.world().role_of(other) != Some(Role::Master) {
        return game.tell(who, "That player is not a guildmaster.\n\r");
    }
    let number = game.world().guild_of(other).map_or(0, Guild::number);
    let end = format!(" cleared from guild number: {number}.");
    game.log(&[b"Player: ", name, end.as_bytes()].concat());
    let world = game.world_mut();
    world.enters_guild(other, None, Role::Member);
    save(game, who, false);
}

fn balance(game: &mut impl Scene, who: CharacterId, name: &[u8]) {
    if name.is_empty() {
        return game.tell(who, "guild balance <guild>\n\r");
    }
    let Some(guild) = game.world().guild_called(name) else {
        return game.tell(who, "That there guild don't exist!!\n\r");
    };
    let world = game.world();
    let gold = world.gold_in(Purse::Guild(guild)).unwrap_or_default();
    let experience = world.about_guild(guild).map_or(0, |about| about.experience);
    let end = format!(
        " currently has $CC{gold}$CN $CRgold$CN and $CG{experience}$CN $CRexperience$CN.\n\r"
    );
    let text = [&name.to_ascii_uppercase(), end.as_bytes()].concat();
    game.tell(who, Line::Colored(&text));
}

/// A god takes gold or experience from a guild, or gives it some with a number below 0.
fn charge(game: &mut impl Scene, who: CharacterId, what: &[u8], rest: &[u8]) {
    const USAGE: &str = "guild charge <exp|gold> <guild> <amount>\n\r";
    let (name, rest) = first_that_counts(rest);
    if what.is_empty() || name.is_empty() {
        return game.tell(who, USAGE);
    }
    let Some(guild) = game.world().guild_called(&name) else {
        return game.tell(who, "Maybe you should type `guild list`?\n\r");
    };
    let (typed, _) = first_that_counts(rest);
    if typed.is_empty() {
        return game.tell(who, USAGE);
    }
    let amount = typed_number(&typed);
    let world = game.world_mut();
    let (is_done, what) = match what {
        b"exp" => (world.charge_experience(guild, amount), "experience"),
        b"gold" => (world.charge_gold(guild, amount), "gold"),
        _ => return game.tell(who, USAGE),
    };
    if !is_done {
        return game.tell(
            who,
            format!("They don't have enough {what}!!!\n\r").as_bytes(),
        );
    }
    let start = format!("{amount} {what} has been collected from ");
    let text = [start.as_bytes(), &name.to_ascii_uppercase(), b".\n\r"].concat();
    game.tell(who, &text);
    keep(game);
}

/// Who has brought and taken what, the last one first: in their guild, or in all of them for a god.
fn last(game: &mut impl Scene, who: CharacterId, rank: Rank, typed: &[u8]) {
    let count = match typed.is_empty() {
        true => 1,
        false => typed_number(typed).max(0) as usize,
    };
    let world = game.world();
    let own = world.guild_of(who);
    let all = world.log_of_guilds().latest();
    let is_theirs = |entry: &&Entry| rank.is_god || own.is_some_and(|own| entry.is_of(own));
    let mut text = Vec::new();
    for entry in all.filter(is_theirs).take(count) {
        let name = entry.of_guild().map(|guild| world.name_of_guild(guild));
        let guild = rank.is_god.then(|| name.unwrap_or_default());
        text.extend([&shown(entry, guild)[..], b"\n\r"].concat());
    }
    game.page(who, &text);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Nobody founds, closes or charges a guild, nor makes its master, but a god; and whoever is no
    /// god decides who is in one only as a master.
    #[kani::proof]
    fn only_masters_and_gods_decide() {
        let rank: Rank = kani::any();
        let n: usize = kani::any();
        kani::assume(n < WORDS.len());
        let what = WORDS[n].0;
        let may = rank.may(what);
        kani::cover!(may && !rank.is_god && what == TakeIn, "a master takes in");
        kani::cover!(may && !rank.is_god && !rank.is_master, "an assistant");
        kani::cover!(may && what == Charge, "a god charges");
        if may && !rank.is_god {
            assert!(!matches!(
                what,
                Found | Close | Reopen | MakeMaster | EndMaster | Balance | Charge
            ));
            assert!(rank.is_master || what == Last && rank.is_assistant);
        }
        assert!(may || !rank.is_god);
    }
}
