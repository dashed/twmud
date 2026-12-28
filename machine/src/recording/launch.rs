//! Instructions between the launcher and its selected executable. The
//! archived Rust server needs only the recorded flags and these paths.
//! In particular there is no argument for a listening address or port.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    Live(Mode),
    PlayBack(Replay),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Mode {
    Ordinary,
    Record(PathBuf),
    Timeline(History),
}

/// A saved recording owns the complete prefix. Without an explicit
/// recording request the input history stays in the server's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum History {
    Memory(std::num::NonZeroUsize),
    Archive(PathBuf),
}

impl History {
    pub fn instruction(&self) -> OsString {
        match self {
            Self::Memory(bytes) => format!("host1:{bytes}").into(),
            Self::Archive(_) => "host1".into(),
        }
    }

    fn from_instruction(word: &std::ffi::OsStr, file: Option<OsString>) -> Result<Self, String> {
        match (word.to_str(), file) {
            (Some("host1"), Some(file)) if !file.is_empty() => Ok(Self::Archive(file.into())),
            (Some(word), None) => word
                .strip_prefix("host1:")
                .and_then(|n| n.parse().ok())
                .map(Self::Memory)
                .ok_or_else(|| "invalid memory allowance for time travel".into()),
            _ => Err("incompatible recording and time travel instructions".into()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub session: PathBuf,
    pub lib: PathBuf,
    pub before: Option<NonZeroU64>,
    pub showing: bool,
}

impl Replay {
    pub fn variables(&self) -> [(&'static str, Option<OsString>); 7] {
        [
            ("TW_REPLAY", Some(self.session.as_os_str().to_owned())),
            ("TW_REPLAY_FILES", Some(self.lib.as_os_str().to_owned())),
            (
                "TW_STOP_AT",
                self.before.map(|pulse| pulse.to_string().into()),
            ),
            ("TW_WATCH", self.showing.then(|| "0".into())),
            ("TW_REPLAYED", None),
            ("TW_TIMELINE", None),
            ("TW_RECORD", None),
        ]
    }
}

impl Task {
    pub fn read(mut get: impl FnMut(&str) -> Option<OsString>) -> Result<Self, String> {
        let session = get("TW_REPLAY");
        let lib = get("TW_REPLAY_FILES");
        let record = get("TW_RECORD");
        let before = get("TW_STOP_AT");
        let watching = get("TW_WATCH");
        let timeline = get("TW_TIMELINE");
        if get("TW_REPLAYED").is_some() {
            return Err("this server cannot use the original time travel library".into());
        }
        match (session, lib, record, timeline) {
            (None, None, record, timeline) if before.is_none() && watching.is_none() => {
                let mode = match timeline {
                    Some(word) => Mode::Timeline(History::from_instruction(&word, record)?),
                    None => record.map_or(Mode::Ordinary, |path| Mode::Record(path.into())),
                };
                Ok(Self::Live(mode))
            }
            (Some(session), Some(lib), None, None) => {
                let before = before
                    .map(|word| {
                        word.to_str()
                            .and_then(|s| s.parse().ok())
                            .ok_or("invalid replay pulse")
                    })
                    .transpose()?;
                if watching.as_ref().is_some_and(|fd| fd != "0") {
                    return Err("unknown viewer for the replay".into());
                }
                Ok(Self::PlayBack(Replay {
                    session: session.into(),
                    lib: lib.into(),
                    before,
                    showing: watching.is_some(),
                }))
            }
            _ => Err("incomplete or conflicting recording options".into()),
        }
    }
}
