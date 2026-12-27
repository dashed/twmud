//! Spells that take somebody elsewhere: the caster, somebody else, or everybody in the group.
//!
//! Whoever rides leaves their mount behind, unless it is of the group that goes.

use super::saving::Saving;
use super::working::{
    Around, Goal, Magic, People, Source, Working, is_around, is_god, level_of, reads, saves, show,
    turns_on,
};
use crate::channels::log::all_gods_read;
use crate::fight::{Blow, name_of};
use crate::movement::{come_into, may_be_in, may_go_home, may_travel, together};
use crate::random::Random;
use crate::sight::{can_see, is_player};
use crate::skills::Skill;
use crate::telling::{Act, Line, Telling, To};
use crate::world::flags::{Immunities, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::RoomNumber;

/// Which of them it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Somebody comes to any room: `spell_teleport`.
    Anywhere,
    /// The caster goes home: `spell_word_of_recall`.
    Home,
    /// All of the group who are there go to the home of the caster: `spell_recall_group`.
    AllHome,
    /// The caster goes to the astral plane: `spell_astral_walk`.
    ToTheStars,
    /// All of the group who are there do: `spell_astral_group`.
    AllToTheStars,
    /// The caster goes to somebody, from the wilds into the wilds: `spell_nature_walk`.
    ThroughTheWilds,
    /// Somebody comes to the caster: `spell_summon`.
    Here,
}

impl Move {
    /// The server does not ask what lets these out, nor for whom a staff is.
    pub(super) fn is_for_one(self) -> bool {
        match self {
            Move::ToTheStars | Move::ThroughTheWilds | Move::Here => true,
            Move::Anywhere | Move::Home | Move::AllHome | Move::AllToTheStars => false,
        }
    }
}

/// Where whoever has no home comes to.
const NO_HOME: RoomNumber = RoomNumber(7);
const KEPT: &str = "An unknown force keeps you where you are.\n\r";

/// The gates of the astral plane.
const GATES: [RoomNumber; 4] = [
    RoomNumber(7601),
    RoomNumber(7618),
    RoomNumber(7633),
    RoomNumber(7650),
];

const NO_GATE: &str = "I'm sorry, this spell is having technical difficulties.\n\r";
const FLASH: &str = "You are blinded for a moment as $n appears in a flash of light!";

pub(super) fn carry_out(stage: &mut impl Magic, working: &Working, moves: Move) {
    let caster = working.caster;
    let target = match working.on {
        Some(Goal::Somebody(who)) => Some(who),
        _ => None,
    };
    match (moves, target) {
        (Move::Anywhere, Some(target)) => teleport(stage, caster, target),
        (Move::Home, _) => recall(stage, caster, target),
        (Move::AllHome, _) => take_all_home(stage, caster),
        (Move::ToTheStars, _) => walk_to_the_stars(stage, caster),
        (Move::AllToTheStars, _) => take_all_to_the_stars(stage, caster),
        (Move::ThroughTheWilds, Some(target)) => walk_through_the_wilds(stage, caster, target),
        (Move::ThroughTheWilds, None) => {
            reads(stage, caster, "Who do you wish to nature walk to?\n\r");
        }
        (Move::Here, _) if working.source != Source::Spell => {
            all_gods_read(stage, "screwup in summon")
        }
        (Move::Here, Some(target)) => summon(stage, working, target),
        // For nobody.
        (Move::Anywhere | Move::Here, None) => (),
    }
}

/// Whether the room of somebody has this flag. One who is in no room is held there.
fn is_held(world: &World, who: CharacterId, by: RoomFlags) -> bool {
    let room = world.room_of(who).and_then(|room| world.room(room));
    room.is_none_or(|room| room.flags.has(by))
}

/// They are there from now on, and look around. False if they cannot come in: then they are where
/// they were, and whoever is there has seen them go.
fn arrives(stage: &mut impl Magic, who: CharacterId, room: RoomId, text: &'static str) -> bool {
    appears(stage, who, room, text, true)
}

fn appears(
    stage: &mut impl Magic,
    who: CharacterId,
    room: RoomId,
    text: &'static str,
    hidden: bool,
) -> bool {
    if come_into(stage, who, room).is_err() {
        return false;
    }
    show(stage, text, who, hidden);
    stage.look(who);
    true
}

