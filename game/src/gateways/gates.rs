//! The ends of a dimensional gateway. They move with the monsters that they are,
//! not with the people who were there when they appeared.

use super::{ENTER, EXAMINE, LOOK};
use crate::commands::{CommandNumber, first_that_counts};
use crate::find::{self, People, Wanted};
use crate::leaving::{self, Leaver};
use crate::looking::{self, Eyes};
use crate::monsters::Procedure;
use crate::movement::{come_into, may_be_in};
use crate::newcomers::monster_or_log;
use crate::skills::{Mana, Played, Skill, UserScene};
use crate::spells::working::is_god;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::{CharacterId, Gone, RoomId};
use crate::world::number::MonsterNumber;

/// Both appear or neither does. Whoever opened them pays only for a pair.
pub(crate) fn open(
    scene: &mut impl Played,
    here: RoomId,
    there: RoomId,
    skill: Skill,
) -> Option<[CharacterId; 2]> {
    let first = monster_or_log(scene, MonsterNumber::GATE)?;
    let Some(second) = monster_or_log(scene, MonsterNumber::GATE) else {
        let _ = leaving::leaves(scene, Leaver::Monster(first));
        return None;
    };
    scene.takes_mana(Mana::All.of(skill.terms()));
    let value = match skill {
        Skill::GreaterGate if is_god(scene, scene.player()) => 0,
        _ => skill.number(),
    };
    if scene.world_mut().join_gates(first, second, value)
        && come_into(scene, first, here).is_ok()
        && come_into(scene, second, there).is_ok()
    {
        return Some([first, second]);
    }
    for gate in [second, first] {
        let _ = leaving::leaves(scene, Leaver::Monster(gate));
    }
    None
}

fn collapse(scene: &mut impl Stage, gate: CharacterId) {
    let text = "The gateway flares suddenly and then collapses in on itself!";
    let other = scene.world().other_gate(gate);
    for end in other.into_iter().chain([gate]) {
        scene.act(&Act::new(text, end), To::Room);
        let _ = leaving::leaves(scene, Leaver::Monster(end));
    }
}

/// A quiet turn counts, and a fight brings both ends down.
pub fn turn(scene: &mut impl Stage, gate: CharacterId) -> Result<Procedure, Gone> {
    if !scene.world_mut().gate_stays(gate) {
        collapse(scene, gate);
    }
    scene.world().still_there(gate).map(Procedure::Everything)
}

/// The command is for this gate, if seen. Other entrances and other gates may have the same name.
pub fn hears(
    scene: &mut (impl Stage + Eyes),
    gate: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if !matches!(command, ENTER | LOOK | EXAMINE) {
        return false;
    }
    let (name, _) = first_that_counts(argument);
    if name.is_empty() || find::person(scene, who, Wanted::read(&name), People::Here) != Some(gate)
    {
        return false;
    }
    if command == ENTER && scene.world().opponent(who).is_some() {
        scene.tell(who, "You're a little busy right now\n\r");
        return true;
    }
    let world = scene.world();
    let there = world
        .other_gate(gate)
        .and_then(|other| world.room_of(other));
    match there {
        Some(room) if command != ENTER => peer(scene, who, room),
        Some(room) if may_be_in(scene, who, room) => cross(scene, gate, who, room),
        _ => scene.tell(who, "An unseen force keeps you out of the gateway.\n\r"),
    }
    true
}

/// No visit. They see only the description and whoever is there, with the eyes they have here.
fn peer(scene: &mut impl Eyes, who: CharacterId, room: RoomId) {
    let own = "You shelter your eyes and peer into the gateway...";
    let seen = "$n shelters $s eyes and peers into the gateway.";
    scene.act(&Act::new(own, who), To::Actor);
    scene.act(&Act::new(seen, who).hidden(), To::Room);
    if let Some(there) = scene.world().room(room) {
        let text = there.description.clone();
        scene.tell(who, text.as_bytes());
        looking::list_people(scene, who, room);
    }
}

fn cross(scene: &mut (impl Stage + Eyes), gate: CharacterId, who: CharacterId, room: RoomId) {
    let own = "You feel a violent lurch as you step into the gateway...";
    let seen = "There is a surge of energy as $n steps into the gateway...";
    scene.act(&Act::new(own, who), To::Actor);
    scene.act(&Act::new(seen, who).hidden(), To::Room);
    if come_into(scene, who, room).is_err() {
        return;
    }
    let own = "You stagger forward as you suddenly arrive at the other end...";
    let seen = "There is a surge of energy from the gateway as $n suddenly appears...";
    scene.act(&Act::new(own, who), To::Actor);
    scene.act(&Act::new(seen, who).hidden(), To::Room);
    let one_use = i64::from(Skill::LesserGate.number());
    if scene
        .world()
        .character(gate)
        .is_some_and(|is| is.life().experience() == one_use)
    {
        collapse(scene, gate);
    }
    looking::look(scene, who, b"");
}
