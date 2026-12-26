//! What a god does for a player, and once against them: levels, experience, health, things that are lent, and
//! a life that begins again. `do_advance`, `do_remort`, `do_reroll`, `do_restore`, `do_expset`, `do_reimburse`
//! and `do_absolve` in act.wizard.c.
//!
//! None of them asks whether a god may touch somebody: they are no harm, but for `reincarnate`.

use super::{Field, between};
use crate::carrying::Handling;
use crate::channels::log::{Entry, Gods, Subject, logs};
use crate::class::Class;
use crate::commands::{begins, first_that_counts, whole, without_sign};
use crate::find::unseen::{self, real_names};
use crate::find::{People, Wanted, person};
use crate::lent;
use crate::newcomers::Making;
use crate::player::saving::{Saving, save};
use crate::presence::gains;
use crate::recovery;
use crate::sight::can_see;
use crate::slot::Slot;
use crate::spells::things::purify;
use crate::spells::working::Magic;
use crate::telling::{Act, Line, Stage, Telling, To};
use crate::wearing::take_off;
use crate::world::live::{Character, CharacterId, TooEarly, World};
use crate::world::trust;
use rules::experience::HIGHEST_MORTAL;

/// Whom these words mean in the room of the god.
fn here(game: &impl Stage, who: CharacterId, name: &[u8]) -> Option<CharacterId> {
    person(game, who, Wanted::read(name), People::Here)
}

fn is_lord(world: &World, who: CharacterId) -> bool {
    world.rank(who).trust >= trust::LORD
}

/// The class whose name begins like this, in the order in which the server looks for it.
pub(super) fn by_name(word: &[u8]) -> Option<Class> {
    const NAMES: [(&str, Class); 11] = [
        ("mage", Class::Mage),
        ("cleric", Class::Cleric),
        ("warrior", Class::Warrior),
        ("thief", Class::Thief),
        ("knight", Class::Paladin),
        ("druid", Class::Druid),
        ("psionist", Class::Psionicist),
        ("ranger", Class::Ranger),
        ("shifter", Class::Shifter),
        ("monk", Class::Monk),
        ("bard", Class::Bard),
    ];
    let found = NAMES.iter().find(|(name, _)| begins(word, name));
    found.map(|(_, class)| *class)
}

/// Somebody reaches a higher level at once.
pub fn advance(game: &mut impl Making, who: CharacterId, argument: &[u8]) {
    if !game.world().is_themselves(who) {
        return;
    }
    let (name, behind) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "Advance who?\n\r");
    }
    let Some(other) = here(game, who, &name) else {
        return game.tell(who, "That player is not here.\n\r");
    };
    if !game.world().is_themselves(other) {
        return game.tell(who, "NO! Not on NPC's.\n\r");
    }
    let (word, behind) = first_that_counts(behind);
    if word.is_empty() {
        let text = "Syntax is advance <name> <M|C|W|T|K|D|S|R|H|O|B> <level>\n\r";
        return game.tell(who, text);
    }
    let Some(class) = word.first().copied().and_then(Class::by_letter) else {
        let text = "Syntax is advance <name> <M|C|W|T|P|D|S|R|H|O|B> <level>\n\r";
        return game.tell(who, text);
    };
    if !game.world().has_class(other, class) {
        return game.tell(who, "This player does not have that class.\n\r");
    }
    let (word, _) = first_that_counts(behind);
    if word.is_empty() {
        return game.tell(who, "You must supply a level number.\n\r");
    }
    let Some(level) = without_sign(&word) else {
        return game.tell(who, "Level must be a positive integer.\n\r");
    };
    let level = level as i32;
    if level <= level_in(game.world(), other, class) {
        return game.tell(who, "Illegal advance level.\n\r");
    }
    if !is_lord(game.world(), who) {
        return game.tell(who, "Thou art not godly enough.\n\r");
    }
    if level > u8::MAX.into() {
        let text = "Thats beyond is the highest possible level.\n\r";
        return game.tell(who, text);
    }
    game.tell(who, "You feel generous.\n\r");
    let text = "$n makes some strange gestures around $N.";
    game.act(&Act::new(text, who).towards(other), To::Room);
    while level_in(game.world(), other, class) < level && gains(game, other, class).is_some() {}
    game.tell(who, "Character is now advanced.\n\r");
}

