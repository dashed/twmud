//! What the server is told as it starts: `main` in main.c.

use std::ffi::{OsStr, OsString};
use std::net::Ipv4Addr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use game::world::live::World;
use game::world::template::{Definitions, Specials};

pub const USAGE: &str = "\
Usage: server [-a] [-l] [-n] [-p] [-s] [-w] [-x] [-b ADDRESS] [-d FOLDER] PORT
       server --missing

  -a  new characters need nobody to let them in
  -l  turn away mortals during weekday working hours
  -n  no passwords, on an address of this machine only
  -p  count saved items before the first zone resets
  -s  leave compiled procedures unassigned
  -w  only gods may come in
  -x  start on a night of chaos
  --missing  lists what the C++ server does and this one does not yet";

/// What the server is told as it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options<P = u16> {
    /// Where it listens.
    pub address: Ipv4Addr,
    pub port: P,
    /// The folder with the world, where it also writes.
    pub lib: PathBuf,
    /// Whether a god has to let in whoever makes a character.
    pub asks_gods: bool,
    pub passwords: bool,
    /// Whether the weekday schedule applies at login.
    pub lawful: bool,
    /// Whether items in saves count before anybody plays.
    pub count_saves: bool,
    /// Whether rooms, monsters and items get their compiled procedures.
    pub specials: Specials,
    /// Start with the same setting as when a god starts a night of chaos.
    pub chaos: bool,
    /// Only gods come in: `wizlock`.
    pub locked: bool,
}

impl Options {
    /// From here on the world can be rebuilt but needs no second port.
    pub fn once_listening(self) -> Options<()> {
        let Options {
            address,
            port: _,
            lib,
            asks_gods,
            passwords,
            lawful,
            count_saves,
            specials,
            chaos,
            locked,
        } = self;
        Options {
            address,
            port: (),
            lib,
            asks_gods,
            passwords,
            lawful,
            count_saves,
            specials,
            chaos,
            locked,
        }
    }

    /// The words behind the name of the program, or why they are none that it knows.
    pub fn read(words: impl IntoIterator<Item = OsString>) -> Result<Options, String> {
        Self::read_with(words, |_| {})
    }

    /// The switches are announced as they come, even before the game opens.
    pub fn read_with(
        words: impl IntoIterator<Item = OsString>,
        mut announce: impl FnMut(&'static str),
    ) -> Result<Options, String> {
        let mut port = None;
        let mut options = Self::initial(0);
        let mut words = words.into_iter();
        while let Some(word) = words.next() {
            let mut value = |attached: &[u8]| {
                if attached.is_empty() {
                    words
                        .next()
                        .ok_or("Something has to follow the last option.")
                } else {
                    Ok(OsStr::from_bytes(attached).to_owned())
                }
            };
            match word.as_bytes() {
                _ if options.game_option(&word, &mut announce) => {}
                [b'-', b'd', folder @ ..] => options.lib = value(folder)?.into(),
                [b'-', b'b', address @ ..] => {
                    let word = value(address)?.into_string().ok();
                    let is = word.and_then(|word| word.parse().ok());
                    options.address = is.ok_or("An IPv4 address has to follow -b.")?;
                }
                _ if port.is_none() => {
                    let is = word
                        .to_str()
                        .and_then(|s| s.parse().ok())
                        .filter(|port: &u16| *port > 1024);
                    port = Some(is.ok_or("The port has to be a number above 1024.")?);
                }
                _ => return Err(format!("What is {}?", word.display())),
            }
        }
        if !options.passwords && !options.address.is_loopback() {
            return Err("Option -n is only for a server on a 127.x.x.x address.".into());
        }
        options.port = port.ok_or("On which port?")?;
        Ok(options)
    }
}

/// A replay owns a copy of the world and no listening port. Archived
/// options cannot supply a directory, address or endpoint.
impl Options<()> {
    pub fn replay(lib: PathBuf, flags: &[impl AsRef<std::ffi::OsStr>]) -> Result<Self, String> {
        let mut options = Self::initial(());
        options.lib = lib;
        for flag in flags {
            if !options.game_option(flag.as_ref(), |_| {}) {
                return Err("unsupported recorded game option".into());
            }
        }
        Ok(options)
    }
}

impl<P> Options<P> {
    fn initial(port: P) -> Self {
        Options {
            address: Ipv4Addr::LOCALHOST,
            port,
            lib: PathBuf::from("lib"),
            asks_gods: true,
            passwords: true,
            lawful: false,
            count_saves: false,
            specials: Specials::Assigned,
            chaos: false,
            locked: false,
        }
    }

    fn game_option(&mut self, word: &OsStr, announce: impl FnOnce(&'static str)) -> bool {
        let line = match word.to_str() {
            Some("-a") => {
                self.asks_gods = false;
                "Player authorization turned off."
            }
            Some("-l") => {
                self.lawful = true;
                "Lawful mode selected."
            }
            Some("-n") => {
                self.passwords = false;
                return true;
            }
            Some("-p") => {
                self.count_saves = true;
                "Loading pfiles and generating logs.\n"
            }
            Some("-s") => {
                self.specials = Specials::Suppressed;
                "Suppressing assignment of special routines."
            }
            Some("-w") => {
                self.locked = true;
                "WizLock engaged"
            }
            Some("-x") => {
                self.chaos = true;
                "CHAOS engaged"
            }
            _ => return false,
        };
        announce(line);
        true
    }

    /// The initial setting applies only when the world is made. A god
    /// can end or begin a night of chaos during play.
    pub fn world(&self, definitions: Definitions) -> World {
        let mut world = World::new(definitions);
        world.set_chaos(self.chaos);
        world
    }
}
