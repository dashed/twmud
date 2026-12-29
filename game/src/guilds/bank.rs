//! The bank of the guilds: `SPECIAL(guild_bank)` in guilds.c. Whoever stands in its room brings a guild
//! gold or experience, takes gold of their own guild if they are trusted with it, and asks what it has.

use super::log;
use super::{All, File, Scene};
use crate::bank::{BALANCE, DEPOSIT, WITHDRAW};
use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, begins, first_that_counts, number};
use crate::find::unseen::real_names;
use crate::gold::{MOST_IN_HAND, may_give_who_has};
use crate::player::saving::handover::Outcome;
use crate::player::saving::{Owner, save_here, write_both};
use crate::telling::Telling;
use crate::world::live::guilds::log::Deed;
use crate::world::live::money::Purse;
use crate::world::live::{Character, CharacterId, Guild, Role};

/// Somebody has typed a command there, and this behind it. Whether the bank takes it. Some of what it
/// refuses it does not take, and then they read besides that there is no bank here.
pub fn command(
    game: &mut impl Scene,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if !matches!(command.0, DEPOSIT..=BALANCE) {
        return false;
    }
    let is_player = |is: &Character| is.player().is_some();
    if !game.world().character(who).is_some_and(is_player) {
        let text = "I'm sorry, but we don't deal with monsters!  Shoo!\n\r";
        game.tell(who, text);
        return true;
    }
    match command.0 {
        DEPOSIT => deposit(game, who, argument),
        WITHDRAW => withdraw(game, who, argument),
        _ => {
            balance(game, who, argument);
            true
        }
    }
}

/// The number that is typed there. The server counts in 32 bits without a sign, so what is below 0 is
/// more than anybody has.
fn amount(typed: &[u8]) -> u32 {
    number(typed).unwrap_or(0) as u32
}

/// `deposit gold 500`, to the own guild or to the one that is named behind it.
fn deposit(game: &mut impl Scene, who: CharacterId, argument: &[u8]) -> bool {
    let (what, rest) = first_that_counts(argument);
    let (typed, rest) = first_that_counts(rest);
    let (name, _) = first_that_counts(rest);
    let amount = amount(&typed);
    let own = game.world().guild_of(who);
    let named = game.world().guild_called(&name);
    let is_open = |guild: &Guild| !name.is_empty() && game.world().is_guild_open(*guild);
    let (guild, refusal) = match rest.is_empty() {
        true => (own, "You must specify a guild.\n\r"),
        false => (
            named.filter(is_open),
            "You must specify an active guild!\n\r",
        ),
    };
    let Some(guild) = guild else {
        game.tell(who, refusal);
        return true;
    };
    let is_experience = begins(&what, "exp");
    if !is_experience && !begins(&what, "gold") {
        return false;
    }
    if amount == 0 {
        game.tell(who, "Go away, you bother me.\n\r");
        return true;
    }
    let deed = match is_experience {
        true => Deed::BringsExperience,
        false => Deed::BringsGold,
    };
    if !does(game, who, guild, deed, amount) {
        game.tell(who, "You don't have enough for that!\n\r");
    }
    true
}

/// Whoever stands in the bank, and is found there the next time.
struct Customer(CharacterId);

impl<G: Scene> Owner<G> for Customer {
    fn is_written(&self, game: &mut G) -> bool {
        save_here(game, self.0)
    }

    fn keeps_it(&self, game: &G) -> bool {
        self.0.keeps_it(game)
    }

    fn name(&self, game: &G) -> Vec<u8> {
        self.0.name(game)
    }
}