fn level_in(world: &World, who: CharacterId, class: Class) -> i32 {
    let classes = world.classes_of(who);
    classes.map_or(0, |is| is.levels.of(class).into())
}

/// Somebody with the highest level of mortals begins a new life, with a second class.
pub fn reincarnate(game: &mut impl Handling, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if !world.is_themselves(who) || !is_lord(world, who) {
        return;
    }
    let (name, behind) = first_that_counts(argument);
    let (word, _) = first_that_counts(behind);
    if name.is_empty() {
        return game.tell(who, "Reincarnate who?\n\r");
    }
    let Some(other) = here(game, who, &name) else {
        return game.tell(who, "That player is not here.\n\r");
    };
    if !game.world().is_themselves(other) {
        return game.tell(who, "You can't do that on MOBs.\n\r");
    }
    let classes = game.world().classes_of(other);
    if !classes.is_some_and(|classes| classes.count() == 1) {
        return game.tell(who, "The char must be a pure class.\n\r");
    }
    let Some(class) = by_name(&word) else {
        return game.tell(who, "That's not an acceptible class\n\r");
    };
    match game.world_mut().begins_again(other, class) {
        Ok(()) => {}
        Err(TooEarly::IsOfThatClass) => {
            return game.tell(who, "They have that class already.\n\r");
        }
        Err(TooEarly::Level(level)) => {
            let text = format!("Target must be level {HIGHEST_MORTAL}, not {level}\n\r");
            return game.tell(who, text.as_bytes());
        }
    }
    for slot in Slot::ALL {
        take_off(game, other, slot, false);
    }
    game.world_mut().is_weaker(other);
    let world = game.world();
    let name = real_names(world, other).to_vec();
    let log = [&name[..], b" was just remorted by ", real_names(world, who)].concat();
    logs(game, Entry::new(Subject::Gods, Gods::All, &log));
    let text = "$CWYou find yourself suddenly weaker, yet with more potential.\n\r";
    game.tell(other, Line::Colored(text.as_bytes()));
    if let Some(room) = game.world().room_of(other) {
        let text = [
            b"$CW",
            &name[..],
            b" is suddenly filled with potential.\n\r",
        ]
        .concat();
        game.tell_room(room, Line::Colored(&text), &[other]);
    }
}

/// The abilities of a player were to be drawn anew. Nobody has ever written that.
pub fn reroll(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if !game.world().is_themselves(who) {
        return;
    }
    let typed = whole(argument);
    if typed.is_empty() {
        return game.tell(who, "Whom do you wish to reroll?\n\r");
    }
    let found = unseen::person(game.world(), Wanted::read(typed));
    let is_seen = |other: &_| !game.world().is_themselves(*other) || can_see(game, who, *other);
    let text = match found.filter(is_seen) {
        None => "No-one by that name in the world.\n\r",
        Some(other) if !game.world().is_themselves(other) => "You can not reroll mobs.\n\r",
        Some(_) => "reroll is broken.  Bug Stil to fix it.\n\r",
    };
    game.tell(who, text);
}

