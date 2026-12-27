//! The two spells for which several have to come together in one room: enforest and inferno. Whoever begins
//! waits there for the others, pulse by pulse. How long that lasts, and what a room was before it became a
//! forest, is for the [`World`](crate::world::live::World) alone: `spevent_type` in the server.

use super::working::is_god;
use crate::channels::log::all_gods_read;
use crate::class::Class;
use crate::skills::Skill;
use crate::telling::{Line, Stage, Telling, pronoun};
use crate::world::live::{Acting, CharacterId, Over, Performing, RoomId, Trap};

/// `spell_enforest`
pub fn enforest(stage: &mut impl Stage, caster: CharacterId) {
    let world = stage.world();
    if world.takes_part(caster, Skill::Enforest).is_some() {
        return stage.tell(caster, "You have already cast that spell...\n\r");
    }
    let Some(room) = world.room_of(caster) else {
        return;
    };
    let is_in_it = |who: &CharacterId| world.takes_part(*who, Skill::Enforest).is_some();
    let mut druids: Vec<CharacterId> = world.people(room).filter(is_in_it).collect();
    if druids.is_empty() && !is_god(stage, caster) {
        stage
            .world_mut()
            .waits_for_others(caster, Skill::Enforest, 0);
        return stage.tell(caster, "Waiting for another druid...\n\r");
    }
    druids.push(caster);
    let levels = druids.iter().map(|who| i32::from(world.level_of(*who)));
    let pulses = pulses(levels.sum::<i32>() / druids.len() as i32);
    for druid in druids {
        stage.world_mut().spreads_forests(druid, pulses);
        let text = "You now will convert every room you enter into an outdoor forest.\n\r";
        stage.tell(druid, Line::Colored(text.as_bytes()));
    }
}

/// How long druids of this level can do it: 50 seconds at level 32, and longer with every other level.
fn pulses(level: i32) -> i32 {
    (5 + (level - 32) / 2) * 40
}

/// `spell_inferno`. Whoever has not the class that is wanted next reads so, and takes part all the same.
pub fn call_fire(stage: &mut impl Stage, caster: CharacterId) {
    let world = stage.world();
    let Some(room) = world.room_of(caster) else {
        return;
    };
    let place = |who: CharacterId| Some((world.takes_part(who, Skill::Inferno)?, who));
    let mut others: Vec<(usize, CharacterId)> = world.people(room).filter_map(place).collect();
    others.sort_by_key(|(place, _)| *place);
    let name = |who| {
        world
            .character(who)
            .map_or(&b""[..], |is| is.about().short_description.as_bytes())
    };
    let [his, he] =
        [["its", "his", "her"], ["it", "he", "she"]].map(|words| pronoun(stage, caster, words));
    let me = name(caster);
    let (class, own, seen): (_, _, &[&[u8]]) = match others.len() {
        0 => (
            Class::Mage,
            "You whisper the words $CW'ark tyragoth kyzanthumnus'$CN, and the room\n\
             emmits a soft red glow. You now wait for holy powers to bless the spell.\n",
            &[
                me,
                b" whispers soft arcane words of a powerful nature, and soft slivers\n\
                  of red light slowly sift from his fingers to hold the room in a glow\n",
            ],
        ),
        1 => (
            Class::Cleric,
            "You get down on your knees and pray to your god that he bless your\n\
             party's efforts, and a white glow emerges from your body. You now wait\n\
             for the call of nature to assist you in this spell.\n",
            &[
                me,
                b" gets down, and begins to pray to ",
                his,
                b" god for good blessings. As ",
                he,
                b" does,\nA white glow begins to eminate from ",
                his,
                b" body!\n",
            ],
        ),
        2 => (
            Class::Druid,
            "You raise your hands in the air, and call nature to your aid. In response,\n\
             the ground beneath you begins to tremble. You now await the final application\n\
             of the power of the mind.\n",
            &[
                me,
                b" raises ",
                his,
                b" hands and the room begins to tremble at the might of nature\n\
                  held at bay. The room is now suffused with a green glow.",
            ],
        ),
        3 => (
            Class::Psionicist,
            "You focus the powers of your mind, and with much effort wield the powerful\n\
             forces at work in the room. The spell begins to take shape and form...\n",
            &[
                me,
                b" conentrates with all of ",
                his,
                b" willpower, and wields the spell into being.\nA silvery glow erupts from ",
                his,
                b" body!\n",
            ],
        ),
        // Nothing comes of it, as of the whole spell: the server is not finished here either.
        _ => return all_gods_read(stage, "Illegal number of casters in inferno!"),
    };
    let seen = seen.concat();
    let has_class = world
        .classes_of(caster)
        .is_some_and(|classes| classes.set.has(class));
    let is_in_it = world.takes_part(caster, Skill::Inferno).is_some();
    let started = [
        b"Inferno check started for ",
        me,
        format!(" {}", others.len() + 1).as_bytes(),
    ]
    .concat();
    let names: Vec<Vec<u8>> = others
        .iter()
        .map(|(_, who)| [name(*who), b"\n"].concat())
        .collect();

    let mut reads = |text: &[u8]| stage.tell(caster, Line::Colored(text));
    if is_in_it {
        reads(b"You've already prepared to cast the spell...\n");
    }
    if !has_class {
        reads(b"You cannot cast this spell at this moment.\n");
    }
    reads(own.as_bytes());
    stage.tell_room(room, Line::Colored(&seen), &[caster]);
    if !names.is_empty() {
        stage.tell(caster, Line::Colored(b"Casters are:\n"));
    }
    for name in &names {
        stage.tell(caster, Line::Colored(name));
    }
    stage
        .world_mut()
        .waits_for_others(caster, Skill::Inferno, names.len());
    all_gods_read(stage, &started);
}

