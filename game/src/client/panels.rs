//! The parts of the game that a GMCP client displays itself. Values
//! travel in the same order as in gmcp.c, in compact UTF-8 JSON.

mod appearance;

#[cfg(kani)]
mod proofs;

use std::fmt::Write;

use super::Client;
use crate::calendar::{Sunlight, UnixTime};
use crate::map::Survey;
use crate::session::gmcp::{Panel, Terminal, frame};
use crate::telling::Connections;
use crate::world::live::CharacterId;
use crate::world::number::RoomNumber;
use crate::{map, recovery};

const ROOM: usize = 160;
const ZONE: usize = 80;
const DOOR: usize = 40;
const PLAYER: usize = 40;

/// The game's bytes are Latin-1. A byte is at most six bytes when quoted.
fn letter(out: &mut String, byte: u8) {
    match byte {
        b'"' | b'\\' => {
            out.push('\\');
            out.push(char::from(byte));
        }
        0..=31 | 127 => {
            const DIGIT: &[u8] = b"0123456789abcdef";
            out.push_str("\\u00");
            out.push(char::from(DIGIT[usize::from(byte >> 4)]));
            out.push(char::from(DIGIT[usize::from(byte & 15)]));
        }
        _ => out.push(char::from(byte)),
    }
}

fn quoted(out: &mut String, bytes: &[u8], most: usize) {
    out.push('"');
    for &byte in bytes.iter().take(most).take_while(|&&byte| byte != 0) {
        letter(out, byte);
    }
    out.push('"');
}

/// A map also has a name, possibly a zone, and some exits.
fn starts(at: Option<RoomNumber>) -> String {
    match at {
        Some(number) => format!("{{\"num\":{}", number.0),
        None => "{\"num\":null".into(),
    }
}

fn only(at: Option<RoomNumber>) -> String {
    let mut out = starts(at);
    out.push('}');
    out
}

/// The JSON of `Room.Info`, including a room that somebody cannot see.
pub fn room(view: &impl Survey, who: CharacterId) -> String {
    let world = view.world();
    let here = world.room_of(who).and_then(|at| world.room(at));
    let Some((here, shown)) = here.zip(map::shown(view, who)) else {
        return only(None);
    };
    let mut out = starts(shown.place.map(|place| place.number));
    out.push_str(",\"name\":");
    quoted(&mut out, here.name.as_bytes(), ROOM);
    if let Some(zone) = world.zones().get(usize::from(here.zone.0)) {
        let _ = write!(out, ",\"zone\":{{\"num\":{},\"name\":", here.zone.0);
        quoted(&mut out, zone.name.as_bytes(), ZONE);
        out.push('}');
    }
    if let Some(place) = shown.place
        && let Some(sector) = place.sector
    {
        let _ = write!(
            out,
            ",\"terrain\":{{\"type\":\"{}\",\"outdoors\":{}}}",
            sector.terrain(),
            place.outdoors.is_some()
        );
        if let Some(report) = place.outdoors {
            let light = match report.sunlight {
                Sunlight::Dark => "night",
                Sunlight::Rise => "dawn",
                Sunlight::Light => "day",
                Sunlight::Set => "dusk",
            };
            let weather = report.condition().name;
            let _ = write!(
                out,
                ",\"sky\":{{\"light\":\"{light}\",\"weather\":\"{weather}\"}}"
            );
        }
    }
    out.push_str(",\"exits\":{");
    for (n, (way, exit)) in shown.exits.into_iter().enumerate() {
        if n != 0 {
            out.push(',');
        }
        let _ = write!(out, "\"{}\":{{", &way.name()[..1]);
        if let Some(to) = exit.to {
            let _ = write!(out, "\"to\":{}", to.0);
        }
        if let Some(door) = exit.door {
            if exit.to.is_some() {
                out.push(',');
            }
            out.push_str("\"door\":");
            quoted(&mut out, &door, DOOR);
            if exit.closed {
                out.push_str(",\"closed\":true");
            }
        }
        out.push('}');
    }
    out.push_str("}}");
    out
}

pub struct Message {
    kind: Panel,
    bytes: Vec<u8>,
}

fn location(view: &impl Survey, who: CharacterId) -> Option<Message> {
    Some(Message {
        kind: Panel::Room,
        bytes: frame("Room.Info", &room(view, who))?,
    })
}

/// The real name, but the acting body in the rest of the display.
pub fn message(
    kind: Panel,
    view: &(impl Survey + Connections),
    who: CharacterId,
    now: UnixTime,
) -> Option<Message> {
    let world = view.world();
    let bytes = match kind {
        Panel::Name => {
            let name = world.character(world.who_is(who))?.name();
            let mut out = String::from("{\"name\":");
            quoted(&mut out, name, PLAYER);
            out.push('}');
            frame("Char.Name", &out)?
        }
        Panel::Room => return location(view, who),
        Panel::Appearance => frame("Char.Appearance", &appearance::describe(view, who)?)?,
        Panel::Vitals => {
            let is = world.character(who)?;
            let most = recovery::limits(world, who, now)?;
            let out = format!(
                concat!(
                    "{{\"hp\":{},\"maxhp\":{},\"mana\":{},",
                    "\"maxmana\":{},\"move\":{},\"maxmove\":{}}}"
                ),
                is.life().hit_points(),
                most.hit_points,
                is.energy().mana(),
                most.mana,
                is.energy().movement(),
                most.movement,
            );
            frame("Char.Vitals", &out)?
        }
    };
    Some(Message { kind, bytes })
}

/// Captured where the death happens, before the character leaves.
pub struct Death {
    here: Message,
    notice: Vec<u8>,
}

pub fn death(view: &impl Survey, who: CharacterId) -> Option<Death> {
    let world = view.world();
    if !world.character(who)?.is_player() {
        return None;
    }
    world.room(world.room_of(who)?)?;
    let at = map::number(view, who);
    Some(Death {
        here: location(view, who)?,
        notice: frame("Char.Died", &only(at))?,
    })
}

impl Client {
    /// The map is sent only if it can be updated now. The notice of
    /// death itself goes behind any part of a message still being read.
    pub fn died(&mut self, terminal: &mut Terminal, death: Death) {
        if self.has_ended() || !terminal.enabled() {
            return;
        }
        self.update(terminal, death.here);
        self.queue(&death.notice);
    }

    /// A busy connection remembers only what has already been queued.
    pub fn update(&mut self, terminal: &mut Terminal, message: Message) {
        if !self.is_behind() && !self.has_ended() && terminal.changed(message.kind, &message.bytes)
        {
            self.queue(&message.bytes);
        }
    }
}