/// Anybody is well again, and a player neither hungry nor thirsty. Whoever may create things has every gift.
pub fn restore(game: &mut impl recovery::Scene, who: CharacterId, argument: &[u8]) {
    let typed = whole(argument);
    if typed.is_empty() {
        return game.tell(who, "Who do you wish to restore?\n\r");
    }
    let found = unseen::person(game.world(), Wanted::read(typed));
    let Some(other) = found.filter(|other| can_see(game, who, *other)) else {
        return game.tell(who, "No-one by that name in the world.\n\r");
    };
    let most = recovery::most(game, other);
    let world = game.world_mut();
    recovery::lacks_nothing(world, other, most);
    if world.character(other).is_some_and(Character::is_player) {
        world.is_fed(other);
        if world.rank(other).trust >= trust::CREATOR {
            world.has_every_gift(other);
        }
    }
    game.tell(who, "Done.\n\r");
    let text = "You have been fully healed by $N!";
    game.act(&Act::new(text, other).towards(who), To::Actor);
}

/// Somebody gets experience, or loses it. `exp auth` says how much a god can give at once.
pub fn exp(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if !world.is_themselves(who) {
        return;
    }
    let (name, behind) = first_that_counts(argument);
    let (typed, _) = first_that_counts(behind);
    let most = world.most_granted();
    match &name[..] {
        b"auth" if !typed.is_empty() && is_lord(world, who) => {
            return match Field::Experience.number(&typed) {
                Ok(most) => {
                    let most = most.number();
                    game.world_mut().lets_gods_grant(most);
                    let text = format!("Max exp reimb set to {most}. \n\r");
                    game.tell(who, text.as_bytes());
                }
                Err(why) => game.tell(who, why.to_string().as_bytes()),
            };
        }
        b"amount" => {
            let text = format!("Max exp reimb is {most}. \n\r");
            return game.tell(who, text.as_bytes());
        }
        b"" | b"help" => return explains(game, who),
        _ if typed.is_empty() => return explains(game, who),
        _ => {}
    }
    let Some(other) = person(game, who, Wanted::read(&name), People::HereOrInTheWorld) else {
        return game.tell(who, "That player is not around \n\r");
    };
    let Some(is) = game.world().character(other).filter(|is| is.is_player()) else {
        return game.tell(who, "Only players need to be reimbursed \n\r");
    };
    let has = is.life().experience();
    let by = match between("exp", &typed, -has..=i32::MAX.into()) {
        Ok(by) => by,
        Err(why) => return game.tell(who, why.to_string().as_bytes()),
    };
    if by > most {
        return game.tell(who, "Value is too high. \n\r");
    }
    let text = match game.world_mut().is_granted(other, by.into()) {
        true => "Done \n\r",
        false => "That character doesn't need reimbursing! \n\r",
    };
    game.tell(who, text);
}

fn explains(game: &mut impl Stage, who: CharacterId) {
    for line in [
        " exp player value  adds on to players experience the amount of value.\n\r",
        " exp amount will give you the current max.\n\r",
        " exp auth will allow you to change the current max.\n\r",
    ] {
        game.tell(who, line);
    }
}

/// Somebody who has lost their things is lent others: [`lent`].
pub fn reimburse(game: &mut (impl Making + Saving), who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "Reimburse who?\n\r");
    }
    let Some(other) = here(game, who, &name) else {
        return game.tell(who, "That player is not here.\n\r");
    };
    let is = game.world().character(other);
    let Some(player) = is.and_then(|is| is.player()) else {
        return game.tell(who, "You can't reimburse an NPC.\n\r");
    };
    if player.is_god() {
        return game.tell(who, "Why would you want to reimburse that person?\n\r");
    }
    let level = is.map_or(0, |is| is.life().level());
    lent::lends(game, other, level);
    game.tell(other, "The gods take pity and reequip you.\n\r");
    game.tell(who, "You reequip them.\n\r");
    save(game, other, true);
}

/// Nothing that somebody has on them is cursed any more.
pub fn absolve(game: &mut impl Magic, who: CharacterId, argument: &[u8]) {
    let Some(other) = here(game, who, argument) else {
        let text = "I don't see anyone here like that.";
        return game.act(&Act::new(text, who).hidden(), To::Actor);
    };
    purify(game, who, other);
}
