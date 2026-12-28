//! One file of texts, read while the game goes on. A broken table never displaces a good one.

use super::reader::{Findings, Reader};
use super::{Deeds, Files, LoadError, Page, Problem, Record, Writings, deed, writing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFile {
    Actions,
    Poses,
    Messages,
    Topics,
    Page(Page),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reloaded {
    Whole,
    /// As much of a page as there is room for.
    Short,
}

impl Reloaded {
    pub fn warning(self, name: &str) -> Option<String> {
        (self == Self::Short).then(|| format!("file_to_string: \"{name}\" to big"))
    }
}

impl TextFile {
    /// The name below the folder of the world. Nothing typed is a file name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Actions => deed::SOCIALS,
            Self::Poses => deed::POSES,
            Self::Messages => deed::BLOWS,
            Self::Topics => writing::TOPICS,
            Self::Page(page) => page.file(),
        }
    }

    /// Put one file in place, with its notes. The notes of other files stay.
    pub fn replace(
        self,
        files: &Files,
        writings: &mut Writings,
        deeds: &mut Deeds,
    ) -> Result<Reloaded, LoadError> {
        let name = self.name();
        let mut found = Findings::default();
        let mut length = Reloaded::Whole;
        let notes = match self {
            Self::Actions => {
                deeds.socials = deed::socials(&mut Reader::open(files, name, &mut found)?)?;
                &mut deeds.notes
            }
            Self::Poses => {
                deeds.poses = deed::poses(&mut Reader::open(files, name, &mut found)?)?;
                &mut deeds.notes
            }
            Self::Messages => {
                deeds.blows = deed::blows(&mut Reader::open(files, name, &mut found)?)?;
                &mut deeds.notes
            }
            Self::Topics => {
                writings.topics = writing::topics(
                    &mut Reader::open(files, name, &mut found)?,
                    writing::At::Reload,
                )?;
                &mut writings.notes
            }
            Self::Page(page) => {
                length = page.reread(writings, files.get(name).unwrap_or_default());
                &mut writings.notes
            }
        };
        notes.retain(|note| note.place.file != name);
        notes.extend(found.notes);
        Ok(length)
    }

    /// Where the old readers say that a file is damaged: act.social.c and fight.c.
    pub fn why(self, error: &LoadError) -> String {
        if error.problem == Problem::NoFile {
            return "it cannot be opened".into();
        }
        let number = match error.place.record {
            Some(Record::Social(n) | Record::Blow(n) | Record::Pose { level: n, .. }) => n,
            _ => 0,
        };
        let (part, fault) = match self {
            Self::Actions => {
                let fault = match error.problem {
                    Problem::NoNumber(deed::HIDDEN) => "nothing says whether a social is hidden",
                    Problem::NoNumber(_) => "there is no number for a social",
                    _ => "it ends inside of a text",
                };
                ("social", fault)
            }
            Self::Poses => {
                let fault = match error.problem {
                    Problem::NoNumber(_) => "there is no level for a pose",
                    Problem::TooMany(_) => "it has too many poses",
                    _ => "it ends inside of a text",
                };
                ("the pose for level", fault)
            }
            Self::Messages => {
                let fault = match error.problem {
                    Problem::NoNumber(_) => "there is no number for an attack",
                    Problem::TooMany(_) => "it has too many messages",
                    Problem::EndsIn("the blows") => {
                        "it ends without a word behind the last message"
                    }
                    _ => "it ends inside of a message",
                };
                ("attack", fault)
            }
            Self::Topics | Self::Page(_) => return error.to_string(),
        };
        format!("{fault}, at or behind {part} {number}")
    }
}
