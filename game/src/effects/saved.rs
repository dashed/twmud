//! What somebody is under, in a save: `putaffects` and `getaffects` in db.player.c.

use crate::save::Effect as Saved;
use crate::skills::Skill;

use super::change::Change;
use super::{Effects, Kept};

/// `LAST_APPLY` in structs.h: the last thing that an effect can change.
const LAST: i8 = 78;

/// An effect in a save that does not go on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    /// Its last hour had begun.
    Over { spell: i16 },
    /// There is no such spell or skill, or nothing with this number that it could change. Only a
    /// damaged save has one.
    Unknown(Saved),
}

impl Lost {
    /// The line that the log gets, for the next save has not got it any more. Nobody is told of an
    /// effect that was over.
    pub fn line(&self, name: &str) -> Option<String> {
        let Lost::Unknown(effect) = self else {
            return None;
        };
        let Saved {
            spell,
            duration,
            modifier,
            applies_to,
            flags,
        } = effect;
        Some(format!(
            "{name} has an unknown effect, which is lost: spell {spell} for {duration} hours, \
             {applies_to} by {modifier}, flags {flags}"
        ))
    }
}

/// What a save has of these.
pub fn in_save(effects: &Effects) -> Vec<Saved> {
    let saved = effects.kept().into_iter().map(|kept| Saved {
        spell: kept.of,
        duration: kept.left,
        modifier: kept.change.by as i32,
        applies_to: kept.change.on,
        flags: kept.change.flags as i32,
    });
    saved.collect()
}

/// What somebody is under who comes in with a save that has these, and which of them they are not.
///
/// This is the only way for the number of a spell to come from a file into [`Effects`]. Everything
/// else that begins an effect has a [`Skill`].
pub fn of_save(saved: &[Saved]) -> (Effects, Vec<Lost>) {
    let mut kept = Vec::new();
    let mut lost = Vec::new();
    for effect in saved {
        match goes_on(effect) {
            Ok(one) => kept.push(one),
            Err(why) => lost.push(why),
        }
    }
    #[expect(clippy::disallowed_methods, reason = "they are all known")]
    let effects = Effects::of_save(&kept);
    (effects, lost)
}

fn goes_on(saved: &Saved) -> Result<Kept, Lost> {
    if saved.duration == 0 {
        return Err(Lost::Over { spell: saved.spell });
    }
    let Some(spell) = Skill::from_number(saved.spell.into()) else {
        return Err(Lost::Unknown(saved.clone()));
    };
    if !(0..=LAST).contains(&saved.applies_to) {
        return Err(Lost::Unknown(saved.clone()));
    }
    Ok(Kept {
        of: spell.number() as i16,
        left: saved.duration,
        change: Change {
            on: saved.applies_to,
            by: saved.modifier.into(),
            flags: saved.flags.into(),
        },
    })
}
