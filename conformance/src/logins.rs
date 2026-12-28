//! The character of `spec/logins.spock` and their save, in the C++ server, in `game::player`, or in the
//! one and then the other.
//!
//! What they have is read from the lines in which both servers say what somebody is
//! ([`players`](crate::players)), and what their save has is read with [`Save::decode`], whichever
//! server wrote it.

use std::fs;

use game::calendar::UnixTime;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::player::{self, Entered, ToWrite};
use game::pulse::Heart;
use game::save::Installed;
use game::slot::Slot;
use game::world::code::Coded;
use game::world::flags::WearFlags;
use game::world::live::{CharacterId, ItemId, Place, Timer, World};
use game::world::number::ItemNumber;
use game::world::template;
use game::world::text::Text;
use serde_json::{Value, json};

use crate::arrivals::arrival;
use crate::disk::Folder;
use crate::effects::rust::timer_of;
use crate::places::{Lowest, blank, definitions};
use crate::playable::plain_character;
use crate::players::lines;
use crate::save::Save;
use crate::saved::Server;
use crate::server;
use crate::world::parts;

const NAME: &str = "proplogins";
const ROOM: i32 = 3001;
const NOW: i32 = 1_900_000_000;

/// `APPLY_HIT` in structs.h: every thing of the model adds to the most hit points.
const HIT: i16 = 13;
/// Without anything.
const OWN_HIT_POINTS: i32 = 5_000;

const HANDS: &str = "hands";
const FINGER: &str = "finger";
const SPELLS: &str = "spells";

/// A thing of the model, and where in [`THINGS`] it is says how much it adds: each has a digit of
/// its own to the base of 4, so that the sum says how often each is in it.
struct Thing {
    name: &'static str,
    is: Is,
}

#[derive(Clone, Copy)]
enum Is {
    Item {
        kind: i8,
        rent: i32,
    },
    /// Its number in spells.h.
    Spell(i16),
}

const THINGS: [Thing; 5] = [
    Thing {
        name: "bag",
        is: Is::Item { kind: 15, rent: 1 },
    },
    Thing {
        name: "ring",
        is: Is::Item { kind: 11, rent: 1 },
    },
    // No save keeps it.
    Thing {
        name: "coin",
        is: Is::Item { kind: 20, rent: -1 },
    },
    Thing {
        name: "bless",
        is: Is::Spell(3),
    },
    Thing {
        name: "curse",
        is: Is::Spell(17),
    },
];

/// `FITS` in the model.
const FITS: [(&str, &str); 6] = [
    ("bag", HANDS),
    ("ring", HANDS),
    ("coin", HANDS),
    ("ring", FINGER),
    ("bless", SPELLS),
    ("curse", SPELLS),
];

const BAG: &str = "bag";

fn thing(name: &str) -> (i32, Is) {
    let at = THINGS.iter().position(|thing| thing.name == name);
    let at = at.unwrap_or_else(|| panic!("no such thing: {name}"));
    (4_i32.pow(at as u32), THINGS[at].is)
}

fn spell_name(number: i16) -> &'static str {
    let is_it = |thing: &&Thing| matches!(thing.is, Is::Spell(n) if n == number);
    THINGS.iter().find(is_it).expect("one of the spells").name
}

/// `Things` in the model.
#[derive(Clone, Debug, Default, PartialEq)]
struct Things {
    /// Each thing, and the place or the thing that it is in. Those of one list are in its order.
    all: Vec<(String, String)>,
    ending: Vec<String>,
    /// How much all of them add to the most hit points.
    added: i32,
}

impl Things {
    /// From what a server says of somebody.
    fn seen(lines: &[String]) -> Things {
        let mut things = Things::default();
        let mut items: Vec<String> = Vec::new();
        let mut holder = None;
        for line in lines {
            let (field, value) = line.split_once('\t').expect("a tab after the name");
            if field.starts_with("item ") {
                holder = Some(match value.split_once(' ') {
                    None => HANDS.to_owned(),
                    Some(("worn", "1")) => FINGER.to_owned(),
                    Some(("in", index)) => items[index.parse::<usize>().unwrap()].clone(),
                    _ => panic!("nothing should be there: {value}"),
                });
            } else if field == "name"
                && let Some(holder) = holder.take()
            {
                items.push(value.to_owned());
                things.all.push((value.to_owned(), holder));
            } else if field.starts_with("affect ") {
                let mut numbers = value.split(' ').map(|n| n.parse::<i16>().unwrap());
                things.spell(numbers.next().unwrap(), numbers.next().unwrap());
            } else if field == "most hit" {
                things.added = value.parse::<i32>().unwrap() - OWN_HIT_POINTS;
            }
        }
        things
    }

