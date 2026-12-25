//! Magic that comes out of a thing: of a potion for whoever drinks it, of a scroll that somebody
//! reads aloud, and of a wand or a staff that they hold. `do_quaff`, `do_recite` and `do_use` in
//! act.other.c.

use super::caster::goes_off;
use super::casting::Scene as _;
use super::target::{Target, find};
use super::working::{Goal, Source, classes_of, reads};
use crate::class::Class;
use crate::commands::first_that_counts;
use crate::find::is_named;
use crate::pulse::ROUND;
use crate::random::Random as _;
use crate::skills::{Played, Skill, Targets, UserScene};
use crate::slot::Slot;
use crate::spells::target::{Around as _, Where};
use crate::telling::{Act, Other, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, ItemFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, ItemTraits};

const NOT_THERE: &str = "You do not have that item.";

/// The level at which something casts, whatever is written in it.
fn level(item: &ItemTraits) -> u8 {
    item.values[0].clamp(1, u8::MAX.into()) as u8
}

/// What stands in a scroll or a potion as its spells.
fn numbers(item: &ItemTraits) -> impl Iterator<Item = i32> {
    item.values[1..]
        .iter()
        .copied()
        .filter(|number| *number >= 1)
}

/// A spell by its number. What stands there and is none is only noted.
fn spell_of(
    stage: &mut impl Played,
    number: i32,
    item: &ItemTraits,
    complaint: &str,
) -> Option<Skill> {
    let spell = spell(number);
    if spell.is_none() {
        complain(stage, complaint, number, item);
    }
    spell
}

/// Whether somebody is still in the game: what they use can make them run to where somebody kills
/// them, or kill one who takes them along.
fn is_here(stage: &impl Played, who: CharacterId) -> bool {
    stage.world().character(who).is_some()
}

fn spell(number: i32) -> Option<Skill> {
    Skill::from_number(number).filter(|spell| spell.terms().is_cast)
}

fn complain(stage: &mut impl Played, complaint: &str, number: i32, item: &ItemTraits) {
    let text = format!("{complaint} {number} on ");
    stage.log(&[text.as_bytes(), item.name.as_bytes()].concat());
}

/// What somebody carries by this name, or holds.
fn at_hand(stage: &impl Played, name: &[u8]) -> Option<(ItemId, bool)> {
    if let Some(Target::Item(carried)) = stage.find(name, Where::Carried) {
        return Some((carried, false));
    }
    held(stage, name).map(|held| (held, true))
}

fn held(stage: &impl Played, name: &[u8]) -> Option<ItemId> {
    let world = stage.world();
    let held = world.worn(stage.player(), Slot::Held)?;
    is_named(name, world.item(held)?.name.as_bytes()).then_some(held)
}

fn shows(stage: &mut impl Played, item: ItemId, own: &'static str, others: &'static str) {
    let me = stage.player();
    let act = |text: &'static str| Act::new(text, me).with(item);
    stage.act(&act(others).hidden(), To::Room);
    stage.act(&act(own), To::Actor);
}

/// Whether magic fades away here, which everybody reads: `check_nomagic`.
fn fades(stage: &mut impl Played) -> bool {
    let me = stage.player();
    let is_free = stage.is_magic_free() && stage.caster().is_some_and(|caster| !caster.is_god);
    if is_free && let Some(room) = stage.world().room_of(me) {
        stage.tell_room(room, "The magic fades away.\n\r", &[]);
    }
    is_free
}

/// Whether this is an attack where nobody may begin one, which they read.
fn is_impolite(stage: &mut impl Played, spell: Skill) -> bool {
    let is_attack = spell.terms().targets.has(Targets::VIOLENT);
    let is_impolite = is_attack && stage.user().in_peace;
    if is_impolite {
        reads(stage, stage.player(), "Impolite magic is banned here.\n\r");
    }
    is_impolite
}

fn goal(target: Target) -> Option<Goal> {
    match target {
        Target::Character(who) => Some(Goal::Somebody(who)),
        Target::Item(what) => Some(Goal::Something(what)),
        Target::Word(word) => Some(Goal::Words(word)),
        Target::Nothing => None,
    }
}

