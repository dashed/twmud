//! The wandering dungeon masters take a gift, experience and gold in
//! return for a lasting change. The active build has SWAP_ZONES.

use crate::channels::log::all_gods_read;
use crate::commands::{CommandNumber, GIVE};
use crate::find::{self, People, Things, Wanted};
use crate::newcomers::Making;
use crate::random::Random;
use crate::shops::{self, LIST};
use crate::sight::is_immortal;
use crate::sounds::is_deaf;
use crate::speech::{self, Speaking, Tone};
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::code::name_of_change;
use crate::world::flags::ItemFlags;
use crate::world::live::lessons::{Lesson, Note, Refusal, Warning};
use crate::world::live::{CharacterId, Gone, ItemId, Kind, Place, World};
use crate::world::number::MonsterNumber;
use crate::world::trust;
use rules::position::Position;

use super::Procedure;

fn listens(world: &World, teacher: CharacterId) -> bool {
    world.character(teacher).is_some_and(|is| {
        let position = is.life().position().number();
        position >= Position::Resting as i8 && position != Position::Fighting as i8
    })
}

fn asks(scene: &mut impl Making, teacher: CharacterId, kind: MonsterNumber) -> Option<Lesson> {
    let lesson = Lesson::of(kind)?;
    let parts = scene.parts();
    let warning = parts.world.first_request(teacher, lesson, parts.random);
    match warning {
        Some(Warning::TooMany) => all_gods_read(scene, &format!("Too many dm_objs for mob {kind}")),
        Some(Warning::Empty) => all_gods_read(scene, &format!("Mob {kind} has 0 dm_objs")),
        None => (),
    }
    Some(lesson)
}

fn demand(lesson: Lesson) -> (&'static str, &'static str) {
    match lesson {
        Lesson::HitPoints => ("Give me ", "!"),
        Lesson::Mana => ("I need ", "."),
        Lesson::Strength => ("", " can make you stronger!"),
        Lesson::Intelligence => ("", " can make you smarter!"),
        Lesson::Wisdom => ("", " can make you wiser!"),
        Lesson::Dexterity => ("", " can make you agile!"),
        Lesson::Constitution => ("", " increases your constitution"),
        Lesson::Hunger => ("", " removes your hunger."),
        Lesson::Thirst => ("", " removes your thirst."),
    }
}

/// They choose before they check for silence. Each request that rings
/// out in the room leads to a fresh choice.
pub fn turn(
    scene: &mut (impl Making + Speaking),
    teacher: CharacterId,
    kind: MonsterNumber,
) -> Result<Procedure, Gone> {
    let here = scene.world().still_there(teacher)?;
    if !listens(scene.world(), teacher) {
        return Ok(Procedure::GoesOn(here));
    }
    let Some(lesson) = asks(scene, teacher, kind) else {
        return Ok(Procedure::GoesOn(here));
    };
    if is_deaf(scene.world(), teacher) || scene.random().number(0, 100) > 25 {
        return Ok(Procedure::GoesOn(here));
    }
    if let Some(item) = scene.world().request_of(teacher) {
        let (before, after) = demand(lesson);
        for (start, to) in [("$n says, '", To::Room), ("You say, '", To::Actor)] {
            let words = Phrase::from(start)
                .then(before)
                .of_kind(item)
                .then(after)
                .then("'");
            scene.act(&Act::new(words, teacher), to);
        }
        let parts = scene.parts();
        parts.world.another_request(teacher, lesson, parts.random);
    } else {
        speech::say(scene, teacher, b"I can't help you right now.", Tone::Plain);
    }
    scene
        .world()
        .still_there(teacher)
        .map(Procedure::Everything)
}

pub fn command(
    scene: &mut (impl Making + Speaking),
    teacher: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if !listens(scene.world(), teacher) {
        return false;
    }
    match command {
        LIST => {
            if let Some(kind) = kind(scene.world(), teacher)
                && let Some(lesson) = asks(scene, teacher, kind)
            {
                list(scene, teacher, who, lesson);
            }
            true
        }
        GIVE => give(scene, who, argument),
        _ => false,
    }
}

fn kind(world: &World, who: CharacterId) -> Option<MonsterNumber> {
    match world.character(who)?.kind() {
        Kind::Monster(kind) => Some(kind),
        Kind::Player => None,
    }
}

fn list(scene: &mut impl Stage, teacher: CharacterId, who: CharacterId, lesson: Lesson) {
    let lord = scene.world().rank(who).trust >= trust::LORD;
    let n = scene.world().offerings(lesson).len();
    if lord {
        let (affect, minimum) = lesson.asks();
        let count = if n == 0 { -1 } else { n as i32 };
        let name = name_of_change(affect);
        scene.tell(
            who,
            &format!("obj_count:{count}  affect:{name}  min_affect:{minimum}\n\r"),
        );
        scene.tell(who, "number     modifier  vnum count limit name\n\r");
    } else {
        scene.tell(who, "I take the following items: \n\r");
    }
    let choice = scene.world().wants(teacher);
    for i in 0..n {
        let world = scene.world();
        let Some(offer) = world.offerings(lesson).get(i) else {
            break;
        };
        let number = offer.number;
        let Some(kind) = world.item_kinds().find(number) else {
            continue;
        };
        let mut line = Vec::new();
        if lord && let Some(count) = world.item_count(number) {
            let mark = if choice == Some(number) { '*' } else { ' ' };
            let prefix = format!(
                "{i:6} {mark} {:10} {:5} {:5} {:5} ",
                offer.modifier,
                number.0,
                count.all(),
                count.limit
            );
            line.extend(prefix.as_bytes());
        }
        line.extend(kind.name.as_bytes());
        line.extend(b"\n\r");
        scene.tell(who, &line);
    }
}