/// Somebody brings a guild something, or takes gold of it. It has moved when both files have it. If the
/// first of them cannot be written nothing has, and they read that. False, and nobody reads anything,
/// if there is not so much of it, or no room for it.
fn does(game: &mut impl Scene, who: CharacterId, guild: Guild, deed: Deed, amount: u32) -> bool {
    let done = game.world_mut().does_at_bank(who, guild, deed, amount);
    let Some(done) = done else {
        return false;
    };
    let customer = Customer(who);
    let written = match deed {
        Deed::BringsExperience | Deed::BringsGold => write_both(game, &customer, &All),
        Deed::TakesGold => write_both(game, &All, &customer),
    };
    match written {
        Outcome::Written => {}
        Outcome::Recovering => return true,
        Outcome::Refused => {
            game.world_mut().undoes_at_bank(done);
            let text = "The bank cannot write this down now, so nothing has changed hands.\n\r";
            game.tell(who, text);
            return true;
        }
    }
    game.tell(who, "Thank you.\n\r");
    let world = game.world();
    if world.guild_of(who) == Some(guild) {
        let (whose, now) = match deed {
            Deed::BringsExperience => {
                let about = world.about_guild(guild);
                ("The", about.map_or(0, |about| about.experience))
            }
            Deed::BringsGold | Deed::TakesGold => {
                let gold = world.gold_in(Purse::Guild(guild));
                ("Your", gold.unwrap_or_default())
            }
        };
        game.tell(who, format!("{whose} balance is {now}.\n\r").as_bytes());
    }
    write_down(game, who, deed, amount, guild);
    true
}

fn withdraw(game: &mut impl Scene, who: CharacterId, argument: &[u8]) -> bool {
    let amount = amount(argument);
    let Some(guild) = game.world().guild_of(who) else {
        game.tell(who, "Get a guild!\n\r");
        return true;
    };
    let role = game.world().role_of(who);
    if !matches!(role, Some(Role::Master | Role::Assistant)) {
        game.tell(who, "You are not allowed to withdraw.\n\r");
        return true;
    }
    let (hand, purse) = (Purse::Hand(who), Purse::Guild(guild));
    let in_hand = game.world().gold_in(hand).unwrap_or_default();
    if in_hand > MOST_IN_HAND {
        let text = "You are carrying over 2 million gold!!  Deposit it or lose it!\n\r";
        game.tell(who, text);
    }
    let has = game.world().gold_in(purse).unwrap_or_default();
    if i64::from(amount) > has {
        let text = "You don't have enough in the bank for that!\n\r";
        game.tell(who, text);
        return true;
    }
    if amount == 0 {
        game.tell(who, "Go away, you bother me.\n\r");
        return true;
    }
    // It may not fit, either.
    let may_have = may_give_who_has(game, who, who, in_hand);
    if !may_have || !does(game, who, guild, Deed::TakesGold, amount) {
        let text = "You can not possibly carry any more coins!  Make deposit.\n\r";
        game.tell(who, text);
        return false;
    }
    true
}

/// What the own guild has, or for a god the one with this number.
fn balance(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let guild = match (argument.is_empty(), world.rank(who).trust != 0) {
        (true, _) => match world.guild_of(who) {
            Some(guild) => Some(guild),
            None => return game.tell(who, "Get a guild.\n\r"),
        },
        (false, true) => match Guild::from_number(number(argument).unwrap_or(0)) {
            Some(guild) => Some(guild),
            None => return game.tell(who, "That is not a valid guild number.\n\r"),
        },
        // A mortal who asks for another one reads of none.
        (false, false) => None,
    };
    let gold = guild.and_then(|guild| world.gold_in(Purse::Guild(guild)));
    let about = guild.and_then(|guild| world.about_guild(guild));
    let (gold, experience) = (
        gold.unwrap_or_default(),
        about.map_or(0, |about| about.experience),
    );
    let text = format!("Your guild has collected {gold} Gold, and {experience} Exp.\n\r");
    game.tell(who, text.as_bytes());
}

/// `glog`
fn write_down(game: &mut impl Scene, who: CharacterId, deed: Deed, amount: u32, guild: Guild) {
    let name = real_names(game.world(), who).to_vec();
    let all = game.world_mut().log_of_guilds_mut();
    all.add(&name, deed, amount, guild);
    let bytes = log::write(all);
    if !game.writes(File::Log, &bytes) {
        all_gods_read(game, "Error writing guildlogfile");
    }
}
