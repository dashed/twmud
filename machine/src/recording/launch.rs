//! Instructions between the launcher and its selected executable. The
//! archived Rust server needs only the recorded flags and these paths.
//! In particular there is no argument for a listening address or port.

use std::ffi::OsString;
use std::num::NonZeroU64;
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum Task {
    Play,
    Record(PathBuf),
    PlayBack(Replay),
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
        if get("TW_TIMELINE").is_some() || get("TW_REPLAYED").is_some() {
            return Err("this server cannot use the original time travel library".into());
        }
        match (session, lib, record) {
            (None, None, record) if before.is_none() && watching.is_none() => {
                Ok(record.map_or(Self::Play, |path| Self::Record(path.into())))
            }
            (Some(session), Some(lib), None) => {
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
