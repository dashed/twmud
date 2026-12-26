//! Spells that make a thing out of nothing: a meal, a light, a scroll. The caster has it then.

use super::songs;
use super::working::{Around, Magic, Needs, Working, classes_of, reads};
use crate::channels::log::{all_gods_read, the_file_has};
use crate::class::Class;
use crate::commands::first_that_counts;
use crate::skills::Skill;
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, ItemId, Place};
use crate::world::making::exact_item;
use crate::world::number::ItemNumber;

/// A thing that a spell makes, always one of the same kind.
#[derive(Clone, Copy, Debug)]
pub struct Makes {
    /// What the log calls it, if the world has no such kind.
    called: &'static str,
    needs: Needs,
    kind: ItemNumber,
    filled: Filled,
    own: Own,
    /// What the others in the room read, if they see the caster.
    others: &'static str,
}

/// How it differs from others of its kind.
#[derive(Clone, Copy, Debug)]
enum Filled {
    AsUsual,
    /// A light that never goes out.
    ForEver,
    /// It feeds somebody for as many hours as the level divided by this, but 5 at least. Nothing
    /// in it is poisoned.
    Meal(i32),
    /// As much water as the level, but 10 at least, in a barrel that holds no more.
    Water,
}

/// What the caster reads of it.
#[derive(Clone, Copy, Debug)]
enum Own {
    /// If they are awake.
    Sees(&'static str),
    /// In any case.
    Reads(&'static str),
}

const APPEARS: Own = Own::Sees("You wave your hands and $p suddenly appears.");
const SHOWS_UP: &str = "$n waves $s hands and $p suddenly appears.";

const MEAL: Makes = Makes {
    called: "create food",
    needs: Needs(&[]),
    kind: ItemNumber(4052),
    filled: Filled::Meal(2),
    own: APPEARS,
    others: SHOWS_UP,
};

const LIGHT: Makes = Makes {
    called: "create light spell",
    kind: ItemNumber(20),
    filled: Filled::ForEver,
    ..MEAL
};

/// The same light, if a bard sings it.
const SONG_OF_LIGHT: Makes = Makes {
    own: Own::Sees("Your song becomes solid, and colasces into $p."),
    others: "$n's song takes on solidarity and form - it colasces into $p.",
    ..LIGHT
};

const SCROLL: Makes = Makes {
    called: "succor",
    kind: ItemNumber(3052),
    filled: Filled::AsUsual,
    own: Own::Sees("$CyYou wave your hands and $p suddenly appears."),
    others: "$Cy$n waves $s hands and $p suddenly appears.",
    ..MEAL
};

/// None if the spell makes nothing, or nothing that is always the same.
pub const fn of(spell: Skill) -> Option<&'static Makes> {
    Some(match spell {
        Skill::CreateLight => &LIGHT,
        Skill::CreateFood => &MEAL,
        Skill::CreateWater => {
            &const {
                Makes {
                    called: "create water",
                    kind: ItemNumber(6013),
                    filled: Filled::Water,
                    ..MEAL
                }
            }
        }
        Skill::Goodberry => {
            &const {
                Makes {
                    called: "goodberry",
                    needs: Needs(&[(
                        Around::Wilderness,
                        "You are not near any fruit bearing plants.\n\r",
                    )]),
                    kind: ItemNumber(18951),
                    filled: Filled::Meal(1),
                    own: Own::Reads(
                        "You wave your hands and receive a special berry from a fruit bearing \
                     plant.\n\r",
                    ),
                    others: "$n waves $s hands and a fruit bearing plant offers a special berry.",
                }
            }
        }
        Skill::Moonbeam => {
            &const {
                Makes {
                    called: "moonbeam spell",
                    needs: Needs(&[
                        (
                            Around::Outdoors,
                            "You must be outdoors to call upon the moon.\n\r",
                        ),
                        (Around::Night, "The moon is not out to help you.\n\r"),
                    ]),
                    kind: ItemNumber(18950),
                    filled: Filled::ForEver,
                    own: Own::Reads("You creates a lantern from beams of moonlight.\n\r"),
                    others: "$n creates a lantern from beams of moonlight.",
                }
            }
        }
        // A scroll of recall, and one of identify.
        Skill::Succor => &SCROLL,
        Skill::Knowledge => {
            &const {
                Makes {
                    called: "knowledge",
                    kind: ItemNumber(3050),
                    ..SCROLL
                }
            }
        }
        _ => return None,
    })
}

pub(super) fn carry_out(stage: &mut impl Magic, working: &Working, makes: &Makes) {
    let caster = working.caster;
    let is_sung = working.spell == Skill::CreateLight
        && classes_of(stage.world(), caster).set.has(Class::Bard);
    if is_sung {
        if songs::has_instrument(stage, caster) {
            make(stage, working, &SONG_OF_LIGHT);
        }
    } else if makes.needs.are_met(stage, caster) {
        make(stage, working, makes);
    }
}

fn make(stage: &mut impl Magic, working: &Working, makes: &Makes) {
    let caster = working.caster;
    let Some(item) = bring(stage, caster, makes.kind, makes.called) else {
        return;
    };
    let level = i32::from(working.level);
    if let Some(item) = stage.world_mut().item_mut(item) {
        let values = &mut item.values;
        match makes.filled {
            Filled::AsUsual => (),
            Filled::ForEver => values[2] = -1,
            Filled::Meal(by) => {
                values[0] = (level / by).max(5);
                values[3] = 0;
            }
            Filled::Water => *values = [level.max(10), level.max(10), 0, values[3]],
        }
    }
    shows_up(stage, caster, item, makes.own, makes.others);
}

fn shows_up(
    stage: &mut impl Magic,
    caster: CharacterId,
    item: ItemId,
    own: Own,
    others: &'static str,
) {
    let act = Act::new(others, caster).with(item).hidden();
    stage.act(&act, To::Room);
    match own {
        Own::Sees(text) => stage.act(&Act::new(text, caster).with(item), To::Actor),
        Own::Reads(text) => reads(stage, caster, text),
    }
}

pub(super) const FAILS: &str = "This spell is experiencing technical difficulty.\n\r";

/// Something of this kind that the caster has now, exactly as its file describes it. If the world
/// has no such kind, or it cannot come, they read so. The log says in which spell there is no such kind.
fn bring(
    stage: &mut impl Magic,
    caster: CharacterId,
    kind: ItemNumber,
    spell: &str,
) -> Option<ItemId> {
    let Some(template) = stage.world().item_kinds().find(kind).cloned() else {
        let text = format!("Object (V) {} does not exist in database.", kind.0);
        all_gods_read(stage, &text);
        has_no_such_kind(stage, caster, spell);
        return None;
    };
    let item = exact_item(&template, stage.random());
    let place = Place::Carried(caster);
    let comes = stage.world_mut().add_item(item, place);
    if let Err(why) = comes {
        the_file_has(stage, &format!("No {kind} for a spell: {why:?}"));
        reads(stage, caster, FAILS);
    }
    comes.ok()
}

/// The world has no such thing or monster as this spell makes. The caster reads so, and the log says in
/// which spell.
pub(super) fn has_no_such_kind(stage: &mut impl Magic, caster: CharacterId, spell: &str) {
    all_gods_read(stage, &format!("screwup in {spell}."));
    reads(stage, caster, FAILS);
}

/// Minor creation, which makes what the first of these words says: `cast_creation` in spells.c.
pub(super) fn create(stage: &mut impl Magic, caster: CharacterId, words: &[u8]) {
    let (word, _) = first_that_counts(words);
    let kind = match word.as_slice() {
        b"sword" => 3022,
        b"shield" => 3042,
        b"bag" => 3032,
        b"barrel" => 6013,
        b"food" => 4052,
        _ => {
            reads(stage, caster, "That is beyond your powers to create.\n\r");
            return;
        }
    };
    if let Some(item) = bring(stage, caster, ItemNumber(kind), "minor create spell") {
        shows_up(stage, caster, item, APPEARS, SHOWS_UP);
    }
}