fn teleport(stage: &mut impl Magic, caster: CharacterId, target: CharacterId) {
    if target != caster {
        if saves(stage, target, Saving::Spell, 0) || is_god(stage, target) {
            reads(stage, caster, "Your spell has no effect.\n\r");
            if !is_player_there(stage.world(), target) {
                turns_on(stage, target, caster);
            }
            return;
        }
        reads(stage, target, "You feel momentarily disoriented.\n\r");
    }
    // It is the room of the caster that lets nobody out, also for somebody else.
    if is_held(stage.world(), caster, RoomFlags::NO_TRAVEL_OUT) {
        return reads(stage, caster, "Nothing happens.\n");
    }
    to_any_room(
        stage,
        target,
        "$n slowly fades out of existence.",
        "$n slowly fades in to existence.",
        true,
    );
}

/// A trap can take somebody even out of a room where a spell cannot.
pub(super) fn trap_teleports(stage: &mut impl Magic, who: CharacterId) {
    if saves(stage, who, Saving::Spell, 0) {
        return reads(stage, who, "You feel strange, but the effect fades.\n\r");
    }
    to_any_room(
        stage,
        who,
        "$n slowly fade out of existence.",
        "$n slowly fade in to existence.",
        false,
    );
}

fn to_any_room(
    stage: &mut impl Magic,
    target: CharacterId,
    out: &'static str,
    back: &'static str,
    hidden: bool,
) {
    let Some(room) = any_room(stage, target) else {
        return;
    };
    show(stage, out, target, hidden);
    if appears(stage, target, room, back, hidden) && stage.world().rank(target).trust == 0 {
        let kills = |room| stage.world().room(room).map(|room| &room.flags);
        if kills(room).is_some_and(|flags| flags.has(RoomFlags::DEATH)) {
            stage.die(target);
        }
    }
}

/// Whether magic leads to this room, and they may be in it.
fn is_open(stage: &impl Magic, id: RoomId, who: CharacterId) -> bool {
    let room = stage.world().room(id);
    room.is_some_and(|room| !room.flags.has(RoomFlags::NO_TRAVEL_IN)) && may_be_in(stage, who, id)
}

/// Numbers are drawn until one is that of a room to which magic leads and in which they may be:
/// `anywhere`. None if there is none: the server would draw for ever. If there is one, each number that
/// is drawn can be its number, so this ends with probability one.
///
/// Whether they may be in a room is asked without a draw ([`may_be_in`]), so both servers draw equally
/// often.
///
/// The highest number that is drawn is that of the last room there is. The server keeps the highest
/// that there ever was, but only a god can take the last room away.
fn any_room(stage: &mut impl Magic, who: CharacterId) -> Option<RoomId> {
    let world = stage.world();
    let last = world.rooms().map(|(_, room)| room.number().0).max()?;
    if !world.rooms().any(|(id, _)| is_open(stage, id, who)) {
        return None;
    }
    loop {
        let number = stage.random().number(0, last as i32);
        let room = stage.world().find_room(RoomNumber(number.into()));
        if let Some(room) = room.filter(|room| is_open(stage, *room, who)) {
            return Some(room);
        }
    }
}

fn recall(stage: &mut impl Magic, caster: CharacterId, target: Option<CharacterId>) {
    if !is_player_there(stage.world(), caster) {
        return reads(stage, caster, "Monsters cannot recall!\n\r");
    }
    let Some(home) = way_home(stage, caster, target) else {
        return;
    };
    goes_home(stage, caster, home);
}

/// The home of the caster, if they may go there from here. Else they read why not, or `lost` does if
/// there is no such room.
fn way_home(
    stage: &mut impl Magic,
    caster: CharacterId,
    lost: Option<CharacterId>,
) -> Option<RoomId> {
    let world = stage.world();
    let Some(home) = world.find_room(world.home_of(caster).unwrap_or(NO_HOME)) else {
        if let Some(lost) = lost {
            reads(stage, lost, "You are completely lost!\n\r");
        }
        return None;
    };
    if !may_go_home(stage, caster, home) {
        reads(stage, caster, KEPT);
        return None;
    }
    if is_held(stage.world(), caster, RoomFlags::NO_RECALL) {
        reads(stage, caster, "An unknown force keeps you here.\n\r");
        return None;
    }
    Some(home)
}

fn goes_home(stage: &mut impl Magic, who: CharacterId, home: RoomId) {
    show(stage, "$n disappears in a puff of smoke!", who, true);
    let text = "$n suddenly appears in a puff of smoke!";
    arrives(stage, who, home, text);
}

