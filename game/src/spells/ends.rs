//! The spells that tear down whatever others have put up: dispel magic, the song that does it to
//! everybody around, and the fog that nobody can hide in.

use super::saving::Saving;
use super::songs::has_instrument;
use super::target::{Around, Target, Where};
use super::working::{
    Magic, People, Working, is_god, level_of, reads, saves, show, show_actor, turns_on,
};
use crate::channels::log::all_gods_read;
use crate::commands::{first_that_counts, whole};
use crate::effects::cuts::{Dispelling, Dispels};
use crate::pulse::ROUND;
use crate::sight::is_player;
use crate::skills::{Played, Skill};
use crate::telling::{Act, Line, Phrase, Stage, Telling, To};
use crate::world::live::CharacterId;

/// do_dispel in spell_parser.c. A command in its own right. It can stop paying for
/// skills as well as spells, even for one with no hourly cost.
pub(super) fn stop_paying(stage: &mut impl Played, line: &[u8]) {
    let me = stage.player();
    let (name, rest) = first_that_counts(line);
    let target = if name.is_empty() {
        me
    } else if let Some(Target::Character(who)) = stage.find(&name, Where::Anywhere) {
        who
    } else {
        return stage.tell(me, "You can't find that person.\n\r");
    };
    let spell = match whole(rest) {
        b"" => None,
        words => {
            let Some(skill) = Skill::named(words) else {
                return stage.tell(me, "You don't know of that spell.\n\r");
            };
            Some(skill)
        }
    };
    for of in stage.world_mut().stops_paying(me, target, spell) {
        let name = Skill::name_of(of.into());
        if target == me {
            stage.tell(me, &*format!("You stop paying for your {name}\n\r"));
        } else {
            let text = Phrase::from("You stop paying for $S ").words(name.as_bytes());
            stage.act(&Act::new(text, me).hidden().towards(target), To::Actor);
        }
    }
}

/// How much it takes from whoever saves themselves.
const DISPEL: i32 = -2;

/// `spell_dispel_magic`. Whoever is of a higher level than the spell may save each thing that they
/// are under.
pub(super) fn dispel(stage: &mut impl Magic, working: &Working, target: CharacterId) {
    let world = stage.world();
    let may_resist = level_of(world, target) > working.level;
    let Some(character) = world.character(target) else {
        return;
    };
    let is_player = is_player(character);
    let mut provokes = false;
    let mut dispelling = Dispelling::new(character.causes().effects());
    while let Some(one) = next(stage, target, &mut dispelling) {
        provokes |= one.provokes();
        if may_resist && saves(stage, target, Saving::Spell, DISPEL) {
            continue;
        }
        fade(stage, target, one);
    }
    if provokes && !is_player {
        turns_on(stage, target, working.caster);
    }
}

/// What nobody saves themselves from, as when somebody dies: the spell at the highest level. Says
/// whether a monster would turn on whoever has done it.
#[must_use]
pub(crate) fn dispel_all(stage: &mut impl Stage, target: CharacterId) -> bool {
    let Some(character) = stage.world().character(target) else {
        return false;
    };
    let mut provokes = false;
    let mut dispelling = Dispelling::new(character.causes().effects());
    while let Some(one) = next(stage, target, &mut dispelling) {
        provokes |= one.provokes();
        fade(stage, target, one);
    }
    provokes
}

/// It ends, and everybody reads so, if it is one of those that a spell can end.
fn fade(stage: &mut impl Stage, target: CharacterId, one: Dispels) {
    let Some(fades) = one.fades() else { return };
    let act = Act {
        hidden: fades.hidden,
        ..Act::new(fades.others, target)
    };
    stage.act(&act, To::Room);
    match fades.own {
        Ok(text) => stage.tell(target, Line::Plain(format!("{text}\n\r").as_bytes())),
        Err(missing) => all_gods_read(stage, &missing.to_string()),
    }
    if let Some(mut effects) = stage.world_mut().effects_mut(target) {
        effects.dispel(one);
    }
}

fn next(
    stage: &mut impl Stage,
    target: CharacterId,
    dispelling: &mut Dispelling,
) -> Option<Dispels> {
    let mut effects = stage.world_mut().effects_mut(target)?;
    effects.next_dispelled(dispelling)
}

/// `spell_unweave`: dispel magic for everybody else in the room, friend or not. It takes more mana
/// besides what every song takes, whether they have it or not.
pub(super) fn unweave(stage: &mut impl Magic, working: &Working) {
    let caster = working.caster;
    if !has_instrument(stage, caster) {
        return;
    }
    let all: Vec<_> = stage.world().characters().map(|(who, _)| who).collect();
    for who in all {
        let world = stage.world();
        let (Some(here), Some(there)) = (world.room_of(caster), world.room_of(who)) else {
            continue;
        };
        if here == there {
            if who == caster {
                continue;
            }
            match is_god(stage, who) {
                true => reads(stage, who, "Some puny mortal tries to hurt you.\n\r"),
                false => dispel(stage, working, who),
            }
        } else if world.room(here).map(|room| room.zone) == world.room(there).map(|room| room.zone)
        {
            show_actor(stage, "You here a song off in the distance", who);
        }
    }
    stage.world_mut().pay_mana(caster, 50);
    stage.world_mut().holds_back(caster, 2 * ROUND);
}

/// `spell_faerie_fog`. The others read of everybody that they are revealed, hidden or not.
pub(super) fn reveal(stage: &mut impl Magic, caster: CharacterId) {
    let text = "A redish glowing fog envelops the area.";
    reads(stage, caster, "A redish glowing fog envelops the area.\n\r");
    show(stage, text, caster, false);
    let mut there = People::around(stage, caster);
    while let Some(who) = there.next(stage) {
        if stage.world().are_grouped(who, caster) || is_god(stage, who) {
            continue;
        }
        let effects = stage.world_mut().effects_mut(who);
        if effects.is_some_and(|mut effects| effects.reveal()) {
            reads(stage, who, "You are revealed!\n\r");
        }
        show(stage, "$n is revealed!", who, true);
    }
}
