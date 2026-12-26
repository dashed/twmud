//! What a god decides about how somebody stands with others: `judge`, `noshout` and `nohassle`, all of them
//! in act.wizard.c.

use super::whom::{Judge, NoHassle, NoShout, right};
use crate::commands::{begins, first_that_counts, whole};
use crate::find::{Among, Found, People, Wanted, person_or_item, unseen};
use crate::sight::can_see;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{Character, CharacterId};

const KILLER: PlayerFlags = PlayerFlags::PKILLER;
const LOSER: PlayerFlags = PlayerFlags::LOSER;
const THIEF: PlayerFlags = PlayerFlags::THIEF;

/// Each word with what it changes, and what somebody is then.
const VERDICTS: [(&str, &[PlayerFlags], bool, &str); 7] = [
    ("killer", &[KILLER], true, "a killer"),
    ("nokiller", &[KILLER], false, "not a killer"),
    ("loser", &[LOSER], true, "open season"),
    ("noloser", &[LOSER], false, "not open season"),
    ("thief", &[THIEF], true, "a thief"),
    ("nothief", &[THIEF], false, "not a thief"),
    ("innocent", &[THIEF, KILLER, LOSER], false, "innocent"),
];

/// Somebody is a killer or a thief, or no longer: `do_judge`. Without a word behind the name it says what
/// they are.
pub fn judge(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, behind) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "Who do you wish to judge?\n\r");
    }
    let Some(other) = unseen::person(game.world(), Wanted::read(&name)) else {
        return game.tell(who, "Can't find that person.\n\r");
    };
    if !game
        .world()
        .character(other)
        .is_some_and(Character::is_player)
    {
        return game.tell(who, "That's just a foolish mob!\n\r");
    }
    let Ok(right) = right::<Judge>(game.world(), who, other) else {
        return game.tell(who, "They appeal to a higher court, themselves...\n\r");
    };
    let (word, _) = first_that_counts(behind);
    if word.is_empty() {
        let are = [
            (LOSER, "It's open season on them.\n\r"),
            (KILLER, "That person is a killer.\n\r"),
            (THIEF, "That person is a thief.\n\r"),
        ];
        let is = |(flag, _): &(PlayerFlags, _)| game.world().has_chosen(right.to(), *flag);
        let guilty: String = are.into_iter().filter(is).map(|(_, text)| text).collect();
        let text = match guilty.is_empty() {
            true => "That person is innocent.\n\r",
            false => &guilty,
        };
        return game.tell(who, text);
    }
    let meant = VERDICTS.iter().find(|(name, ..)| begins(&word, name));
    let Some((_, flags, on, verdict)) = meant else {
        return game.tell(who, "Judge them how?\n");
    };
    for flag in *flags {
        game.world_mut().choose(right.to(), *flag, *on);
    }
    let texts = [
        ("You judge $N ", To::Actor),
        ("$n has judged you ", To::Other),
        ("$n has judged $N ", To::Elsewhere),
    ];
    for (text, to) in texts {
        let text = Phrase::from(text).then(verdict);
        game.act(&Act::new(text, who).towards(right.to()), to);
    }
}

/// Whom these words mean, wherever they are.
fn meant(game: &impl Stage, who: CharacterId, argument: &[u8]) -> Option<CharacterId> {
    let among = Among {
        people: Some(People::HereOrInTheWorld),
        ..Among::default()
    };
    match person_or_item(game, who, argument, among)? {
        Found::Person(other) => Some(other),
        Found::Item(_) => None,
    }
}

const NOBODY: &str = "Couldn't find any such creature.\n\r";

fn objects(game: &mut impl Stage, who: CharacterId, other: CharacterId) {
    let text = "$E might object to that.. better not.";
    game.act(&Act::new(text, who).towards(other), To::Actor);
}

/// Somebody cannot shout any more, or can again: `do_noshout`.
pub fn noshout(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let found = meant(game, who, argument).filter(|other| can_see(game, who, *other));
    let Some(other) = found else {
        return game.tell(who, NOBODY);
    };
    let Ok(right) = right::<NoShout>(game.world(), who, other) else {
        return objects(game, who, other);
    };
    let silent = !game.world().has_chosen(other, PlayerFlags::NOSHOUT);
    let (theirs, own) = match silent {
        true => (
            "The gods take away your ability to shout!\n\r",
            "NOSHOUT set.\n\r",
        ),
        false => ("You can shout again.\n\r", "NOSHOUT removed.\n\r"),
    };
    game.tell(other, theirs);
    game.tell(who, own);
    let world = game.world_mut();
    world.choose(right.to(), PlayerFlags::NOSHOUT, silent);
}

/// No monster begins a fight with this god, or they do again: `do_nohassle`. For somebody else a god can
/// only end it.
pub fn nohassle(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let is_own = whole(argument).is_empty();
    let found = match is_own {
        true => Some(who),
        false => meant(game, who, argument),
    };
    let Some(other) = found else {
        return game.tell(who, NOBODY);
    };
    let Ok(right) = right::<NoHassle>(game.world(), who, other) else {
        return objects(game, who, other);
    };
    let safe = !game.world().has_chosen(other, PlayerFlags::NOHASSLE);
    let text = match (safe, is_own) {
        (false, true) => "You can now be hassled again.\n\r",
        (false, false) => {
            game.tell(who, "NOHASSLE removed.\n\r");
            "You can now be hassled again.\n\r"
        }
        (true, true) => "From now on, you won't be hassled.\n\r",
        (true, false) => {
            let text = "The implementor won't let you set this on mortals...\n\r";
            return game.tell(who, text);
        }
    };
    game.tell(other, text);
    let world = game.world_mut();
    world.choose(right.to(), PlayerFlags::NOHASSLE, safe);
}
