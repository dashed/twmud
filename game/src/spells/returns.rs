//! `resurrection`: somebody dead is alive again: `spell_resurrection` in magic.c.
//!
//! A monster comes back weak, and thanks the caster or follows them. What brings a player back is not
//! here yet. TODO(#20)

use super::company::{comes, empties, follows, new};
use super::makes::FAILS;
use super::working::{Magic, Working, level_of, reads};
use crate::following::{by_magic, has_place};
use crate::leaving::{self, Leaver};
use crate::recovery::body;
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::flags::Immunities;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Corpse, ItemId};
use crate::world::number::MonsterNumber;
use rules::life::Living;

/// So much gold the gods want for each level of a monster.
const FOR_A_LEVEL: u32 = 1_000;

pub(super) fn bring_back(stage: &mut impl Magic, working: &Working, corpse: ItemId) {
    let caster = working.caster;
    if !has_place(stage, caster) {
        return;
    }
    match stage.world().item(corpse).and_then(|is| is.corpse()) {
        None => (),
        Some(Corpse::OfMonster(kind)) => a_monster(stage, working, corpse, kind),
        Some(Corpse::OfPlayer(_)) => stage.lacks(caster, working.spell),
        Some(Corpse::OfNobody) => {
            let text = "That's doesn't appear to be a real pc.\n\r";
            reads(stage, caster, text);
        }
    }
}

fn a_monster(stage: &mut impl Magic, working: &Working, corpse: ItemId, kind: MonsterNumber) {
    let caster = working.caster;
    let Some(who) = new(stage, kind) else {
        return reads(stage, caster, FAILS);
    };
    if stage.world().rank(caster).trust == 0 && !gives_gold(stage, caster, who) {
        reads(
            stage,
            caster,
            "The gods are not happy with your sacrifice.\n\r",
        );
        let gone = leaving::leaves(stage, Leaver::Monster(who));
        debug_assert!(gone.is_ok(), "nobody has seen it, and it has nothing");
        return;
    }
    comes(stage, caster, who);
    stage.world_mut().comes_to_life(who);
    let act = Act::new("With mystic power, $n resurrects a corpse.", caster);
    stage.act(&act.hidden(), To::Room);
    let act = Act::new("$N slowly rises from the ground.", caster).towards(who);
    stage.act(&act, To::Room);

    let world = stage.world();
    let escape = world.escape(who, caster, Skill::Resurrection, 7, Immunities::CHARM);
    if escape.comes(stage.random()) {
        stage.says(who, "Thank you very much!");
        let most = body(stage, who, stage.now()).map_or(1, |body| body.most_hit_points());
        let points = Living::nearest((most / 2).into(), most);
        stage.world_mut().has_hit_points(who, points);
    } else if let Some(bond) = by_magic(stage.world(), who, caster, Skill::Resurrection, -4) {
        follows(stage, caster, who, bond);
    }
    empties(stage.world_mut(), corpse, who);
    stage.world_mut().remove_item(corpse);
}

/// Whether the caster had the gold that the gods want for this monster. They have it now.
fn gives_gold(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) -> bool {
    let price = u32::from(level_of(stage.world(), who)) * FOR_A_LEVEL;
    let (from, to) = (Purse::Hand(caster), Purse::Outside(Outside::Spent));
    stage.world_mut().pay(from, to, price).is_ok()
}