    fn saved(save: &Save) -> Things {
        let mut things = Things {
            added: save.points.max_hit - OWN_HIT_POINTS,
            ..Things::default()
        };
        let name = |item: usize| String::from_utf8(save.objects[item].name.clone()).unwrap();
        for (n, item) in save.objects.iter().enumerate() {
            let holder = match (item.owner, item.position) {
                (0, -1) => HANDS.to_owned(),
                (0, 1) => FINGER.to_owned(),
                (0, slot) => panic!("nothing should be there: {slot}"),
                (owner, _) => name(usize::try_from(owner).unwrap() - 1),
            };
            things.all.push((name(n), holder));
        }
        for effect in &save.affects {
            things.spell(effect.kind, effect.duration);
        }
        things
    }

    fn spell(&mut self, number: i16, left: i16) {
        let name = spell_name(number).to_owned();
        if left == 0 {
            self.ending.push(name.clone());
        }
        self.all.push((name, SPELLS.to_owned()));
    }

    fn holder(&self, name: &str) -> Option<&str> {
        let found = self.all.iter().find(|(thing, _)| thing == name);
        found.map(|(_, holder)| holder.as_str())
    }

    /// The things around it, from the inside out.
    fn around<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        let up = |name: &&'a str| {
            self.holder(name)
                .filter(|holder| self.holder(holder).is_some())
        };
        // Things that hold each other would have no end.
        std::iter::successors(up(&name), up).take(self.all.len())
    }

    fn json(&self) -> Value {
        let all = || self.all.iter();
        let is_in_thing = |holder: &str| self.holder(holder).is_some();
        let at = all().filter(|(_, holder)| !is_in_thing(holder));
        let inside = all().filter(|(_, holder)| is_in_thing(holder));
        let within = all().flat_map(|(thing, _)| self.around(thing).map(move |c| (thing, c)));
        let before = all().enumerate().flat_map(|(n, (first, holder))| {
            let after = all().skip(n + 1).filter(move |(_, other)| other == holder);
            after.map(move |(then, _)| (first, then))
        });
        let times = |name: &str| self.added.div_euclid(thing(name).0) % 4;
        let most = 4_i32.pow(THINGS.len() as u32);
        assert!(
            (0..most).contains(&self.added),
            "{} more hit points",
            self.added
        );
        let at_least = |least| {
            let names = THINGS.iter().map(|thing| thing.name);
            names
                .filter(|name| times(name) >= least)
                .collect::<Vec<_>>()
        };
        json!({
            "at": at.collect::<Vec<_>>(),
            "inside": inside.collect::<Vec<_>>(),
            "within": within.collect::<Vec<_>>(),
            "before": before.collect::<Vec<_>>(),
            "ending": self.ending,
            "counted": at_least(1),
            "twice": at_least(2),
        })
    }
}

/// Where the character plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plays {
    Cpp,
    Rust,
    /// In the other one after each login, the C++ server first.
    Both,
    /// In the Rust one, with a mistake that spock must notice: a save has the spells in the other
    /// order.
    Turned,
}

struct Ours {
    world: World,
    heart: Heart<Timer>,
    came: Option<Entered>,
}

impl Ours {
    fn empty() -> Ours {
        Ours {
            world: World::new(definitions().clone()),
            heart: Heart::start(UnixTime(NOW.into())),
            came: None,
        }
    }

    fn came(&self) -> &Entered {
        self.came.as_ref().expect("somebody plays")
    }

    fn who(&self) -> CharacterId {
        self.came().who
    }

    fn item(&self, name: &str) -> ItemId {
        let mut items = self.world.items();
        let found = items.find(|(_, item)| item.name.as_bytes() == name.as_bytes());
        found.expect("an item of the character").0
    }

    fn place(&self, name: &str) -> Place {
        match name {
            HANDS => Place::Carried(self.who()),
            FINGER => Place::Worn(self.who(), Slot::from_number(1).unwrap()),
            container => Place::Inside(self.item(container)),
        }
    }
}

pub struct Logins {
    files: server::World,
    server: Server,
    ours: Ours,
    plays: Plays,
    /// Whether they are, or were the last time, in the Rust one.
    in_rust: bool,
    /// What they have while they are in the game.
    live: Option<Things>,
}

impl Logins {
    /// `start` begins the C++ server (`drive/save.c`) in a folder.
    pub fn new(plays: Plays, start: impl FnOnce(&server::World) -> Server) -> Logins {
        let files = server::World::new("logins");
        let server = start(&files);
        let mut new = Logins {
            files,
            server,
            ours: Ours::empty(),
            plays,
            in_rust: false,
            live: None,
        };
        new.reset();
        new
    }

    /// A character who has nothing and does not play, with a save.
    pub fn reset(&mut self) {
        let mut save = plain_character(NAME);
        save.points.max_hit = OWN_HIT_POINTS;
        fs::write(self.files.save_path(NAME), save.encode()).unwrap();
        self.ours = Ours::empty();
        // With both, the first login goes to the other one.
        self.in_rust = self.plays != Plays::Cpp;
        self.live = None;
    }

