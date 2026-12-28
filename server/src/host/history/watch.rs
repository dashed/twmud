//! Only a replay can have a viewer. The launcher understands the same
//! records from the original server. A viewer who leaves stops watching
//! without interfering with the replay.

use std::cell::RefCell;
use std::io::{self, Write};
use std::rc::Rc;

use machine::recording::host::Clock;

struct Audience {
    pipe: Option<Box<dyn Write>>,
    accepted: u64,
    pulse: u64,
    clock: Clock,
}

impl Audience {
    fn display(&mut self, tag: u8, number: u64, data: &[u8]) {
        let Some(pipe) = &mut self.pipe else {
            return;
        };
        let mut report = || -> io::Result<()> {
            let count = u32::try_from(data.len()).map_err(io::Error::other)?;
            pipe.write_all(&[tag])?;
            pipe.write_all(&number.to_ne_bytes())?;
            pipe.write_all(&count.to_ne_bytes())?;
            pipe.write_all(data)
        };
        if report().is_err() {
            self.pipe = None;
        }
    }
}

#[derive(Default)]
pub(super) struct Window {
    audience: Option<Rc<RefCell<Audience>>>,
    connection: u64,
}

impl Window {
    pub(super) fn watch(pipe: impl Write + 'static) -> Self {
        let mut audience = Audience {
            pipe: Some(Box::new(pipe)),
            accepted: 0,
            pulse: 0,
            clock: Clock::default(),
        };
        audience.display(b'H', 1, &[]);
        Self {
            audience: Some(Rc::new(RefCell::new(audience))),
            connection: 0,
        }
    }

    pub(super) fn starts(&self, at: u64) {
        if let Some(view) = &self.audience {
            view.borrow_mut()
                .clock
                .micros(std::time::Duration::from_secs(at));
        }
    }

    pub(super) fn begins(&self, at: std::time::Duration) {
        if let Some(view) = &self.audience {
            let mut view = view.borrow_mut();
            let clock = view.clock.micros(at);
            view.pulse += 1;
            let number = view.pulse;
            view.display(b'T', number, &clock.to_ne_bytes());
        }
    }

    pub(super) fn opened(&self) -> Self {
        let Some(audience) = &self.audience else {
            return Self::default();
        };
        let mut view = audience.borrow_mut();
        view.accepted += 1;
        let connection = view.accepted;
        view.display(b'O', connection, &[]);
        Self {
            audience: Some(Rc::clone(audience)),
            connection,
        }
    }

    pub(super) fn sent(&self, bytes: &[u8]) {
        if let Some(view) = &self.audience {
            view.borrow_mut().display(b'W', self.connection, bytes);
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        if self.connection != 0
            && let Some(view) = &self.audience
        {
            view.borrow_mut().display(b'C', self.connection, &[]);
        }
    }
}
