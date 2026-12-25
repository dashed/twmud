//! What a server knows of each connection, character and item, one line for each. The server in Rust
//! says it here, in the words in which `interpose/knows.cc` says it of the C++ server.
//!
//! Two servers that know different things have gone apart, also if nobody has read of it yet.

use std::collections::BTreeMap;
use std::fmt::Write;

use game::session::At;
use game::world::live::{CharacterId, ItemId, Kind, Place, RoomId, World};
use server::host::Host;
use server::server::Server;

/// A line for each that is there, under a key that stays the same as long as it is: `c` for a
/// character, `i` for an item and `s` for a session, with a number that means nothing to the other
/// server. In a line about somebody else `<c3>` is whoever has the key `c3`.
pub type Known = BTreeMap<String, String>;

/// What is not there any more has no line now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub key: String,
    pub now: Option<String>,
}

impl Change {
    /// `known KEY<TAB>LINE`, or `known KEY`.
    pub fn read(line: &str) -> Option<Change> {
        let known = line.strip_prefix("known ")?.trim_end_matches('\n');
        let (key, now) = match known.split_once('\t') {
            Some((key, now)) => (key, Some(now.to_owned())),
            None => (known, None),
        };
        let key = key.to_owned();
        Some(Change { key, now })
    }

    pub fn write(&self) -> String {
        match &self.now {
            Some(now) => format!("known {}\t{now}\n", self.key),
            None => format!("known {}\n", self.key),
        }
    }
}

pub fn changes(before: &Known, now: &Known) -> Vec<Change> {
    let gone = before.keys().filter(|key| !now.contains_key(*key));
    let gone = gone.map(|key| (key, None));
    let new = now
        .iter()
        .filter(|(key, line)| before.get(*key) != Some(line));
    let new = new.map(|(key, line)| (key, Some(line.clone())));
    let all = gone.chain(new);
    all.map(|(key, now)| Change {
        key: key.clone(),
        now,
    })
    .collect()
}

/// Puts the changes into what was known. What went and what came, each other called by their name and
/// not by a key: these lines are the same for servers that know the same.
pub fn change(known: &mut Known, changes: &[Change]) -> Vec<String> {
    let mut lines = Vec::new();
    for gone in changes.iter().filter(|change| change.now.is_none()) {
        let line = known.get(&gone.key).map(|line| with_names(known, line));
        lines.extend(line.map(|line| format!("no more: {line}")));
    }
    for Change { key, now } in changes {
        match now {
            Some(now) => known.insert(key.clone(), now.clone()),
            None => known.remove(key),
        };
    }
    let now = changes.iter().filter_map(|change| change.now.as_ref());
    lines.extend(now.map(|line| format!("now: {}", with_names(known, line))));
    lines.sort();
    lines
}

/// `<c3>` is whoever has this key.
fn with_names(known: &Known, line: &str) -> String {
    let mut parts = line.split('<');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (key, rest) = part.split_once('>').expect("a key ends");
        let is = known.get(key).and_then(|line| line.split(' ').next());
        text += is.unwrap_or("somebody gone");
        text += rest;
    }
    text
}

/// `number` says the how manieth connection it is.
pub fn of<H: Host>(server: &Server<H>, number: impl Fn(&H::Line) -> usize) -> Known {
    let world = server.world();
    let mut known = Known::new();
    for (who, _) in world.characters() {
        known.insert(character_key(who), character(world, who));
    }
    for (item, is) in world.items() {
        let place = world.place(item).map_or("nowhere".to_owned(), |place| {
            let text = self::place(world, place);
            match world.items_in(place).filter(|one| *one == item).count() {
                1 => text,
                0 => text + " but not in the list",
                _ => text.clone() + " and " + &text + " by the list",
            }
        });
        known.insert(item_key(item), format!("i{} {place}", is.number().0));
    }
    for (line, at, body) in server.connections() {
        let what = match (at, body) {
            (At::Playing, Some(body)) => {
                format!("Playing {}", String::from_utf8_lossy(body.as_bytes()))
            }
            (At::Menu, _) => "Menu".to_owned(),
            _ => "neither at the menu nor in the game".to_owned(),
        };
        known.insert(format!("s{}", number(line)), what);
    }
    known
}

fn character_key(who: CharacterId) -> String {
    format!("c{}", who.birth().number())
}

fn item_key(item: ItemId) -> String {
    format!("i{}", item.birth().number())
}

fn place(world: &World, place: Place) -> String {
    match place {
        Place::Room(room) => format!("in room {}", room_number(world, Some(room))),
        Place::Carried(who) => format!("carried by <{}>", character_key(who)),
        Place::Worn(who, slot) => format!("worn by <{}> at {}", character_key(who), slot.number()),
        Place::Inside(item) => format!("inside <{}>", item_key(item)),
    }
}

fn room_number(world: &World, room: Option<RoomId>) -> i64 {
    let room = room.and_then(|room| world.room(room));
    room.map_or(-1, |room| room.number().0)
}

fn character(world: &World, who: CharacterId) -> String {
    let is = world.character(who).expect("they are there");
    let mut line = match is.kind() {
        Kind::Player => String::from_utf8_lossy(is.name()).to_lowercase(),
        Kind::Monster(number) => format!("m{}", number.0),
    };
    let other = |who: Option<CharacterId>| {
        who.map_or("nobody".to_owned(), |who| {
            format!("<{}>", character_key(who))
        })
    };
    let (life, energy) = (is.life(), is.energy());
    let effects = is.causes().effects().list().iter();
    let mut effects: Vec<String> = effects
        .map(|(_, effect)| {
            let change = effect.change;
            format!(" {}:{}:{}:{}", effect.of, effect.left, change.by, change.on)
        })
        .collect();
    effects.sort();
    write!(
        line,
        " in room {}, position {}, {} hit points, {} mana, {} movement, {} gold, follows {}, \
         fights {}, effects{}",
        room_number(world, world.room_of(who)),
        life.position().number(),
        life.hit_points(),
        energy.mana(),
        energy.movement(),
        world.money(who).map_or(0, |money| money.in_hand()),
        other(world.leader(who)),
        other(world.opponent(who)),
        effects.concat(),
    )
    .unwrap();
    line
}
