//! What the server keeps of skills, spells, killings and missing help topics. These four files
//! live beside the game library. Only an error writing one is for the main log (`file_log`).

use crate::fight::{Breath, Means};
use crate::notes::{self, Full, MOST_RECORDED};
use crate::skills::Skill;
use crate::spells::working::{Goal, Working};
use crate::world::live::{Character, CharacterId, World};

/// The body that acts counts. The names come from the world at this very moment.
pub enum Action<'a> {
    Tried(CharacterId, Skill),
    Cast(Working<'a>),
    Breathed(CharacterId, Breath),
    Killed(&'a [u8]),
    Unknown(&'a [u8]),
}

pub trait FileLog {
    fn file_log(&mut self, action: Action<'_>);
}

/// Which file takes this line is decided with the line.
pub struct Line {
    name: &'static str,
    bytes: Vec<u8>,
}

impl Line {
    fn new(name: &'static str, mut bytes: Vec<u8>) -> Line {
        bytes.push(b'\n');
        Line { name, bytes }
    }

    pub fn file(&self) -> &'static str {
        self.name
    }

    pub fn behind(&self, bytes: u64) -> Result<&[u8], Full> {
        if notes::fits(MOST_RECORDED, bytes, self.bytes.len()) {
            Ok(&self.bytes)
        } else {
            Err(Full)
        }
    }
}

impl Action<'_> {
    pub fn line(self, world: &World) -> Option<Line> {
        fn shown(who: &Character) -> &[u8] {
            who.about().short_description.as_bytes()
        }
        let by = |who| world.character(who).filter(|is| is.is_player()).map(shown);
        let (name, bytes) = match self {
            Self::Tried(who, skill) => (
                "actions/skills.log",
                used(by(who)?, skill.terms().name, None),
            ),
            Self::Cast(working) => {
                let caster = by(working.caster)?;
                let on = match working.on {
                    // cast_locate_object always passes a null character, even for a weapon.
                    Some(Goal::Somebody(_)) if working.spell == Skill::LocateObject => None,
                    Some(Goal::Somebody(who)) => world.character(who).map(shown),
                    Some(Goal::Something(item)) => {
                        world.item(item).map(|thing| thing.name.as_bytes())
                    }
                    Some(Goal::Words(word)) => Some(word),
                    None => None,
                };
                (
                    "actions/spells.log",
                    used(caster, working.spell.terms().name, on),
                )
            }
            Self::Breathed(who, breath) => {
                let caster = by(who)?;
                let name = Skill::name_of(Means::Breath(breath).number());
                ("actions/spells.log", used(caster, &name, None))
            }
            // DamageEpilog writes into a char[MAX_INPUT_LENGTH].
            Self::Killed(text) => ("pkill/death.log", text[..text.len().min(1023)].to_vec()),
            Self::Unknown(topic) => ("help_request/unknown_topic.log", topic.to_vec()),
        };
        Some(Line::new(name, bytes))
    }
}

/// `can_do` and `do_spell` have 255 bytes including the final zero. The newline of `file_log`
/// comes after that, even if the earlier pair of bytes did not fit.
fn used(who: &[u8], what: &str, on: Option<&[u8]>) -> Vec<u8> {
    let comma: &[u8] = if on.is_some() { b"," } else { b"" };
    let mut line = Vec::new();
    for field in [
        who,
        b",",
        what.as_bytes(),
        comma,
        on.unwrap_or_default(),
        b"\n\r",
    ] {
        let room = 254 - line.len();
        line.extend_from_slice(&field[..field.len().min(room)]);
    }
    line
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A target of any length that matters to the 255-byte buffer, and any position
    /// in the output, including each of the three possible bytes at the end.
    #[kani::proof]
    #[kani::unwind(8)]
    fn a_cut_target_still_ends_its_line() {
        let target = [b't'; 255];
        let count = usize::from(kani::any::<u8>());
        let named = kani::any::<bool>();
        let on = named.then_some(&target[..count]);
        let entry = Line::new("actions/spells.log", used(b"a", "b", on));
        let body = if named { (count + 6).min(254) } else { 5 };
        let row = entry.behind(0).expect("a new file");
        assert!(row.len() == body + 1);
        let before: u64 = kani::any();
        assert!(entry.behind(before).is_ok() == (before < MOST_RECORDED - body as u64));

        let at = usize::from(kani::any::<u8>());
        kani::assume(at <= body);
        let first_end = if named { count + 4 } else { 3 };
        let expected = match at {
            0 => b'a',
            1 => b',',
            2 => b'b',
            n if n == body => b'\n',
            3 if named => b',',
            n if named && n < 4 + count => b't',
            n if n == first_end => b'\n',
            _ => b'\r',
        };
        assert!(row[at] == expected);
        kani::cover!(
            named && count == 249 && row[253] == b'\n',
            "only the first of the pair"
        );
        kani::cover!(
            named && count == 255 && row[253] == b't',
            "no room for the pair"
        );
        kani::cover!(
            !named && row[4] == b'\r',
            "no comma when there is no target"
        );
    }
}
