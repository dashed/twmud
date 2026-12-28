//! What is read of things that people do: the socials, the poses and the blows of a fight.
//! `boot_social_messages` and `boot_pose_messages` in act.social.c, `load_messages` in fight.c.

use super::super::text::Text;
use super::reader::{Findings, Reader};
use super::report::{LoadError, Note, Oddity, Problem, Record};
use super::{Files, Numbered, Table};

pub(super) const SOCIALS: &str = "actions";
pub(super) const POSES: &str = "poses";
pub(super) const BLOWS: &str = "messages";
pub(super) const FILES: [&str; 3] = [SOCIALS, POSES, BLOWS];

/// The server has so many bytes for the word in front of a blow, or behind the last.
const WORD: usize = 100;

/// The server has room for as many poses, and for as many blows.
const MOST: usize = 60;

/// A text of these files in which codes are read, such as `$n` for whoever does it. It becomes a
/// [`Phrase`](crate::telling::Phrase).
///
/// Only the readers of the files make one. So nothing that somebody typed gets into it, also when
/// it is kept somewhere and read back:
///
/// ```compile_fail,E0423
/// use game::world::template::WithCodes;
/// let typed = String::from("$N");
/// let text = WithCodes(typed.as_bytes().into());
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WithCodes(Text);

impl WithCodes {
    /// The one text of a god in which codes are read: see [`World::poof`](crate::world::live::World::poof).
    pub(in crate::world) fn of_a_god(text: &[u8]) -> WithCodes {
        WithCodes(Text::from(text))
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

/// Something that people do and that means nothing to the game, such as a smile. What has no text
/// in the file has an empty one here, and nobody reads anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Social {
    /// The number of its command.
    pub command: i32,
    /// Whoever does not see who does it reads nothing of it.
    pub hidden: bool,
    /// The lowest position in which it can be done to somebody.
    pub position: i32,
    pub alone: Shown,
    /// Nothing for what is done to nobody: a name behind it is not looked at.
    pub towards: Option<Towards>,
}

impl Numbered for Social {
    type Number = i32;

    fn number(&self) -> i32 {
        self.command
    }
}

/// What somebody reads of what they do, as it stands there, and what the room does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub actor: Text,
    pub room: WithCodes,
}

/// A social that is done to somebody.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Towards {
    pub deed: Deed,
    /// Nobody here has that name.
    pub nobody: Text,
    pub oneself: Shown,
}

/// What somebody does to somebody, as each of them reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deed {
    pub actor: WithCodes,
    pub other: WithCodes,
    pub room: WithCodes,
}

/// What `pose` shows from a level on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pose {
    pub level: i32,
    /// One for the mages, the clerics, the thieves and the fighters each.
    pub of_class: [Posed; 4],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posed {
    pub actor: WithCodes,
    pub room: WithCodes,
}

/// What is read when somebody is hit with a weapon, a skill or a spell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blow {
    /// The number of the attack.
    pub attack: i32,
    pub kills: Deed,
    pub misses: Deed,
    pub hits: Deed,
    /// Nobody hits a god.
    pub at_a_god: Deed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Deeds {
    pub socials: Table<Social>,
    /// By their levels.
    pub poses: Vec<Pose>,
    /// In the order of the file. More than one may be for the same attack.
    pub blows: Vec<Blow>,
    pub notes: Vec<Note>,
}

impl Deeds {
    /// Reads all three files, or says where one is wrong.
    pub fn load(files: &Files) -> Result<Deeds, LoadError> {
        let mut findings = Findings::default();
        Ok(Deeds {
            socials: socials(&mut Reader::open(files, SOCIALS, &mut findings)?)?,
            poses: poses(&mut Reader::open(files, POSES, &mut findings)?)?,
            blows: blows(&mut Reader::open(files, BLOWS, &mut findings)?)?,
            notes: findings.notes,
        })
    }
}

/// A line that is read with codes.
fn coded(file: &mut Reader) -> Result<WithCodes, LoadError> {
    Ok(WithCodes(plain(file)?))
}

/// A line that is read as it is.
fn plain(file: &mut Reader) -> Result<Text, LoadError> {
    Ok(file.text_line()?.unwrap_or_default())
}

pub(super) const HIDDEN: &str = "whether a social is hidden";

pub(super) fn socials(file: &mut Reader) -> Result<Table<Social>, LoadError> {
    let mut socials: Vec<Social> = Vec::new();
    loop {
        let command = file.scan("the command of a social")?;
        if command < 0 {
            break;
        }
        file.record = Some(Record::Social(command));
        let hidden: i32 = file.scan(HIDDEN)?;
        // Social 178 of the shipped file, "beg", has none.
        let position = match socials.last() {
            Some(before) if !file.scan_has_number() => {
                file.note(Oddity::PositionOfTheLast(before.position));
                before.position
            }
            _ => file.scan("the position for a social")?,
        };
        let alone = shown(file)?;
        let towards = match file.text_line()? {
            None => None,
            Some(actor) => {
                let actor = WithCodes(actor);
                let (room, other) = (coded(file)?, coded(file)?);
                Some(Towards {
                    deed: Deed { actor, other, room },
                    nobody: plain(file)?,
                    oneself: shown(file)?,
                })
            }
        };
        let hidden = hidden != 0;
        socials.push(Social {
            command,
            hidden,
            position,
            alone,
            towards,
        });
    }
    let socials = Table::of(socials);
    for (which, social) in socials.iter().enumerate() {
        if socials.place(social.command) != Some(which) {
            file.record = Some(Record::Social(social.command));
            file.note(Oddity::NeverFound);
        }
    }
    Ok(socials)
}

fn shown(file: &mut Reader) -> Result<Shown, LoadError> {
    Ok(Shown {
        actor: plain(file)?,
        room: coded(file)?,
    })
}

pub(super) fn poses(file: &mut Reader) -> Result<Vec<Pose>, LoadError> {
    let mut poses = Vec::new();
    loop {
        let level = file.scan("the level for a pose")?;
        if level < 0 {
            return Ok(poses);
        }
        file.record = Some(Record::Pose {
            which: poses.len(),
            level,
        });
        // One more place is for the end.
        if poses.len() + 1 == MOST {
            return Err(file.error(Problem::TooMany(MOST - 1)));
        }
        let mut posed = || -> Result<Posed, LoadError> {
            Ok(Posed {
                actor: coded(file)?,
                room: coded(file)?,
            })
        };
        let of_class = [posed()?, posed()?, posed()?, posed()?];
        poses.push(Pose { level, of_class });
    }
}

pub(super) fn blows(file: &mut Reader) -> Result<Vec<Blow>, LoadError> {
    let mut blows = Vec::new();
    loop {
        match file.scan_word() {
            // The server looks at no more of the word.
            Some([b'M', ..]) => {}
            Some(end) if end.len() < WORD => return Ok(blows),
            Some(_) => return Err(file.error(Problem::TextTooLong(WORD))),
            None => return Err(file.error(Problem::EndsIn("the blows"))),
        }
        let attack = file.scan("the attack of a blow")?;
        file.record = Some(Record::Blow(attack));
        if blows.len() == MOST {
            return Err(file.error(Problem::TooMany(MOST)));
        }
        let mut text = || Ok(WithCodes(file.text()?));
        let mut deed = || -> Result<Deed, LoadError> {
            Ok(Deed {
                actor: text()?,
                other: text()?,
                room: text()?,
            })
        };
        blows.push(Blow {
            attack,
            kills: deed()?,
            misses: deed()?,
            hits: deed()?,
            at_a_god: deed()?,
        });
    }
}