    pub fn stop(self) {
        drop(self.server);
        self.files.delete();
    }

    /// `Character` in the model.
    pub fn state(&self) -> Value {
        let file = fs::read(self.files.save_path(NAME)).unwrap();
        let saved = Save::decode(&file).expect("the save of one of the servers");
        let live = self.live.clone().unwrap_or_default();
        json!({
            "plays": self.live.is_some(),
            "live": live.json(),
            "saved": Things::saved(&saved).json(),
        })
    }

    /// A step of the model. False, and nothing has happened, if it cannot be done.
    pub fn step(&mut self, action: &str, args: &[&str]) -> bool {
        let Some(live) = &self.live else {
            return match (action, args) {
                ("enter", []) => self.enter(),
                ("edit", []) => self.edit(),
                _ => false,
            };
        };
        let is_there = |name: &str| live.holder(name).is_some();
        let has_place = |place| {
            // `World` knows this by itself, and the callers of equip_char.
            self.in_rust || place != FINGER || live.all.iter().all(|(_, at)| at != FINGER)
        };
        match (action, args) {
            ("come", &[thing, place]) => {
                let can = !is_there(thing) && FITS.contains(&(thing, place));
                can && has_place(place) && self.comes(thing, place)
            }
            ("move_to", &[thing, place]) => {
                let can = is_there(thing)
                    && FITS.contains(&(thing, place))
                    && live.holder(thing) != Some(place);
                can && has_place(place) && self.goes(thing, place)
            }
            ("put_inside", &[thing, container]) => {
                let can = is_there(thing)
                    && container == BAG
                    && is_there(container)
                    && matches!(self::thing(thing).1, Is::Item { .. })
                    && live.holder(thing) != Some(container);
                // This too.
                let is_part = || container == thing || live.around(container).any(|c| c == thing);
                can && (self.in_rust || !is_part()) && self.goes(thing, container)
            }
            ("go", &[thing]) => is_there(thing) && self.ends(thing),
            ("hour", &[thing]) => match self::thing(thing).1 {
                Is::Spell(number) if is_there(thing) => self.hour(number),
                _ => false,
            },
            ("save", []) => {
                self.saves();
                true
            }
            ("leave", []) => {
                self.leaves();
                true
            }
            // Nobody hears of it. The save is all that there is of them.
            ("killed", []) => {
                self.live = None;
                self.ours = Ours::empty();
                true
            }
            ("enter" | "edit", []) => false,
            _ => panic!("no such step: {action} {args:?}"),
        }
    }

    /// The C++ server does it, and says what they have then.
    fn asks(&mut self, request: &str) -> bool {
        let answer = self.server.ask(request).unwrap();
        self.live = Some(Things::seen(&answer[1..]));
        true
    }

    /// What they have now in the Rust one.
    fn looks(&mut self) -> bool {
        let &Entered { who, room, .. } = self.ours.came();
        self.live = Some(Things::seen(&lines(&self.ours.world, who, room)));
        true
    }

    fn read_save(&self) -> game::save::Writable {
        let file = fs::read(self.files.save_path(NAME)).unwrap();
        let reading = game::save::read(&file).expect("the save of one of the servers");
        reading.exact().expect("nothing to mend")
    }

    /// The synthetic character has left. The same side changes their password,
    /// then the driver reads back everything the model knows of the file.
    fn edit(&mut self) -> bool {
        let save = self.read_save();
        let before = save.save();
        if before.items.is_empty() && before.character.effects.0.is_empty() {
            return false;
        }
        let was = before.character.password.0.as_bytes();
        let word = if was == crate::playable::hash("spring") {
            "summer"
        } else {
            "spring"
        };
        let next = crate::playable::hash(word);
        if self.in_rust {
            let hash = game::session::Hash::of(&next).unwrap();
            let change = game::session::Change::Password(&hash);
            let changed = player::away::change(&self.ours.world, save, change).unwrap();
            let _ = self.writes(changed);
        } else {
            let answer = self.server.ask(&format!("chpwd {NAME} {word}")).unwrap();
            assert_eq!(answer, ["done"]);
        }
        assert!(self.read_save().save().character.password.0.as_bytes() == next);
        true
    }

    fn enter(&mut self) -> bool {
        self.in_rust ^= self.plays == Plays::Both;
        if !self.in_rust {
            let answer = self.server.login(NAME).unwrap();
            assert_eq!(answer[0], "read");
            self.live = Some(Things::seen(&answer[1..]));
            return true;
        }
        let save = self.read_save();
        let theirs = arrival(NAME.as_bytes());
        let entered = player::enter(&mut parts(&mut self.ours.world, &mut Lowest), theirs, save);
        self.ours.came = Some(entered);
        self.looks()
    }