/// All of the group go to the home of the caster, who goes last. Whoever fights stays, and so does
/// everybody whom it does not let in.
fn take_all_home(stage: &mut impl Magic, caster: CharacterId) {
    let Some(home) = way_home(stage, caster, Some(caster)) else {
        return;
    };
    together(stage, |stage| {
        let mut there = People::around(stage, caster);
        while let Some(who) = there.next(stage) {
            if who != caster && stage.world().are_grouped(caster, who) {
                goes_along(stage, who, home);
            }
        }
        goes_along(stage, caster, home);
    });
}

fn goes_along(stage: &mut impl Magic, who: CharacterId, home: RoomId) {
    if stage.world().opponent(who).is_some() {
        return;
    }
    if may_go_home(stage, who, home) {
        goes_home(stage, who, home);
    } else {
        reads(stage, who, KEPT);
    }
}

/// The one to whom it opens now. Nobody can come to the astral plane if that is not there: the log
/// says so.
fn gate(stage: &mut impl Magic) -> Result<RoomId, RoomNumber> {
    let number = GATES[stage.random().number(0, 3) as usize];
    stage.world().find_room(number).ok_or(number)
}

fn is_closed(stage: &mut impl Magic, caster: CharacterId, number: RoomNumber) {
    let text = format!(
        "Astral Walk Failed -- Target room ({}) does not exist.",
        number.0
    );
    all_gods_read(stage, &text);
    reads(stage, caster, NO_GATE);
}

fn is_kept_from_the_stars(stage: &mut impl Magic, caster: CharacterId) -> bool {
    let is_held = is_held(stage.world(), caster, RoomFlags::NO_TRAVEL_OUT);
    if is_held {
        let text = "An unseen force prevents you from entering the Astral Plane.\n\r";
        reads(stage, caster, text);
    }
    is_held
}

fn walk_to_the_stars(stage: &mut impl Magic, caster: CharacterId) {
    if is_kept_from_the_stars(stage, caster) {
        return;
    }
    match gate(stage) {
        Ok(gate) => {
            show(
                stage,
                "$n opens a rift in space and steps in!!",
                caster,
                true,
            );
            arrives(stage, caster, gate, FLASH);
        }
        Err(number) => is_closed(stage, caster, number),
    }
}

/// The caster goes last.
fn take_all_to_the_stars(stage: &mut impl Magic, caster: CharacterId) {
    if is_kept_from_the_stars(stage, caster) {
        return;
    }
    let gate = gate(stage);
    show(
        stage,
        "$n opens a rift in space and steps in!!",
        caster,
        true,
    );
    let gate = match gate {
        Ok(gate) => gate,
        Err(number) => return is_closed(stage, caster, number),
    };
    together(stage, |stage| {
        let mut there = People::around(stage, caster);
        while let Some(who) = there.next(stage) {
            if who != caster && stage.world().are_grouped(who, caster) {
                arrives(stage, who, gate, FLASH);
            }
        }
        arrives(stage, caster, gate, FLASH);
    });
}

fn walk_through_the_wilds(stage: &mut impl Magic, caster: CharacterId, target: CharacterId) {
    if !is_around(stage, caster, Around::Wilderness) {
        let text = "You must be outdoors to go on a nature walk.\n\r";
        return reads(stage, caster, text);
    }
    if !is_around(stage, target, Around::Wilderness) {
        let text = "You cannot walk there since it is not outdoors.\n\r";
        return reads(stage, caster, text);
    }
    let room = stage.world().room_of(target);
    let Some(room) = room.filter(|_| may_travel(stage, caster, target)) else {
        let text = "An unknown force prevents you from travelling to this creature.\n\r";
        return reads(stage, caster, text);
    };
    let text = "Nature comes to the assistance of $n and whisks them away!";
    show(stage, text, caster, true);
    let text = "You feel a rush of wind as $n suddenly appears!";
    arrives(stage, caster, room, text);
}

const FAILED: &str = "You failed.\n\r";
const NOT_HERE: &str = "An unseen presence in the room stops you from calling others here.\n\r";

