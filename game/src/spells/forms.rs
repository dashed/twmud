//! Spells and skills after which somebody is in another body. What it is like then is for
//! [`crate::shapes`].

use super::company::{calls, new};
use super::working::{Around, Magic, Source, Working, is_around, level_of, reads};
use crate::channels::log::all_gods_read;
use crate::commands::first_that_counts;
use crate::shapes::{self, Guise, Polymorph};
use crate::telling::Attention;
use crate::world::live::{CannotChange, CharacterId};

/// `cast_poly_self` in spells.c.
pub(super) fn polymorph(stage: &mut impl Magic, working: &Working, words: &[u8]) {
    if !is_themselves(stage, working.caster) || !can_change(stage, working, "polymorph") {
        return;
    }
    let (word, _) = first_that_counts(words);
    match Polymorph::named(&word, level_of(stage.world(), working.caster)) {
        Some(into) => changes(stage, working.caster, into, "polymorph"),
        None => reads(
            stage,
            working.caster,
            "Could not find anything like that.\n\r",
        ),
    }
}

/// `cast_tree` in spells.c.
pub(super) fn become_a_tree(stage: &mut impl Magic, working: &Working) {
    let caster = working.caster;
    if !is_themselves(stage, caster) {
        return;
    }
    if !is_around(stage, caster, Around::Wilds) {
        return reads(stage, caster, "You must be in the wilderness.\n\r");
    }
    if can_change(stage, working, "tree") {
        changes(stage, caster, Polymorph::TREE, "tree");
    }
}

/// A player in their own body. Nobody goes from one shape into the next.
fn is_themselves(stage: &mut impl Magic, caster: CharacterId) -> bool {
    let is_a_player = stage.world().is_themselves(caster);
    if !is_a_player {
        reads(stage, caster, "You don't really want to do that.\n\r");
    }
    is_a_player
}

/// Nothing but the spell itself does it. Without their connection nobody could act in the shape.
fn can_change(stage: &mut impl Magic, working: &Working, spell: &str) -> bool {
    if working.source != Source::Spell {
        all_gods_read(stage, &format!("illegal call to {spell}"));
        return false;
    }
    stage.attention(working.caster) != Attention::Away
}

/// A shifter makes this of themselves. They have paid for it by now.
pub(super) fn becomes(stage: &mut impl Magic, working: &Working, guise: &Guise) {
    let me = working.caster;
    let Some(shape) = new(stage, guise.kind) else {
        all_gods_read(
            stage,
            &format!("screwup in {} skill.", working.spell.terms().name),
        );
        return reads(stage, me, shapes::NO_SUCH_BODY);
    };
    if shapes::becomes(stage, me, shape, guise).is_err() {
        shapes::is_not_needed(stage, shape);
    }
}

fn changes(stage: &mut impl Magic, caster: CharacterId, into: Polymorph, spell: &str) {
    let named = format!("{spell} spell");
    let Some(shape) = calls(stage, caster, into.kind(), &named) else {
        return;
    };
    let now = stage.now();
    let changed: Result<(), CannotChange> = shapes::polymorph(stage, caster, shape, into, now);
    if changed.is_err() {
        shapes::is_not_needed(stage, shape);
    }
}