    fn comes(&mut self, name: &str, place: &str) -> bool {
        let (by, is) = thing(name);
        if !self.in_rust {
            return match is {
                Is::Item { kind, rent } => {
                    self.asks(&format!("item {name} {kind} {rent} {by}"))
                        && (place == HANDS || self.goes(name, place))
                }
                Is::Spell(number) => self.asks(&format!("cast {number} 1 {by}")),
            };
        }
        let who = self.ours.who();
        match is {
            Is::Item { kind, rent } => {
                let mut item = blank(ItemNumber::NONE);
                let text = Text::from(name.as_bytes());
                item.name = text.clone();
                item.short_description = text.clone();
                item.description = Some(text);
                item.kind = Coded::from_number(kind);
                item.wear = WearFlags(1 | 2); // to take, and for a finger
                item.weight = 1.into();
                item.rent = rent.into();
                item.effects[0] = template::Effect {
                    on: HIT,
                    by: by.into(),
                };
                let place = self.ours.place(place);
                let added = self.ours.world.add_item(item, place);
                if added.is_err() {
                    return false;
                }
            }
            Is::Spell(number) => {
                let mut effects = self.ours.world.effects_mut(who).unwrap();
                effects.begin(Effect {
                    of: number,
                    left: 1,
                    change: Change {
                        on: HIT as i8,
                        by: by.into(),
                        flags: 0,
                    },
                    lasts: Lasts::Hours,
                    bonus: 0,
                    caster: None,
                });
            }
        }
        self.looks()
    }

    /// An item goes to a place or into another one, from wherever it is.
    fn goes(&mut self, name: &str, to: &str) -> bool {
        if !self.in_rust {
            return self.asks(&match to {
                HANDS => format!("carry {name}"),
                FINGER => format!("wear {name} 1"),
                container => format!("inside {name} {container}"),
            });
        }
        let place = self.ours.place(to);
        let item = self.ours.item(name);
        self.ours.world.put(item, place).is_ok() && self.looks()
    }

    fn ends(&mut self, name: &str) -> bool {
        match (thing(name).1, self.in_rust) {
            (Is::Item { .. }, false) => self.asks(&format!("gone {name}")),
            (Is::Spell(number), false) => self.asks(&format!("over {number}")),
            (Is::Item { .. }, true) => {
                let item = self.ours.item(name);
                self.ours.world.remove_item(item).unwrap();
                self.looks()
            }
            (Is::Spell(number), true) => {
                let id = self.spell(number);
                let mut effects = self.ours.world.effects_mut(self.ours.who()).unwrap();
                effects.end(id) && self.looks()
            }
        }
    }

    fn hour(&mut self, number: i16) -> bool {
        if !self.in_rust {
            return self.asks(&format!("hour {number}"));
        }
        let id = self.spell(number);
        let who = self.ours.who();
        let Ours { world, heart, .. } = &mut self.ours;
        let Some(timer) = timer_of(who, id, heart, world) else {
            return false;
        };
        world.effect_is_due(timer, false);
        self.looks()
    }

    fn spell(&self, number: i16) -> game::effects::EffectId {
        let who = self.ours.world.character(self.ours.who()).unwrap();
        let mut effects = who.causes().effects().list().iter();
        effects.find(|(_, effect)| effect.of == number).unwrap().0
    }

    fn saves(&mut self) {
        if !self.in_rust {
            let answer = self.server.save(ROOM, NOW).unwrap();
            assert_eq!(answer[0], "saved");
            self.live = Some(Things::seen(&answer[1..]));
            return;
        }
        let who = self.ours.who();
        let saved = player::save(&mut self.ours.world, who, ROOM, NOW.into()).unwrap();
        let _ = self.writes(saved.save);
        self.looks();
    }

    fn leaves(&mut self) {
        self.live = None;
        if !self.in_rust {
            assert_eq!(self.server.leave(ROOM, NOW).unwrap(), ["left"]);
            return;
        }
        let who = self.ours.who();
        let saved = player::save(&mut self.ours.world, who, ROOM, NOW.into()).unwrap();
        let installed = self.writes(saved.save);
        let _ = self.ours.world.extract_saved(who, installed).unwrap();
        self.ours.came = None;
        assert_eq!(self.ours.world.items().count(), 0);
    }

    fn writes(&mut self, save: ToWrite) -> Installed {
        let mut files = Folder(self.files.lib());
        let installed = save.install(&mut self.ours.world, &mut files).unwrap();
        if self.plays == Plays::Turned {
            let path = self.files.save_path(NAME);
            let mut save = Save::decode(&fs::read(&path).unwrap()).unwrap();
            save.affects.reverse();
            fs::write(path, save.encode()).unwrap();
        }
        installed
    }
}