fn summon(stage: &mut impl Magic, working: &Working, target: CharacterId) {
    let caster = working.caster;
    let Some(room) = stage.world().room_of(target) else {
        return reads(stage, caster, FAILED);
    };
    if is_god(stage, caster) && !is_god(stage, target) {
        return call(stage, caster, target);
    }
    if !may_travel(stage, target, caster) {
        return reads(stage, caster, NOT_HERE);
    }
    let world = stage.world();
    let flags = world.flags_of(target).unwrap_or_default();
    if world.has_chosen(target, PlayerFlags::SUMMON)
        || flags.more.has(MoreAffectFlags::NOSUMMON) && !is_god(stage, caster)
    {
        let name = |who| name_of(stage.world(), who);
        let refused = [name(target), b" cannot be summoned.\r\n".to_vec()].concat();
        let tried = [name(caster), b" just tried to summon you.\r\n".to_vec()].concat();
        stage.tell(caster, Line::Plain(&refused));
        stage.tell(target, Line::Plain(&tried));
        return;
    }
    let level = |who| i32::from(level_of(stage.world(), who));
    let chance = ((level(caster) - level(target)) * 5 + 50).clamp(1, 99);
    if stage.random().number(1, 100) > chance {
        let text = "It is rude to attempt to summon someone so much greater than you.\r\n";
        return reads(stage, caster, text);
    }
    if is_player_there(stage.world(), target) && !is_god(stage, target) {
        return call(stage, caster, target);
    }
    // Whoever is around a monster may come in its place.
    let around: Vec<_> = stage.world().people(room).collect();
    let which = stage.random().number(1, around.len() as i32) - 1;
    let comes = around[which as usize];
    let here = stage.world().room_of(caster);
    if here.is_none_or(|here| !may_be_in(stage, comes, here)) {
        return reads(stage, caster, NOT_HERE);
    }
    call(stage, caster, comes);
}

/// `RawSummon`
fn call(stage: &mut impl Magic, caster: CharacterId, target: CharacterId) {
    if is_god(stage, target) {
        return reads(stage, caster, FAILED);
    }
    let is_monster = !is_player_there(stage.world(), target);
    let mut is_furious = false;
    if is_monster {
        let world = stage.world();
        let escape = world.escape(target, caster, Skill::Summon, 0, Immunities::HOLD);
        if escape.comes(stage.random()) {
            return reads(stage, caster, FAILED);
        }
        let level = |who| i32::from(level_of(stage.world(), who));
        if level(target) > level(caster) + 3 {
            let text = "$N struggles violently, and all of $S items are destroyed!";
            let act = Act::new(text, caster).towards(target);
            stage.act(&act.hidden(), To::Actor);
            for item in stage.world().belongings(target) {
                stage.world_mut().remove_item(item);
            }
            stage.hates(target, caster);
            is_furious = true;
        }
        if is_aggressive(stage.world(), target) {
            let world = stage.world();
            let who = world.name_of(caster).unwrap_or_default();
            let text = [who, b" summoned aggressive : ", &name_of(world, target)].concat();
            all_gods_read(stage, &text);
        }
    }
    if !is_furious && !is_god(stage, caster) {
        let text = "A wave of nausea overcomes you.  You collapse!\n\r";
        reads(stage, caster, text);
        stage
            .world_mut()
            .holds_back(caster, 6 * crate::pulse::ROUND);
        stage.world_mut().stun(caster);
    }
    show(stage, "$n disappears suddenly.", target, true);
    let Some(room) = stage.world().room_of(caster) else {
        return;
    };
    if come_into(stage, target, room).is_err() {
        return;
    }
    show(stage, "$n arrives suddenly.", target, true);
    let act = Act::new("$n has summoned you!", caster).towards(target);
    stage.act(&act, To::Other);
    stage.look(target);
    growl(stage, caster);
}

/// Whoever is aggressive in the room of the caster growls, and one in seven strikes.
fn growl(stage: &mut impl Magic, caster: CharacterId) {
    let mut there = People::around(stage, caster);
    while there.has(stage, caster)
        && let Some(who) = there.next(stage)
    {
        if is_player_there(stage.world(), who) || !is_aggressive(stage.world(), who) {
            continue;
        }
        let act = |text| Act::new(text, who).towards(caster).hidden();
        stage.act(&act("$n growls at you furiously!"), To::Other);
        stage.act(&act("$n growls furiously at $N!"), To::Room);
        if stage.random().number(0, 6) == 0 && can_see(stage, who, caster) {
            // Whoever of them is gone then is asked for above.
            let _ = stage.strikes(who, caster, Blow::Plain);
        }
    }
}

fn is_aggressive(world: &World, who: CharacterId) -> bool {
    let wild = MonsterFlags::AGGRESSIVE.with(MonsterFlags::META_AGG);
    let who = world.character(who);
    who.is_some_and(|who| who.traits().flags.has(wild))
}

/// `IS_PC`, and they are in the world.
fn is_player_there(world: &World, who: CharacterId) -> bool {
    world.character(who).is_some_and(is_player)
}
