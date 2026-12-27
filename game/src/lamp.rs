//! A lamp with a genie, and figurines that come to life in the same way: `genie_lamp` in spec_obj.c. Whoever
//! wears one and rubs it is served by what is in it, until they take the lamp off.

use crate::carrying::Handling;
use crate::commands::{BOW, CommandNumber, first_that_counts};
use crate::find::unseen::real_names;
use crate::find::{self, Things, Wanted};
use crate::following;
use crate::leaving::{self, Leaver};
use crate::movement::come_into;
use crate::newcomers::{self, Making};
use crate::socials::Acting;
use crate::speech::{self, Speaking, Tone};
use crate::telling::{Act, Telling, To};
use crate::wearing;
use crate::world::live::{CharacterId, ItemId, Kind, World};
use crate::world::number::{ItemNumber, MonsterNumber};
use crate::zones::Sweeps;

const RUB: CommandNumber = CommandNumber::of("rub");
const REMOVE: CommandNumber = CommandNumber::of("remove");

/// Where a lamp has how many more times somebody comes out of it.
const TIMES: usize = 2;
/// And of what kind they are.
const GENIE: usize = 3;

/// Whether items with this number are such lamps.
pub fn is_lamp(number: ItemNumber) -> bool {
    matches!(number.0, 30_052 | 30_431..=30_438)
}

/// Somebody has typed a command where a lamp is, and this behind it. Whether it takes that: only if they wear
/// it and call it by its name.
pub fn hears(
    game: &mut (impl Making + Sweeps + Acting + Speaking + Handling),
    lamp: ItemId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if command != RUB && command != REMOVE {
        return false;
    }
    let (name, _) = first_that_counts(argument);
    let is_worn = |game: &_| find::item(game, who, Wanted::read(&name), Things::Worn) == Some(lamp);
    if !is_worn(game) {
        return false;
    }
    let Some(kind) = game.world().item(lamp).map(|lamp| lamp.values[GENIE]) else {
        return false;
    };
    let kind = MonsterNumber(kind);
    if command == RUB {
        rubs(game, who, lamp, kind);
        return true;
    }
    wearing::remove(game, who, argument);
    // A cursed one stays where it is.
    if !is_worn(game) {
        goes_back(game, who, lamp, kind);
    }
    true
}

/// The last one of this kind that has begun to follow them, wherever it is now.
fn genie_of(world: &World, who: CharacterId, kind: MonsterNumber) -> Option<CharacterId> {
    let is_one = |who: &CharacterId| {
        let is = world.character(*who);
        is.is_some_and(|is| is.kind() == Kind::Monster(kind))
    };
    world.followers(who).find(is_one)
}

fn rubs(
    game: &mut (impl Making + Sweeps + Acting + Speaking),
    who: CharacterId,
    lamp: ItemId,
    kind: MonsterNumber,
) {
    let polishes = Act::new("You polish $p.", who).with(lamp);
    if let Some(genie) = genie_of(game.world(), who, kind) {
        game.act(&polishes, To::Actor);
        let home = Act::new("$N polishes your home.", who).with(lamp);
        game.act(&home.towards(genie), To::Other);
        return speech::say(
            game,
            genie,
            b"What is your bidding, my master?",
            Tone::Plain,
        );
    }
    let left = game.world_mut().item_mut(lamp);
    let left = left.and_then(|lamp| lamp.values.get_mut(TIMES));
    let Some(left) = left.filter(|left| **left > 0) else {
        game.act(&polishes, To::Actor);
        let shines = Act::new("$n polishes $p to a bright shine.", who).with(lamp);
        return game.act(&shines.hidden(), To::Room);
    };
    *left -= 1;
    game.act(&Act::new("You rub $p.", who).with(lamp), To::Actor);
    let rubs = Act::new("$n rubs $p.", who).with(lamp);
    game.act(&rubs.hidden(), To::Room);
    let Some(genie) = newcomers::monster_or_log(game, kind) else {
        return game.tell(who, "This lamp messed up.  Please report.\n\r");
    };
    comes_out(game, who, lamp, genie);
}

/// A new one serves them for good.
fn comes_out(
    game: &mut (impl Making + Sweeps + Acting + Speaking),
    who: CharacterId,
    lamp: ItemId,
    genie: CharacterId,
) {
    if let Some(room) = game.world().room_of(who) {
        // A zone where somebody rubs a lamp is awake.
        let _ = come_into(game, genie, room);
    }
    let smoke = "\n\rA stream of smoke billows forth from $p...\n\r\
                 The smoke becomes more dense, collating into $n.\n\r";
    game.act(&Act::new(smoke, genie).with(lamp), To::Room);
    // It has just come, and nobody follows it.
    let _ = following::is_sold(game, genie, who);
    let master = real_names(game.world(), who).to_vec();
    game.acts_out(genie, BOW, &master);
    let wish = b"Your wish is my command, Master";
    speech::say(game, genie, wish, Tone::Plain);
}

fn goes_back(game: &mut impl Making, who: CharacterId, lamp: ItemId, kind: MonsterNumber) {
    let Some(genie) = genie_of(game.world(), who, kind) else {
        return;
    };
    let smoke = "$N dissapates into a cloud of smoke, which is sucked into $p.";
    let smoke = Act::new(smoke, who).with(lamp).towards(genie);
    game.act(&smoke, To::Actor);
    game.act(&smoke, To::Room);
    let back = Act::new("$n commands you back into your lamp.", who).with(lamp);
    game.act(&back.towards(genie), To::Other);
    // One that is dying already goes by its death.
    if game.world().may_be_taken(genie).is_err() {
        return;
    }
    // The room can still see the end of its fight before it parts from its master.
    if game.world().opponent(genie).is_some() {
        crate::fight::stop(game, genie);
    }
    let _ = leaving::leaves(game, Leaver::Monster(genie));
}