impl Trap {
    fn name(self) -> &'static str {
        match self {
            Trap::Sleep => "sleep",
            Trap::Fire => "fire",
            Trap::Poison => "poison",
        }
    }
}

/// `do_set_trap`. A command of its own, without a lesson, mana, or a pause.
/// Everybody else in the room hears who set it, including whoever is writing.
pub fn lay(stage: &mut impl Stage, who: CharacterId, mut argument: &[u8]) {
    const TRAPS: [Trap; 3] = [Trap::Sleep, Trap::Fire, Trap::Poison];
    while let [b' ', rest @ ..] = argument {
        argument = rest;
    }
    let Some(trap) = TRAPS
        .into_iter()
        .find(|trap| trap.name().as_bytes() == argument)
    else {
        stage.tell(who, "You have to pick a trap type to set:\n\r");
        for choice in TRAPS {
            stage.tell(who, &format!("\t{} trap\n\r", choice.name()));
        }
        return;
    };
    let Some(room) = stage.world().room_of(who) else {
        return;
    };
    if !stage.world_mut().lays_a_trap(who, trap) {
        return;
    }
    stage.tell(
        who,
        &format!("You carefully lay a {} trap in the room.\n\r", trap.name()),
    );
    let Some(one) = stage.world().character(who) else {
        return;
    };
    let text = [
        b"You glimpse ",
        one.about().short_description.as_bytes(),
        b" creating a trap in the room!\n\r",
    ]
    .concat();
    let people: Vec<_> = stage
        .world()
        .people(room)
        .filter(|other| *other != who)
        .collect();
    for other in people {
        stage.tell(other, &text);
    }
}

/// Forests and traps end here. An active skill still has work to do.
#[must_use = "the skill would neither go on nor end"]
pub fn goes_on(stage: &mut impl Stage, timer: Performing) -> Option<Acting> {
    match stage.world_mut().rite_goes_on(timer) {
        Some(Over::For(who)) => {
            let text = "Your enforest spell has run out.\n\r";
            stage.tell(who, Line::Colored(text.as_bytes()));
        }
        Some(Over::Charged(taken)) => crate::skills::charging::notice(stage, taken),
        Some(Over::In(room)) => is_itself_again(stage, room),
        Some(Over::Trap(who, trap)) => {
            stage.tell(who, &format!("Your {} trap goes off...\n\r", trap.name()));
        }
        Some(Over::Until(beat)) => return Some(beat),
        None => (),
    }
    None
}

/// All that goes on by somebody ends while they are still there and read of it: whoever has died, or is saved
/// to go: `spevent_remove_all_char` in `raw_kill` and `receptionist`. All of it ends when they
/// [leave](crate::leaving::leaves) without this, and they read nothing then.
pub fn all_ends(stage: &mut impl Stage, who: CharacterId) {
    for room in stage.world_mut().end_rites(who) {
        is_itself_again(stage, room);
    }
}

/// Whoever is in a room that is no forest any more reads so.
pub(crate) fn is_itself_again(stage: &mut impl Stage, room: RoomId) {
    let text = "The room suddenly returns back to it's original form.\n\r";
    stage.tell_room(room, text, &[]);
}
