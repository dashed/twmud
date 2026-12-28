//! A single Rust game owns every branch. Forward an operator's request
//! only between two other requests, and let the supervisor keep watching
//! the child and its stop signals throughout a reconstruction.

use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Instant;

use machine::recording::launch::History;
use machine::recording::operator::{Released, Remote, Reply, Request};

use super::{PATIENCE, POLL, tell};
use crate::error::{Context, Result};

pub(super) enum Progress {
    Waiting,
    Idle,
    Changed,
}

enum Waiting {
    Copy,
    Client(UnixStream, bool),
}

#[derive(PartialEq, Eq)]
enum Keeping {
    Yes,
    UnderPressure,
    Finished,
}

pub(super) struct Single {
    keeping: Keeping,
    remote: Option<Remote>,
    pending: Option<Waiting>,
}

impl Single {
    pub(super) fn attach(command: &mut Command, history: &History) -> Result<Self> {
        let (remote, other) = Remote::pair().context("preparing time travel")?;
        command.stdin(Stdio::from(OwnedFd::from(other)));
        command.env("TW_TIMELINE", history.instruction());
        // The first request belongs to this launch. An early timeline
        // query cannot bump it to the next copy interval.
        let mut single = Self {
            keeping: Keeping::Yes,
            remote: Some(remote),
            pending: None,
        };
        single
            .ask(Request::Keep)
            .context("asking for the first moment")?;
        single.pending = Some(Waiting::Copy);
        Ok(single)
    }

    pub(super) fn poll(&mut self) -> Progress {
        if self.pending.is_none() {
            return Progress::Idle;
        }
        let Some(result) = self.received() else {
            return Progress::Waiting;
        };
        match self.pending.take() {
            Some(Waiting::Client(client, list)) => {
                let changed = !list && result.is_ok();
                tell(client, list, result);
                if changed {
                    return Progress::Changed;
                }
            }
            Some(Waiting::Copy) => {
                if let Err(why) = result {
                    status!("no copy for rewinding: {why}");
                }
            }
            None => {}
        }
        Progress::Idle
    }

    pub(super) fn request(&mut self, client: UnixStream, what: Request) {
        let list = what == Request::List;
        match self.ask(what) {
            Ok(()) => self.pending = Some(Waiting::Client(client, list)),
            Err(why) => tell(client, list, Err(why.to_string())),
        }
    }

    pub(super) fn room_again(&mut self) {
        if self.keeping == Keeping::UnderPressure {
            self.keeping = Keeping::Yes;
        }
    }

    pub(super) fn copy(&mut self) -> bool {
        if self.keeping != Keeping::Yes {
            return false;
        }
        if self.remote.is_none() || self.pending.is_some() || self.ask(Request::Keep).is_err() {
            return false;
        }
        self.pending = Some(Waiting::Copy);
        true
    }

    /// The memory ceiling needs a confirmed answer before postponing a
    /// stop. Wait no longer than for the original supervisor's freeze.
    pub(super) fn shed(&mut self) -> bool {
        let start = Instant::now();
        while matches!(self.poll(), Progress::Waiting) {
            if start.elapsed() >= PATIENCE {
                return false;
            }
            thread::sleep(POLL);
        }
        if self.ask(Request::Shed).is_err() {
            return false;
        }
        loop {
            if let Some(result) = self.received() {
                match result.ok().and_then(|text| Released::read(&text)) {
                    Some(Released::Moment) => self.keeping = Keeping::UnderPressure,
                    Some(Released::History(bytes)) => {
                        self.keeping = Keeping::Finished;
                        status!("rewinding stopped, released {bytes} bytes of temporary history");
                    }
                    None => return false,
                }
                return true;
            }
            if start.elapsed() >= PATIENCE {
                self.remote = None;
                return false;
            }
            thread::sleep(POLL);
        }
    }

    fn ask(&mut self, what: Request) -> io::Result<()> {
        let peer = self.remote.as_mut().ok_or(io::ErrorKind::NotConnected)?;
        peer.ask(what).inspect_err(|why| {
            status!("the server does not listen for time travel: {why}");
            self.remote = None;
        })
    }

    fn received(&mut self) -> Option<Reply> {
        match self.remote.as_mut()?.reply() {
            Ok(reply) => reply,
            Err(why) => {
                self.remote = None;
                Some(Err(format!("no confirmation from the game: {why}")))
            }
        }
    }
}
