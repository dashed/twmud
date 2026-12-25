//! `follow`, `shadow`, `lose`, `group` and `split`: whom somebody goes with, who is in their group, and
//! what those get of their gold.

use super::{Manner, begin, leave_group, stop};
use crate::commands::{number, without_space};
use crate::find::{self, People, Wanted};
use crate::gold::{may_give, may_give_who_has};
use crate::sight::{is_immortal, trust};
use crate::telling::{Act, Line, Phrase, Stage, Telling, To};
use crate::world::live::money::Purse;
use crate::world::live::{CharacterId, World};
use crate::world::number::RoomNumber;

/// `TRUST_IMP`
const TRUST_IMP: i32 = 9;

/// Somebody types `follow` and this behind it, or `shadow`: `do_follow` in act.move.c.
pub fn follow(game: &mut impl Stage, who: CharacterId, argument: &[u8], manner: Manner) {
    let name = without_space(argument);
    if name.is_empty() {
        return game.tell(who, "Who do you wish to follow?\n\r");
    }
    let Some(leader) = find::person(game, who, Wanted::read(name), People::Here) else {
        return game.tell(who, "I see no person by that name here!\n\r");
    };
    if let Some(master) = game.world().obeys(who) {
        let text = "But you only feel like following $N!";
        return game.act(&Act::new(text, who).towards(master), To::Actor);
    }
    if leader == who {
        return match game.world().leader(who) {
            Some(_) => stop(game, who),
            None => game.tell(who, "You are already following yourself.\n\r"),
        };
    }
    if !has_place(game, leader) {
        return game.tell(who, "That person already has way too many followers.\n\r");
    }
    if game.world().may_follow(who, leader).is_err() {
        return game.tell(who, "Sorry, but following in 'loops' is not allowed");
    }
    if !may_choose(game, who, leader) {
        return game.tell(who, "You may only follow other players!!\n\r");
    }
    begin(game, who, leader, manner).expect("both are here, and it is no circle");
}

/// Whether one more can follow a leader, who reads it if not: `CountFollowers`.
pub fn has_place(game: &mut impl Stage, leader: CharacterId) -> bool {
    let has = has_place_for_more(game.world(), leader);
    if !has {
        let text = "You can not possibly have any more followers than you do now!\n\r";
        game.tell(leader, text);
    }
    has
}

/// The same, and nobody reads anything.
pub fn has_place_for_more(world: &World, leader: CharacterId) -> bool {
    /// It is for one more in a room where only so many are wanted.
    const NARROW: (RoomNumber, usize) = (RoomNumber(500), 10);
    const MOST: usize = 50;

    let room = world.room_of(leader).and_then(|room| world.room(room));
    let most = match room.is_some_and(|room| room.number() == NARROW.0) {
        true => NARROW.1,
        false => MOST,
    };
    world.followers(leader).count() < most
}

/// Gods follow anybody, and others only players: `CanFollow`.
fn may_choose(game: &impl Stage, who: CharacterId, leader: CharacterId) -> bool {
    let is = |who| game.world().character(who);
    is(who).is_some_and(|is| is_immortal(is, &game.world().rank(who)))
        || is(leader).is_some_and(|is| is.is_player())
}

/// Somebody types `lose` and this behind it: `do_lose` in act.move.c. The others no longer follow
/// them.
pub fn lose(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let name = argument.iter().position(|byte| *byte != b' ');
    let name = name.map_or(&b""[..], |at| &argument[at..]);
    let say = |game: &mut _, text| Telling::tell(game, who, Line::Colored(text));
    if name.is_empty() {
        return say(game, b"Syntax is \"lose <[name] | all>\"\n\r");
    }
    if name == b"all" {
        let followers: Vec<_> = game.world().followers(who).collect();
        return followers.into_iter().for_each(|one| stop(game, one));
    }
    let Some(other) = find::person(game, who, Wanted::read(name), People::Here) else {
        return say(game, b"You can't find that person here!\n\r");
    };
    if game.world().leader(other) != Some(who) {
        let sex = game.world().numbers_of(other).map(|numbers| numbers.sex);
        let text = match sex.unwrap_or_default() {
            0 => b"it hasn't following you.\n\r".as_slice(),
            1 => b"he hasn't following you.\n\r",
            _ => b"she hasn't following you.\n\r",
        };
        return say(game, text);
    }
    stop(game, other);
}

/// Somebody types `group` and this behind it: `do_group` in act.other.c. Without a name, they read
/// who is in their group. With one, that one is in it from now on, or no longer.
pub fn group(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let name = without_space(argument);
    if name.is_empty() {
        return show_group(game, who);
    }
    let Some(other) = find::person(game, who, Wanted::read(name), People::Here) else {
        return game.tell(who, "No one here by that name.\n\r");
    };
    let say = |text: &'static str, actor, other| Act::new(text, actor).towards(other);
    let world = game.world();
    if world.leader(who).is_some() {
        let text = "You can not enroll group members without being head of a group.";
        return game.act(&Act::new(text, who), To::Actor);
    }
    if world.may_take_in(who, other).is_err() {
        let text = "$N must follow you, to enter the group";
        return game.act(&say(text, who, other), To::Actor);
    }
    if world.group_of(other).is_some() {
        return leave_group(game, other, who);
    }
    if is_lesser_god(game, other) {
        let text = "You really don't want $n in your group.";
        return game.act(&Act::new(text, other), To::Actor);
    }
    if is_lesser_god(game, who) {
        let text = "Now now.  That would be CHEATING!";
        return game.act(&Act::new(text, who), To::Actor);
    }
    let text = "$n is now a member of $N's group.";
    game.act(&say(text, other, who), To::Room);
    let text = "You are now a member of $N's group.";
    game.act(&say(text, other, who), To::Actor);
    if other != who {
        game.act(&say("$N is now in your group!", who, other), To::Actor);
    }
    let taken_in = game.world_mut().take_in(who, other);
    taken_in.expect("they follow, and telling changes nothing");
}

