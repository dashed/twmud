//! Which spells and songs somebody knows, and what they pay for: `do_myspells` and `do_ongoing_mana` in
//! `spell_parser.c`, and `do_mysongs` in `skills.c`.

use crate::asking::HOUND;
use crate::class::Class;
use crate::effects::lasting::Lasts;
use crate::sight::is_immortal;
use crate::skills::{Known, Skill};
use crate::telling::{Connections, Pages, Telling, padded};
use crate::world::live::CharacterId;

const END: &str = "\n\r";

/// Each C++ list has room for this many bytes of whole lines, then END and the final zero.
fn fits(used: usize, line: usize) -> bool {
    const MOST: usize = 16_383;
    used <= MOST && line <= MOST - used
}

/// Both lists have all that somebody has learned. They differ in who gets them.
#[derive(Clone, Copy)]
enum List {
    Spells,
    Songs,
}

impl List {
    /// What somebody reads instead who is best as this. A god is never refused.
    fn refusal(self, best: Class) -> Option<&'static str> {
        use Class::{
            Bard, Cleric, Druid, Mage, Monk, Paladin, Psionicist, Ranger, Shifter, Thief, Warrior,
        };
        Some(match (self, best) {
            (List::Spells, Mage | Cleric | Druid | Psionicist | Shifter | Paladin | Ranger)
            | (List::Songs, Bard) => return None,
            (_, Warrior) => "Think you had better stick to fighting...\n\r",
            (_, Thief) => "Think you should stick to robbing and killing...\n\r",
            (_, Monk) => "Think you should stick to kicking ass...\n\r",
            (List::Spells, Bard) => "You should stick to singing and dancing...\n\r",
            (List::Songs, Mage) => "You can barely chant, and you want to sing songs?...\n\r",
            (List::Songs, Cleric) => "Sorry, the only songs you know are hymns.\n\r",
            (List::Songs, Paladin) => "If you prayed REALLY hard, you might sing well.. nah.\n\r",
            (List::Songs, Psionicist) => "You can't think of any songs ...\n\r",
            (List::Songs, Shifter) => "You should stick to imitating Elvis...\n\r",
            (List::Songs, Druid) => "You should stick to hugging trees...\n\r",
            (List::Songs, Ranger) => "You can barely whistle in tune...\n\r",
        })
    }

    fn show(self, game: &mut impl Pages, who: CharacterId) {
        let world = game.world();
        let (Some(is), Some(classes)) = (world.character(who), world.classes_of(who)) else {
            return;
        };
        if !is.is_player() {
            return game.tell(who, HOUND);
        }
        let is_god = is_immortal(is, &world.rank(who));
        if !is_god && let Some(refusal) = self.refusal(classes.best_for_magic()) {
            return game.tell(who, refusal);
        }
        let mut list = String::new();
        let mut is_whole = true;
        let now = world.skills_of(who);
        for skill in Skill::ALL {
            let known = Known(now.as_ref().map_or(0, |all| all.percent(*skill)));
            if known == Known(0) || !is_god && !skill.is_open_to(&classes) {
                continue;
            }
            let terms = skill.terms();
            let line = format!(
                "{:<20}  Mana: {:3},{}\n\r",
                terms.name,
                terms.mana,
                known.stars()
            );
            if !fits(list.len(), line.len()) {
                is_whole = false;
                break;
            }
            list += &line;
        }
        if !is_whole {
            game.tell(
                who,
                match self {
                    List::Spells => "You just know too many spells...\n\r",
                    List::Songs => "You just know too many songs...\n\r",
                },
            );
        }
        game.page(who, (list + END).as_bytes());
    }
}

pub fn spells(game: &mut impl Pages, who: CharacterId) {
    List::Spells.show(game, who);
}

pub fn songs(game: &mut impl Pages, who: CharacterId) {
    List::Songs.show(game, who);
}

/// What takes mana from them each hour, on whom, and how much it is together.
pub fn leeches(game: &mut impl Connections, who: CharacterId) {
    let mut lines = Vec::new();
    let mut total = 0;
    let world = game.world();
    for (_, other) in world.characters() {
        let effects = other.causes().effects().list();
        // What one spell does in several parts is one line.
        for parts in
            effects.chunk_by(|(_, one), (_, next)| (one.of, one.caster) == (next.of, next.caster))
        {
            let (_, first) = &parts[0];
            // The world keeps the own body of a caster who has a shape now.
            if first.caster.map(|caster| world.has_theirs(caster)) != Some(who) {
                continue;
            }
            let costs = parts.iter().map(|(_, part)| match part.lasts {
                Lasts::Mana { cost, .. } => cost,
                Lasts::Hours | Lasts::Rounds => 0,
            });
            let cost: i64 = costs.map(i64::from).sum();
            total += cost;
            if first.of != 0 && cost != 0 {
                // Each line of `show_ongoing` has its own 256 bytes, including the final zero.
                let end = lines.len() + 255;
                padded(&mut lines, other.about().short_description.as_bytes(), 20);
                lines.extend(
                    format!(" {cost:3} {}\n\r", Skill::name_of(first.of.into())).as_bytes(),
                );
                lines.truncate(end);
            }
        }
    }
    lines.extend(format!("{:<20} {total:3}\n\r", "Total:").as_bytes());
    game.tell(who, &lines[..]);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A line is shown exactly when it and the ending both fit the array in the server.
    #[kani::proof]
    fn a_list_has_room_for_its_end() {
        let (used, line): (usize, usize) = (kani::any(), kani::any());
        let bytes = used as u128 + line as u128 + END.len() as u128 + 1;
        const ROOM: u128 = 16_384 + 2;
        kani::cover!(fits(used, line) && bytes == ROOM, "the last line just fits");
        kani::cover!(!fits(used, line) && bytes == ROOM + 1, "one byte too many");
        assert!(fits(used, line) == (bytes <= ROOM));
    }
}