fn shows(scene: &mut impl Stage, from: CharacterId, to: CharacterId, item: ItemId, back: bool) {
    let act = |text| Act::new(text, from).towards(to).with(item).hidden();
    let own = act("You give $p to $N.");
    if !back {
        scene.act(&own, To::Actor);
    }
    scene.act(&act("$n gives $p to $N."), To::Room);
    scene.act(&act("$n gives you $p."), To::Other);
    if back {
        scene.act(&own, To::Actor);
    }
}

/// split_last uses the last space. With two masters in a room a gift
/// can be for the other one, even when that one is sleeping.
fn give(scene: &mut (impl Making + Speaking), who: CharacterId, argument: &[u8]) -> bool {
    let (what, name) = argument
        .iter()
        .rposition(|b| *b == b' ')
        .map_or((argument, &b""[..]), |i| {
            (&argument[..i], &argument[i + 1..])
        });
    let teacher = find::person(scene, who, Wanted::read(name), People::Here);
    let Some(teacher) = teacher.filter(|_| !name.is_empty()) else {
        scene.tell(who, "To whom?\n\r");
        return false;
    };
    let Some(kind) = kind(scene.world(), teacher) else {
        return false;
    };
    if Lesson::of(kind).is_none() || shops::kept_by(scene.world(), teacher).is_some() {
        return false;
    }
    let item = find::item(scene, who, Wanted::read(what), Things::Carried);
    let Some(item) = item.filter(|_| !what.is_empty()) else {
        scene.tell(who, "Give what?\n\r");
        return true;
    };
    let Some(lesson) = asks(scene, teacher, kind) else {
        return true;
    };
    let world = scene.world();
    let Some(is) = world.character(who) else {
        return true;
    };
    let Some(player) = is.player() else {
        speech::say(
            scene,
            teacher,
            b"Go away mutt!  You bother me.",
            Tone::Plain,
        );
        return true;
    };
    if lesson == Lesson::HitPoints && player.learned.hit_point_rule != 2 {
        speech::say(
            scene,
            teacher,
            b"I'm sorry, HP dming has been done away with...",
            Tone::Plain,
        );
        return true;
    }
    let cursed = world
        .item(item)
        .is_some_and(|item| item.flags.has(ItemFlags::NODROP));
    if cursed && !is_immortal(is, &world.rank(who)) {
        scene.tell(who, "You can't let go of it, it must be CURSED!\n\r");
        return true;
    }
    shows(scene, who, teacher, item, false);
    match scene.world_mut().paid_lesson(teacher, who, item) {
        Err(Refusal::Gone) => (),
        Err(reason) => {
            let words = match reason {
                Refusal::Experience => "You need to be more experienced before I can help you.",
                Refusal::Gold => "You can't afford my help.",
                _ => "Thank you, but that's useless to me.",
            };
            speech::say(scene, teacher, words.as_bytes(), Tone::Plain);
            speech::say(scene, teacher, b"I think I'll be nice today.", Tone::Plain);
            // The returned item becomes the first thing carried. A program
            // that heard the reply may already have taken it away.
            let hands = Place::Carried(who);
            if scene.world().place(item) == Some(hands)
                && scene.world_mut().put(item, hands).is_ok()
            {
                shows(scene, teacher, who, item, true);
            }
        }
        Ok(note) => {
            if let Some(note) = note {
                report(scene, who, note);
            }
            let act = Act::new("$N waves his hands and $p turns to dust.", who)
                .towards(teacher)
                .with(item)
                .hidden();
            scene.act(&act, To::Actor);
            scene.act(&act, To::Room);
            let thanks = Act::new("You destroy $p in helping $N", teacher)
                .towards(who)
                .with(item)
                .hidden();
            scene.act(&thanks, To::Actor);
            scene.world_mut().remove_item(item);
        }
    }
    true
}

fn report(scene: &mut impl Stage, who: CharacterId, note: Note) {
    match note {
        Note::OverSixHundred => {
            if let Some(is) = scene.world().character(who) {
                let text = [
                    is.about().short_description.as_bytes(),
                    b" just tried to dm hp with over 600 hp.\n\r",
                ]
                .concat();
                all_gods_read(scene, &text);
            }
        }
        Note::NoClass => all_gods_read(scene, "Error in dm_scale_buy, char has no class?"),
        Note::UnknownItem => all_gods_read(scene, "Error in dm_scale_buy, object not in table"),
    }
}