/// Somebody types `split` and this behind it: `do_split` in act.other.c. So many of their coins are
/// for all of their group who are in the room, and each gets as much as the others.
pub fn split(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let Some(group) = world.group_of(who) else {
        return game.tell(who, "You must be member of a group to split !\n\r");
    };
    let hand = world.gold_in(Purse::Hand(who)).unwrap_or_default();
    let coins = number(argument).and_then(|coins| u32::try_from(coins).ok());
    let Some(coins) = coins.filter(|coins| i64::from(*coins) <= hand) else {
        return game.tell(who, "You can't split more than you have !\n\r");
    };
    let room = world.room_of(who);
    let here = |one: &CharacterId| world.room_of(*one) == room;
    let members: Vec<_> = group.members.into_iter().filter(here).collect();
    let others: Vec<_> = members.iter().copied().filter(|one| *one != who).collect();
    let is_full = |one: &CharacterId| *one != group.leader && !may_give(game, who, *one);
    let full: Vec<_> = others.iter().copied().filter(is_full).collect();

    let name = world.character(who).map(|is| &is.about().short_description);
    let name = name.cloned().unwrap_or_default();
    if coins > 500_000 {
        game.log(
            &[
                name.as_bytes(),
                format!(" just split {coins} coins.").as_bytes(),
            ]
            .concat(),
        );
    }
    game.tell(who, &format!("You split {coins} coins.\n\r"));
    let split = game.world_mut().split(who, &others, &full, coins);
    let split = split.expect("they have so many");
    let share = split.share;
    let text = format!(" splits {coins} coins.\n\rYou receive {share} of them.\n\r");
    let text = [name.as_bytes(), text.as_bytes()].concat();
    // Whoever splits has what is left for now, and is asked in their turn whether they may have more.
    let mut left = hand - i64::from(share) * members.len() as i64;
    for one in members {
        let has_room = match one == who {
            true => one == group.leader || may_give_who_has(game, who, who, left),
            false => !split.without.contains(&one),
        };
        if has_room {
            if one != who {
                game.tell(one, &text);
            }
            continue;
        }
        left += i64::from(share);
        game.tell(
            one,
            "You can not possibly carry any more coins!  Visit a bank.\n\r",
        );
        if one == who {
            game.tell(who, &text);
            continue;
        }
        let is = game.world().character(one);
        let full = is.map_or(&b""[..], |is| is.about().short_description.as_bytes());
        let full = [full, b" can not possibly carry any more coins!\n\r"].concat();
        game.tell(who, &full);
    }
}

/// Any god but the highest.
fn is_lesser_god(game: &impl Stage, who: CharacterId) -> bool {
    let rank = game.world().rank(who);
    let is = game.world().character(who);
    rank.trust != 0 && is.is_some_and(|is| trust(is, &rank) < TRUST_IMP)
}

fn show_group(game: &mut impl Stage, who: CharacterId) {
    let Some(group) = game.world().group_of(who) else {
        return game.tell(who, "But you are a member of no group?!\n\r");
    };
    game.tell(who, "Your group consists of:\n\r");
    let head = format!(
        "{:>10} {:>15} {:>10} {:>6} {:>6} {:>6}\n\r",
        "", "Name", "Level", "HP", "Mana", "Move"
    );
    game.tell(who, Line::Plain(head.as_bytes()));
    for one in &group.members {
        let leads = *one == group.leader;
        if let Some(text) = in_the_list(game.world(), *one, leads) {
            game.act(&Act::new(text, who).towards(*one), To::Actor);
        }
    }
}

/// How one of a group stands in the list of it.
fn in_the_list(world: &World, who: CharacterId, leads: bool) -> Option<Phrase> {
    let is = world.character(who)?;
    let name = is.about().short_description.as_bytes();
    // An empty line comes after the leader.
    let (before, width, after) = match leads {
        true => ("$CGLeader:    ", 15, "\n\r"),
        false => ("$CG", 26, ""),
    };
    let space = " ".repeat(width - name.len().min(width));
    let mut text = Phrase::from(before).words(space.as_bytes()).words(name);
    for (color, width, number) in [
        (" $CY", 10, i32::from(is.life().level())),
        (" $CR", 6, is.life().hit_points()),
        (" $CM", 6, is.energy().mana().into()),
        (" $CC", 6, is.energy().movement().into()),
    ] {
        text = text
            .then(color)
            .words(format!("{number:>width$}").as_bytes());
    }
    Some(text.then(after))
}