/// Somebody drinks a potion. In a fight it can break first.
pub fn quaff<S: Played>(stage: &mut S, argument: &[u8]) {
    let me = stage.player();
    let start = argument.iter().position(|byte| !byte.is_ascii_whitespace());
    let name = &argument[start.unwrap_or(argument.len())..];
    let Some((id, is_held)) = at_hand(stage, name) else {
        return stage.act(&Act::new(NOT_THERE, me), To::Actor);
    };
    let Some(potion) = traits(stage, id) else {
        return;
    };
    if potion.kind != ItemKind::Potion.into() {
        return stage.act(&Act::new("You can only quaff potions.", me), To::Actor);
    }
    shows(stage, id, "You quaff $p which dissolves.", "$n quaffs $p.");

    if stage.enemy().is_some() {
        let dexterity = stage
            .world()
            .abilities_of(me)
            .map_or(0, |has| has.dexterity());
        let steady = i32::from(dexterity) - if is_held { 0 } else { 4 };
        if stage.random().number(1, 20) > steady {
            let others = "$n is jolted and drops $p!  It shatters!";
            let own = "You arm is jolted and $p flies from your hand, *SMASH*";
            // Whoever cannot see themselves does not read it.
            for (text, to) in [(others, To::Room), (own, To::Actor)] {
                stage.act(&Act::new(text, me).with(id).hidden(), to);
            }
            stage.world_mut().remove_item(id);
            return;
        }
    }
    for number in numbers(&potion) {
        if !is_here(stage, me) {
            break;
        }
        let Some(spell) = spell_of(stage, number, &potion, "Illegal Potion Spell:") else {
            continue;
        };
        if !potion.flags.has(ItemFlags::MAGIC) || !fades(stage) {
            let on = Some(Goal::Somebody(me));
            goes_off(stage, spell, level(&potion), Source::Potion, on);
        }
    }
    stage.world_mut().remove_item(id);
    stage.waits(ROUND);
}

/// Somebody reads a scroll aloud, which burns.
pub fn recite<S: Played>(stage: &mut S, argument: &[u8]) {
    let me = stage.player();
    if !stage.world().can_know(me) {
        return;
    }
    if is_silent(stage) {
        return reads(stage, me, "It's way to quiet here for that.\n\r");
    }
    let (name, rest) = first_that_counts(argument);
    let Some((id, _)) = at_hand(stage, &name) else {
        return stage.act(&Act::new(NOT_THERE, me), To::Actor);
    };
    let Some(scroll) = traits(stage, id) else {
        return;
    };
    if scroll.kind != ItemKind::Scroll.into() {
        let text = "Recite is normally used for scrolls.";
        return stage.act(&Act::new(text, me), To::Actor);
    }
    let spells = numbers(&scroll).filter_map(|n| spell_of(stage, n, &scroll, "Illegal spell"));
    let spells: Vec<Skill> = spells.collect();
    let is_for_all = [Skill::WordOfRecall, Skill::Identify]
        .into_iter()
        .any(|spell| scroll.values[1] == i32::from(spell.number()));
    if !can_read(stage, me) && !is_for_all {
        return reads(stage, me, "You can't understand this...\n\r");
    }
    // All of them go on the same.
    let targets = spells.iter().map(|spell| spell.terms().targets.0);
    let targets = Targets(targets.fold(!0, |all, targets| all & targets));
    let (whom, _) = first_that_counts(rest);
    let Some(target) = target(stage, targets, &whom) else {
        return;
    };
    let own = "You recite $p which bursts into flame.";
    shows(stage, id, own, "$n recites $p.");
    if !fades(stage) {
        for spell in spells {
            if is_impolite(stage, spell) {
                continue;
            }
            goes_off(stage, spell, level(&scroll), Source::Scroll, goal(target));
            // The others were for the same one, or the same thing.
            let is_over = match target {
                Target::Character(who) => !is_here(stage, who),
                Target::Item(what) => stage.world().item(what).is_none(),
                Target::Word(_) | Target::Nothing => false,
            };
            if is_over || !is_here(stage, me) {
                break;
            }
        }
    }
    stage.world_mut().remove_item(id);
}

/// Somebody lets the spell out of the wand or the staff that they hold.
pub fn use_held<S: Played>(stage: &mut S, argument: &[u8]) {
    let me = stage.player();
    let (name, rest) = first_that_counts(argument);
    let Some(id) = held(stage, &name) else {
        let text = "You do not hold that item in your hand.";
        return stage.act(&Act::new(text, me), To::Actor);
    };
    if stage.world().rider(me).is_some() {
        return;
    }
    let Some(stick) = traits(stage, id) else {
        return;
    };
    match stick.kind.known() {
        Some(ItemKind::Staff) => tap(stage, id, &stick),
        Some(ItemKind::Wand) => point(stage, id, &stick, rest),
        _ => reads(
            stage,
            me,
            "Use is normally only for wand's and staff's.\n\r",
        ),
    }
}

