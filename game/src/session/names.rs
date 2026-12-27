//! What to call somebody who connects. A name is asked for only on
//! arrival, and only if a god asked for it before then.

use std::task::Poll;

use super::Sessions;

/// Two seconds at the normal pace of the server. Nobody in the game
/// waits with the one who is connecting.
const LOOKUP_PULSES: u8 = 8;

#[derive(Default)]
pub(super) struct Names(bool);

/// The address, and at most one answer meant for this connection alone.
#[must_use]
pub struct Hostname<R> {
    address: Vec<u8>,
    reply: Option<R>,
    left: u8,
}

impl Sessions {
    /// A god switches the lookup of host names for new connections.
    #[must_use]
    pub fn slownames(&mut self) -> &'static str {
        self.names.switch()
    }

    /// The caller can ask the machine for a name without waiting for it.
    pub fn hostname<R>(
        &self,
        address: Vec<u8>,
        ask: impl FnOnce(&[u8]) -> Option<R>,
    ) -> Hostname<R> {
        self.names.start(address, ask)
    }
}

impl Names {
    fn switch(&mut self) -> &'static str {
        self.0 = !self.0;
        if self.0 {
            "Names will be looked up!\n\r"
        } else {
            "Names will not be looked up!\n\r"
        }
    }

    fn start<R>(&self, address: Vec<u8>, ask: impl FnOnce(&[u8]) -> Option<R>) -> Hostname<R> {
        let reply = self.0.then(|| ask(&address)).flatten();
        Hostname {
            address,
            reply,
            left: LOOKUP_PULSES,
        }
    }
}

impl<R> Hostname<R> {
    /// Once per pulse until the name is known or the address has to do.
    ///
    /// # Errors
    ///
    /// Still waiting. Only this connection can take the answer.
    pub fn take(mut self, poll: impl FnOnce(&R) -> Poll<Option<Vec<u8>>>) -> Result<Vec<u8>, Self> {
        let Some(reply) = &self.reply else {
            return Ok(self.address);
        };
        match poll(reply) {
            Poll::Ready(Some(name)) if !name.is_empty() => Ok(name),
            Poll::Pending if self.left > 0 => {
                self.left -= 1;
                Err(self)
            }
            _ => Ok(self.address),
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No request unless a god asked. A later change applies to the next
    /// arrival. An answer can come at any pulse, fail or never come at all.
    #[kani::proof]
    #[kani::unwind(11)]
    fn a_name_or_its_own_address() {
        let mut names = Names::default();
        let number: u8 = kani::any();
        let name: u8 = kani::any_where(|name| *name != number);
        let numeric = |names: &Names| {
            let from = names.start(vec![number], |_| -> Option<()> { unreachable!() });
            assert!(
                from.take(|_| unreachable!())
                    .is_ok_and(|host| host == [number])
            );
        };
        numeric(&names);
        let _ = names.switch();
        let asked: bool = kani::any();
        let mut from = names.start(vec![number], |address| {
            assert_eq!(address, [number]);
            asked.then_some(number)
        });
        let _ = names.switch();
        numeric(&names);
        let when: u8 = kani::any();
        let answer: u8 = kani::any_where(|kind| *kind <= 2);
        let mut pulse = 0;
        let host = loop {
            let result = from.take(|own| {
                assert_eq!(*own, number);
                match (pulse < when, answer) {
                    (true, _) => Poll::Pending,
                    (_, 0) => Poll::Ready(None),
                    (_, 1) => Poll::Ready(Some(Vec::new())),
                    _ => Poll::Ready(Some(vec![name])),
                }
            });
            match result {
                Ok(host) => break host,
                Err(next) => {
                    assert!(asked && pulse < when && pulse < 8);
                    from = next;
                    pulse += 1;
                }
            }
        };
        assert_eq!(pulse, if asked { when.min(8) } else { 0 });
        let named = asked && answer == 2 && when <= 8;
        assert_eq!(host, [if named { name } else { number }]);
        kani::cover!(named && pulse == 8, "answer on the last pulse");
        kani::cover!(asked && when > 8, "no answer in time");
        kani::cover!(asked && answer == 0 && when == 0, "lookup failed");
        kani::cover!(asked && answer == 1 && when == 3, "empty name");
        kani::cover!(!asked, "no worker available");
    }
}
