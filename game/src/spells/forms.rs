//! Spells after which the caster is in another body. What it is like then is for [`crate::shapes`].

use super::company::calls;
use super::working::{Around, Magic, Source, Working, is_around, level_of, reads};
use crate::commands::first_that_counts;
use crate::leaving::{self, Leaver};
use crate::shapes::{self, Polymorph};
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
    let is = stage.world().character(caster);
    let is_a_player = is.is_some_and(|is| is.player().is_some());
    if !is_a_player {
        reads(stage, caster, "You don't really want to do that.\n\r");
    }
    is_a_player
}

/// Nothing but the spell itself does it. Without their connection nobody could act in the shape.
fn can_change(stage: &mut impl Magic, working: &Working, spell: &str) -> bool {
    if working.source != Source::Spell {
        stage.log(format!("illegal call to {spell}").as_bytes());
        return false;
    }
    stage.attention(working.caster) != Attention::Away
}

fn changes(stage: &mut impl Magic, caster: CharacterId, into: Polymorph, spell: &str) {
    let named = format!("{spell} spell");
    let Some(shape) = calls(stage, caster, into.kind(), &named) else {
        return;
    };
    let now = stage.now();
    let changed: Result<(), CannotChange> = shapes::polymorph(stage, caster, shape, into, now);
    if changed.is_err() {
        let gone = leaving::leaves(stage, Leaver::Monster(shape));
        debug_assert!(gone.is_ok(), "nobody has seen it, and it has nothing");
    }
}