/// The spell of a staff is for all who are around.
fn tap<S: Played>(stage: &mut S, id: ItemId, staff: &ItemTraits) {
    let own = "You tap $p three times on the ground.";
    shows(stage, id, own, "$n taps $p three times on the ground.");
    let [_, _, charges, number] = staff.values;
    if charges <= 0 {
        return reads(stage, stage.player(), "The staff seems powerless.\n\r");
    }
    let Some(spell) = spell_of(stage, number, staff, "Illegal Staff Spell:") else {
        return;
    };
    if is_impolite(stage, spell) || fades(stage) {
        return;
    }
    goes_off(stage, spell, level(staff), Source::Staff, None);
    uses_a_charge(stage, id);
    stage.waits(ROUND);
}

/// The spell of a wand is for one.
fn point<S: Played>(stage: &mut S, id: ItemId, wand: &ItemTraits, rest: &[u8]) {
    let me = stage.player();
    let [_, _, charges, number] = wand.values;
    let powerless = "The wand seems powerless.\n\r";
    let Some(spell) = spell_of(stage, number, wand, "Illegal spell") else {
        return reads(stage, me, powerless);
    };
    let (whom, _) = first_that_counts(rest);
    let Some(target) = target(stage, spell.terms().targets, &whom) else {
        return;
    };
    let at = match target {
        Target::Character(who) => Some((
            "You point $p at $N.",
            "$n point $p at $N.",
            Other::Character(who),
        )),
        Target::Item(what) => Some((
            "You point $p at $P.",
            "$n point $p at $P.",
            Other::Item(what),
        )),
        // The server makes a thing out of a word, which has no name to say, and says that the wand is
        // pointed at it. No wand that there is has a spell for a word: "locate object" is the only one.
        Target::Word(_) | Target::Nothing => None,
    };
    if let Some((own, others, at)) = at {
        let act = |text| Act {
            other: at,
            ..Act::new(text, me).with(id)
        };
        stage.act(&act(others).hidden(), To::Room);
        stage.act(&act(own), To::Actor);
    }
    if is_impolite(stage, spell) {
        return;
    }
    if charges <= 0 {
        return reads(stage, me, powerless);
    }
    if fades(stage) {
        return;
    }
    uses_a_charge(stage, id);
    goes_off(stage, spell, level(wand), Source::Wand, goal(target));
    stage.waits(ROUND);
}

fn uses_a_charge(stage: &mut impl Played, id: ItemId) {
    if let Some(stick) = stage.world_mut().item_mut(id) {
        stick.values[2] -= 1;
    }
}

fn traits(stage: &impl Played, id: ItemId) -> Option<ItemTraits> {
    stage.world().item(id).map(|item| ItemTraits::clone(item))
}

/// Whether nothing can be heard from them, also if they are a god: `check_soundproof`.
fn is_silent(stage: &impl Played) -> bool {
    let me = stage.player();
    let world = stage.world();
    let flags = world.flags_of(me).unwrap_or_default();
    let room = world.room_of(me).and_then(|room| world.room(room));
    flags.affected.has(AffectFlags::SILENCE)
        || room.is_some_and(|room| room.flags.has(RoomFlags::SILENCE))
}

/// Whether they have a class in which one learns to read magic.
fn can_read(stage: &impl Played, who: CharacterId) -> bool {
    let classes = classes_of(stage.world(), who).set;
    let reads = |class: &Class| !matches!(class, Class::Warrior | Class::Thief);
    Class::ALL
        .iter()
        .any(|class| reads(class) && classes.has(*class))
}

/// What they mean by this word, if there is one. None if there is nothing like that, which they
/// read.
fn target<'a>(stage: &mut impl Played, targets: Targets, name: &'a [u8]) -> Option<Target<'a>> {
    let name = Some(name).filter(|name| !name.is_empty());
    match find(targets, name, stage) {
        Ok(target) => Some(target),
        Err(no) => {
            reads(stage, stage.player(), no.text());
            None
        }
    }
}
