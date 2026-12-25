//! How others see a god: as they come and go, by what they say of themselves with `poofin` and `poofout`,
//! `stealth` and `invisible`. All of it is act.wizard.c.

use super::whom::{Right, Stealth, right, trust};
use crate::commands::{number, without_space};
use crate::find::{self, Found, People};
use crate::save::ShortText;
use crate::sight::is_immortal;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, Poof, World};
use crate::world::trust::LORD;

/// The most bytes that a poof has.
const LONGEST_POOF: usize = 150;

/// Those in the room read that a god comes or goes. Of one who is unseen and in `stealth`, only those
/// read it who see them.
pub(super) fn comes_or_goes(game: &mut impl Telling, who: CharacterId, which: Poof) {
    let world = game.world();
    let below = i32::from(world.unseen_below(who));
    let is_secret = world.has_chosen(who, PlayerFlags::STEALTH) && below != 0;
    let text = match (world.poof(who, which), which) {
        (Some(own), _) => Phrase::from(&own),
        (None, Poof::Departure) if is_secret => "$n steps into the shadows.".into(),
        (None, Poof::Departure) => "$Cg$n$Cb steps into the shadows.".into(),
        (None, Poof::Arrival) => "$Cg$n$Cb slowly fades into existence.".into(),
    };
    let act = Act::new(text, who);
    if !is_secret {
        return game.act(&act, To::Room);
    }
    let Some(room) = world.room_of(who) else {
        return;
    };
    let sees = |other: &CharacterId| *other != who && trust(world, *other) >= below;
    let others: Vec<_> = world.people(room).filter(sees).collect();
    for other in others {
        game.act(&act.clone().towards(other), To::Other);
    }
}

/// A god says what others read as they come or go: `do_poofin` and `do_poofout`.
pub fn poof(game: &mut impl Stage, who: CharacterId, which: Poof, argument: &[u8]) {
    let (title, name, back) = match which {
        Poof::Arrival => ("Poofin", "poofin", "Poofin set back to normal.\n\r"),
        Poof::Departure => ("Poofout", "poofout", "Poofout returned to normal.\n\r"),
    };
    // The space behind the command is no part of it.
    let Some((_, typed)) = argument.split_first() else {
        let text = format!(
            "{title} <definition>\n\r \
             Use ~N for your name and ~H for his or her depending on \
             your sex.\n\r Type '{name} def' to use the default \
             string, and type\n\r '{name} show' to see what it is \
             currently set to.\n\r"
        );
        return game.tell(who, &text);
    };
    match typed {
        b"def" => {
            game.world_mut().sets_poof(who, which, None);
            game.tell(who, back);
            if which == Poof::Arrival && game.world().has_chosen(who, PlayerFlags::MASK) {
                game.tell(who, "You are no longer in mask mode.\n\r");
                game.world_mut().choose(who, PlayerFlags::MASK, false);
            }
        }
        b"show" => {
            let text = match game.world().poof(who, which) {
                Some(own) => [own.as_bytes(), b"\n\r"].concat(),
                None => format!("Your {name} is the default.\n\r").into_bytes(),
            };
            game.tell(who, &text);
        }
        _ => {
            let kept = &typed[..typed.len().min(LONGEST_POOF)];
            if kept.len() < typed.len() {
                let start = b"String too long.  Truncated to:\n\r";
                game.tell(who, &[start, kept, b"\n\r"].concat());
            }
            let text = ShortText::cut(&with_codes(kept)).0;
            game.world_mut().sets_poof(who, which, Some(text));
            game.tell(who, "Ok.\n\r");
        }
    }
}

/// `~N` is the name of the god and `~H` his or her. What else is behind a `~` goes, with it: `dsearch`.
fn with_codes(typed: &[u8]) -> Vec<u8> {
    let mut parts = typed.split(|byte| *byte == b'~');
    let mut text = parts.next().unwrap_or_default().to_vec();
    while let Some(part) = parts.next() {
        match part.split_first() {
            Some((b'N', rest)) => text.extend([b"$n", rest].concat()),
            Some((b'H', rest)) => text.extend([b"$s", rest].concat()),
            Some((_, rest)) => text.extend(rest),
            // Of two in a row, the second one is what is behind the first.
            None => {
                if let Some(next) = parts.next() {
                    text.extend(next);
                }
            }
        }
    }
    text
}

/// Who sees a god who is unseen come and go: only those who see them anyway, or everybody. For others
/// it can only be switched off: `do_stealth`.
pub fn stealth(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (on, off) = ("STEALTH mode ON.\n\r", "STEALTH mode OFF.\n\r");
    if without_space(argument).is_empty() {
        if game.world().has_chosen(who, PlayerFlags::STEALTH) {
            game.tell(who, off);
            game.world_mut().choose(who, PlayerFlags::STEALTH, false);
            return;
        }
        game.tell(who, on);
        if trust(game.world(), who) > LORD {
            let text = "This will also make your goto's invisible to other Gods since you are an IMP,\n\r\
                        only if you are VIS 59.\n\r";
            game.tell(who, text);
        }
        game.world_mut().choose(who, PlayerFlags::STEALTH, true);
        return;
    }
    let among = find::Among {
        people: Some(People::World),
        ..find::Among::default()
    };
    let Some(Found::Person(other)) = find::person_or_item(game, who, argument, among) else {
        return game.tell(who, "Couldn't find any such creature.\n\r");
    };
    let Ok(right) = right::<Stealth>(game.world(), who, other) else {
        let text = "$E might object to that.. better not.";
        return game.act(&Act::new(text, who).towards(other), To::Actor);
    };
    if !game.world().has_chosen(other, PlayerFlags::STEALTH) {
        let text = "The implementor won't let you set this on mortals...\n\r";
        return game.tell(who, text);
    }
    game.tell(who, off);
    is_no_longer_secret(game.world_mut(), right);
}

fn is_no_longer_secret(world: &mut World, right: Right<Stealth>) {
    world.choose(right.to(), PlayerFlags::STEALTH, false);
}

/// Only gods of this trust and more see them from now on: `invisible`, the half of `do_invis` for gods.
pub fn hide(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let is_god = |is| is_immortal(is, &world.rank(who));
    if !world.character(who).is_some_and(is_god) {
        return;
    }
    let own = trust(world, who);
    let (below, text) = match number(argument) {
        Some(below) => {
            let below = below.max(0).min(own);
            (below, format!("Invis level set to {below}.\n\r"))
        }
        None if world.unseen_below(who) > 0 => (0, "You are now totally visible.\n\r".to_owned()),
        None => {
            let text = "You are now invisible to everyone below your level.\n\r";
            (own, text.to_owned())
        }
    };
    if let Ok(below) = i8::try_from(below) {
        game.world_mut().hides_below(who, below);
    }
    game.tell(who, &text);
}

/// Everybody sees them again, whatever hid them: `vis`, the other half.
pub fn show(world: &mut World, who: CharacterId) {
    if let Some(mut effects) = world.effects_mut(who) {
        effects.appear();
    }
    world.hides_below(who, 0);
}
