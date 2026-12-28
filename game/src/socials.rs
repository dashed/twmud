//! What people do that means nothing to the game: they smile, bow, dance, pose and insult each
//! other. `act.social.c`. What is read of it is in the files of the world: [`Deeds`].

use crate::commands::{CommandNumber, whole};
use crate::find::{self, People, Wanted};
use crate::random::{Chances, Random};
use crate::telling::{Act, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, Kind};
use crate::world::template::{Deeds, Pose, Shown};

/// `MAX_MORT`: a god has every pose.
const HIGHEST_LEVEL: i32 = 125;

/// Where a monster can do such a thing by itself.
pub trait Acting: Telling {
    /// Somebody does what this command stands for: [`act_out`] with the texts of the world.
    fn acts_out(&mut self, who: CharacterId, command: CommandNumber, argument: &[u8]);
}

/// Somebody does what one of these commands stands for, to nobody or to whom they name:
/// `do_action`.
pub fn act_out(
    game: &mut impl Telling,
    deeds: &Deeds,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) {
    let Some(social) = deeds.socials.find(i32::from(command.0)) else {
        return game.tell(who, "That action is not supported.\n\r");
    };
    let name = whole(argument);
    let Some(towards) = social.towards.as_ref().filter(|_| !name.is_empty()) else {
        return show(game, who, &social.alone, social.hidden);
    };
    let Some(other) = find::person(game, who, Wanted::read(name), People::Here) else {
        return line(game, who, towards.nobody.as_bytes());
    };
    if other == who {
        return show(game, who, &towards.oneself, social.hidden);
    }
    let life = game.world().character(other).map(|other| other.life());
    if life.is_some_and(|life| i32::from(life.position().number()) < social.position) {
        let text = "$N is not in a proper position for that.";
        return game.act(&Act::new(text, who).towards(other), To::Actor);
    }
    let deed = &towards.deed;
    for (text, hidden, to) in [
        (&deed.actor, false, To::Actor),
        (&deed.room, social.hidden, To::Room),
        (&deed.other, social.hidden, To::Other),
    ] {
        let act = Act::new(text, who).towards(other);
        game.act(&Act { hidden, ..act }, to);
    }
}

/// Two high five each other: `do_highfive`. When both are gods and do not hide it, all the world reads of
/// it, and so it does when a god is their own partner.
pub fn high_five(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    let wanted = Wanted::read(whole(argument));
    let Some(other) = find::person(game, who, wanted, People::Here) else {
        return game.tell(who, "I don't see anyone here like that.\n\r");
    };
    let world = game.world();
    let shows_as_god =
        |who| world.rank(who).trust.is_god() && !world.has_chosen(who, PlayerFlags::NOWIZ);
    let are_gods = shows_as_god(who) && shows_as_god(other);
    let texts: &[(&str, bool, To)] = match (other == who, are_gods) {
        (true, true) => &[
            (
                "Time stops as the world laughs at $n for highfiving $mself.",
                false,
                To::Elsewhere,
            ),
            ("You high five yourself.", false, To::Actor),
        ],
        (true, false) => &[
            ("$n high fives $mself.", true, To::Room),
            ("You high five yourself.", false, To::Actor),
        ],
        (false, true) => &[
            (
                "$CBTime stops for a moment as $Cg$n$CB and $Cg$N$CB high five.",
                false,
                To::Elsewhere,
            ),
            (
                "Time stops for a moment as you high five $N.",
                false,
                To::Actor,
            ),
            (
                "Time stops for a moment as $n high fives you.",
                false,
                To::Other,
            ),
        ],
        (false, false) => &[
            ("$n gives you a high five.", true, To::Other),
            ("You give a hearty high five to $N.", true, To::Actor),
            ("$n and $N do a high five.", true, To::Room),
        ],
    };
    for (text, hidden, to) in texts {
        let act = Act::new(*text, who).towards(other);
        game.act(
            &Act {
                hidden: *hidden,
                ..act
            },
            *to,
        );
    }
}

/// `do_insult`
pub fn insult(game: &mut (impl Telling + Chances), who: CharacterId, argument: &[u8]) {
    let name = whole(argument);
    if name.is_empty() {
        return game.tell(who, "Sure you don't want to insult everybody.\n\r");
    }
    let Some(other) = find::person(game, who, Wanted::read(name), People::Here) else {
        return game.tell(who, "Can't hear you!\n\r");
    };
    if other == who {
        return game.tell(who, "You feel insulted.\n\r");
    }
    let world = game.world();
    let name = world
        .character(other)
        .map(|other| other.about().short_description.clone());
    let is_man = |who| {
        world
            .numbers_of(who)
            .is_some_and(|numbers| numbers.sex == 1)
    };
    let (man, to_a_man) = (is_man(who), is_man(other));
    let name = name.unwrap_or_default();
    let told = [b"You insult ", name.as_bytes(), b".\n\r"].concat();
    game.tell(who, &told);
    let text = match (game.random().number(0, 2), man, to_a_man) {
        (0, true, true) => "$n accuses you of fighting like a woman!",
        (0, true, false) => "$n says that women can't fight.",
        (0, false, true) => "$n accuses you of having the smallest.... (brain?)",
        (0, false, false) => "$n tells you that you'd loose a beautycontest against a troll.",
        (1, ..) => "$n calls your mother a bitch!",
        _ => "$n tells you to get lost!",
    };
    game.act(&Act::new(text, who).towards(other), To::Other);
    let act = Act::new("$n insults $N.", who).towards(other);
    game.act(&act.hidden(), To::Room);
}

/// One of the poses for whom somebody has become. The server has some for each of four classes, and
/// shows everybody those of the first: `do_pose`.
pub fn pose(game: &mut (impl Telling + Chances), deeds: &Deeds, who: CharacterId) {
    let Some(character) = game.world().character(who) else {
        return;
    };
    let level = match game.world().rank(who).trust.is_god() {
        true => HIGHEST_LEVEL,
        false => character.life().level().into(),
    };
    let lowest = deeds.poses.first().map_or(-1, |pose| pose.level);
    if level < lowest || character.kind() != Kind::Player {
        return game.tell(who, "You can't do that.\n\r");
    }
    let below = |pose: &&Pose| pose.level < level && pose.level > 0;
    // Somebody of the lowest level is below none, and has the first pose.
    let count = deeds.poses.iter().take_while(below).count();
    let which = game.random().number(0, count as i32 - 1);
    let Some(pose) = deeds.poses.get(which as usize) else {
        return;
    };
    let posed = &pose.of_class[0];
    game.act(&Act::new(&posed.actor, who), To::Actor);
    game.act(&Act::new(&posed.room, who), To::Room);
}

/// Something that somebody does alone.
fn show(game: &mut impl Telling, who: CharacterId, shown: &Shown, hidden: bool) {
    line(game, who, shown.actor.as_bytes());
    let act = Act::new(&shown.room, who);
    game.act(&Act { hidden, ..act }, To::Room);
}

fn line(game: &mut impl Telling, who: CharacterId, text: &[u8]) {
    game.tell(who, text);
    game.tell(who, "\n\r");
}
