//! What the server is told as it starts: `main` in main.c.

use std::ffi::{OsStr, OsString};
use std::net::Ipv4Addr;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

use game::world::live::World;
use game::world::template::{Definitions, Specials};

pub const USAGE: &str = "\
Usage: server [-a] [-n] [-s] [-w] [-x] [-b ADDRESS] [-d FOLDER] PORT
       server --missing

  -a  new characters need nobody to let them in
  -n  no passwords, on an address of this machine only
  -s  leave compiled procedures unassigned
  -w  only gods may come in
  -x  start on a night of chaos
  --missing  lists what the C++ server does and this one does not yet";

/// What the server is told as it starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Where it listens.
    pub address: Ipv4Addr,
    pub port: u16,
    /// The folder with the world, where it also writes.
    pub lib: PathBuf,
    /// Whether a god has to let in whoever makes a character.
    pub asks_gods: bool,
    pub passwords: bool,
    /// Whether rooms, monsters and items get their compiled procedures.
    pub specials: Specials,
    /// Start with the same setting as when a god starts a night of chaos.
    pub chaos: bool,
    /// Only gods come in: `wizlock`.
    pub locked: bool,
}

impl Options {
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
        let mut options = Options {
            address: Ipv4Addr::LOCALHOST,
            port: 0,
            lib: PathBuf::from("lib"),
            asks_gods: true,
            passwords: true,
            specials: Specials::Assigned,
            chaos: false,
            locked: false,
        };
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
                b"-a" => {
                    options.asks_gods = false;
                    announce("Player authorization turned off.");
                }
                b"-n" => options.passwords = false,
                b"-s" => {
                    options.specials = Specials::Suppressed;
                    announce("Suppressing assignment of special routines.");
                }
                b"-w" => {
                    options.locked = true;
                    announce("WizLock engaged");
                }
                b"-x" => {
                    options.chaos = true;
                    announce("CHAOS engaged");
                }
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

    /// The initial setting applies only when the world is made. A god
    /// can end or begin a night of chaos during play.
    pub fn world(&self, definitions: Definitions) -> World {
        let mut world = World::new(definitions);
        world.set_chaos(self.chaos);
        world
    }
}
