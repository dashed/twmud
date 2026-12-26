//! Lets `spock test` have everybody and everything move: the driver for the tests in
//! spec/places.spock, spec/company.spock and spec/riding.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `PLACES` names
//! (`drive/places.c`), and with `--rust` the `World` of `game`. Whether a step can be done at all, as
//! nothing can be taken from where it is not, it sees from where everything is. Whether it makes
//! sense, `World` has to say: whether something would be in itself, or two things in one
//! slot, or whether somebody would follow themselves. The C++ functions leave that to their
//! callers, whose place this program takes.
//!
//! `--weighs-on`, `--at-the-end` and `--one-by-one` are the Rust one with a mistake that spock must
//! notice.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use conformance::places::{Item, Lowest, Ours, Place, Seen, Server, Step, WORN, makes_sense};
use game::channels::log::LogLine;
use game::movement::together;
use game::random::{Chances, Random};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::live::{CharacterId, RoomId, World};
use rules::position::Position;
use serde_json::{Value, json};

enum Table {
    Cpp(Server),
    Rust(Box<Ours>, Mistake),
}

#[derive(Clone, Copy, PartialEq)]
enum Mistake {
    None,
    WeighsOn,
    AtTheEnd,
    /// Whoever goes with others goes as if they were alone.
    OneByOne,
}

/// What the names of the model are here.
#[derive(Clone, Copy, PartialEq)]
enum About {
    Items,
    /// Characters in rooms, which the model has as items on a floor.
    People,
    Following,
    Riding,
    /// Riding, and how somebody sits.
    Saddle,
}

/// The rooms, characters and slots of the models.
const FLOORS: [&str; 3] = ["floor", "yard", "hall"];
const HANDS: [&str; 2] = ["ann", "ben"];
const HEAD: (&str, usize, usize) = ("head", 0, 6);

const ITEMS: [&str; 3] = ["bag", "box", "coin"];

/// In the four-body saddle fixture only the mule and the pony can be ridden.
const STEEDS: [&str; 2] = ["mule", "pony"];

const MOUNTED: i64 = Position::Mounted as i64;
const STANDING: i64 = Position::Standing as i64;

struct Driver {
    table: Table,
    about: About,
    /// By name, those that are there.
    known: BTreeMap<String, usize>,
    /// How many ever came.
    came: usize,
    seen: Seen,
    /// Some are on their way together.
    away: bool,
    /// What went on weighing, by mistake.
    stale: Vec<(String, String)>,
}

fn holder(name: &str) -> Place {
    if let Some(room) = FLOORS.iter().position(|n| *n == name) {
        Place::Room(room)
    } else if let Some(who) = HANDS.iter().position(|n| *n == name) {
        Place::Carried(who)
    } else {
        assert_eq!(name, HEAD.0);
        Place::Worn(HEAD.1, HEAD.2)
    }
}

impl Driver {
    fn reset(&mut self) {
        self.known.clear();
        self.came = 0;
        self.stale.clear();
        let rooms = [(false, false); FLOORS.len()];
        self.seen = match &mut self.table {
            Table::Cpp(server) => server.begin(&rooms),
            Table::Rust(ours, _) => {
                **ours = Ours::begin(&rooms);
                ours.seen()
            }
        };
        if self.about == About::Items {
            for _ in HANDS {
                assert!(self.does(&Step::Character {
                    monster: true,
                    room: None,
                }));
            }
        }
    }

    /// False if it is refused.
    fn does(&mut self, step: &Step) -> bool {
        match &mut self.table {
            Table::Cpp(server) => {
                if !makes_sense(&self.seen, step) {
                    return false;
                }
                self.seen = server.step(step);
            }
            Table::Rust(ours, _) => {
                if ours.step(step).is_err() {
                    return false;
                }
                self.seen = ours.seen();
            }
        }
        true
    }

    /// None for a character who is in no room.
    fn place(&self, number: usize) -> Option<Place> {
        if self.about == About::People {
            self.seen.characters[&number].room.map(Place::Room)
        } else {
            Some(self.seen.items[&number].place)
        }
    }

    /// Where the name is that a step has with it: a holder, or an item.
    fn there(&self, name: &str) -> Option<Place> {
        if ITEMS.contains(&name) {
            self.known.get(name).copied().map(Place::Inside)
        } else {
            Some(holder(name))
        }
    }

    /// Somebody or something comes, into this place or into none.
    fn comes(&mut self, name: String, place: Option<Place>) -> bool {
        let step = match (self.about, place) {
            (About::Items, Some(place)) => {
                // The weight of each is a bit of its own.
                let bit = ITEMS.iter().position(|n| *n == name).unwrap();
                let item = Item {
                    weight: 1 << bit,
                    kind: WORN,
                    ..Item::default()
                };
                Step::Item(item, place)
            }
            (About::Items, None) => return false,
            (_, Some(Place::Room(room))) => Step::Character {
                monster: true,
                room: Some(room),
            },
            (_, _) => Step::Character {
                monster: true,
                room: None,
            },
        };
        if !self.does(&step) {
            return false;
        }
        self.known.insert(name, self.came);
        self.came += 1;
        true
    }

    fn is_about_riders(&self) -> bool {
        matches!(self.about, About::Riding | About::Saddle)
    }

    /// Whom somebody is with: the leader or the mount.
    fn with(&self, who: usize) -> Option<usize> {
        let who = &self.seen.characters[&who];
        if self.is_about_riders() {
            who.mount
        } else {
            who.leader
        }
    }

    /// Whom somebody has with them, first to last.
    fn has(&self, who: usize) -> Vec<usize> {
        let who = &self.seen.characters[&who];
        if self.is_about_riders() {
            who.rider.into_iter().collect()
        } else {
            who.followers.clone()
        }
    }

    /// Whether the code takes this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let name = |n: usize| args[n].as_str().unwrap().to_owned();
        let known = |driver: &Driver, n: usize| driver.known.get(&name(n)).copied();
        let someone = known(self, 0);
        if matches!(
            action,
            "make" | "come" | "comes" | "make_in" | "make_inside"
        ) {
            let place = args.get(1).map(|_| self.there(&name(1)));
            return match place {
                _ if someone.is_some() => false,
                Some(None) => false,
                place => self.comes(name(0), place.flatten()),
            };
        }
        let Some(one) = someone else {
            return false;
        };
        let ends = if self.about == About::Items {
            Step::Used(one)
        } else {
            Step::Gone(one)
        };
        // How they sit, for whoever is asked about that.
        let sits = self.seen.characters.get(&one).map_or(0, |is| is.position);
        let is_up = sits == MOUNTED || sits == STANDING;
        let done = match action {
            "mounts" => match known(self, 1) {
                Some(mount) if !STEEDS.contains(&&*name(0)) && STEEDS.contains(&&*name(1)) => {
                    is_up && self.does(&Step::Mount(one, mount))
                }
                _ => false,
            },
            "gets_off" => sits == MOUNTED && self.does(&Step::Dismount(one)),
            "falls" => {
                let other = known(self, 1);
                other.is_some() && self.with(one) == other && self.does(&Step::Falls(one))
            }
            "goes_down" => is_up && self.does(&Step::Down(one)),
            "gets_up" => !is_up && self.does(&Step::Up(one)),
            "put_in" | "put_inside" => match self.there(&name(1)) {
                // What is there already would only become the first, and the model leaves that out.
                to if to == self.place(one) => false,
                None => false,
                Some(Place::Room(room)) if self.about == About::People => {
                    self.does(&Step::Go(one, Some(room)))
                }
                Some(place) => self.does(&Step::Put(one, place)),
            },
            "take" => {
                let leaves = self.about == About::People && self.place(one).is_some();
                leaves && self.does(&Step::Go(one, None))
            }
            "end" => {
                if let (Some(Place::Inside(from)), Table::Rust(_, Mistake::WeighsOn)) =
                    (self.place(one), &self.table)
                {
                    let from = self.name(from).to_owned();
                    self.stale.push((name(0), from));
                }
                self.does(&ends)
            }
            "join" => match (known(self, 1), self.about) {
                // `World` lets somebody change their leader in one step.
                _ if self.with(one).is_some() => false,
                (Some(mount), About::Riding) => self.does(&Step::Mount(one, mount)),
                (Some(leader), _) => self.does(&Step::Follow(one, leader)),
                (None, _) => false,
            },
            "part" => {
                let other = known(self, 1);
                other.is_some()
                    && self.with(one) == other
                    && self.does(&match self.about {
                        About::Riding => Step::Dismount(one),
                        _ => Step::Stop(one),
                    })
            }
            "goes" => match self.there(&name(1)) {
                Some(Place::Room(room)) if self.seen.characters[&one].room != Some(room) => {
                    self.does(&Step::Go(one, Some(room)))
                }
                _ => false,
            },
            "go" | "leaves" => self.does(&ends),
            _ => panic!("no such step: {action}"),
        };
        let there = |n: &usize| match self.about {
            About::Items => self.seen.items.contains_key(n),
            _ => self.seen.characters.contains_key(n),
        };
        self.known.retain(|_, n| there(n));
        done
    }

    fn name(&self, number: usize) -> &str {
        let mut known = self.known.iter();
        known.find(|(_, n)| **n == number).unwrap().0
    }

    /// Each of a list with all that come after it.
    fn before(&self, lists: &[Vec<usize>]) -> Vec<(&str, &str)> {
        let mut before = Vec::new();
        for list in lists {
            for (n, first) in list.iter().enumerate() {
                let after = list[n + 1..].iter();
                before.extend(after.map(|then| (self.name(*first), self.name(*then))));
            }
        }
        before
    }

    fn state(&self) -> Value {
        match self.about {
            About::Items => self.items(),
            About::People => self.people(),
            About::Following | About::Riding => self.company(),
            About::Saddle => self.riders(),
        }
    }

    fn items(&self) -> Value {
        let seen = &self.seen;
        let mut holders: Vec<(&str, Vec<usize>)> = Vec::new();
        for (room, name) in FLOORS.iter().enumerate() {
            holders.push((*name, seen.rooms[room].items.clone()));
        }
        for (who, name) in HANDS.iter().enumerate() {
            holders.push((*name, seen.characters[&who].carried.clone()));
        }
        let head = seen.characters[&HEAD.1].worn.get(&HEAD.2);
        holders.push((HEAD.0, head.into_iter().copied().collect()));
        let mut lists: Vec<_> = holders.iter().map(|(_, list)| list.clone()).collect();
        lists.extend(self.known.values().map(|n| seen.items[n].items.clone()));

        let holds = holders.iter().flat_map(|(holder, list)| {
            let list = list.iter();
            list.map(move |i| (*holder, self.name(*i)))
        });
        // The pointers of an item.
        let place = |n: &usize| seen.items[n].place;
        let held = self.known.iter().filter_map(|(name, n)| {
            let all = FLOORS.iter().chain(&HANDS).chain([&HEAD.0]);
            let at = all.copied().find(|h| holder(h) == place(n));
            assert!(at.is_some() || matches!(place(n), Place::Inside(_)));
            Some((name.as_str(), at?))
        });
        let inside = self.known.iter().filter_map(|(name, n)| match place(n) {
            Place::Inside(container) => Some((name.as_str(), self.name(container))),
            _ => None,
        });
        let contains = self.known.iter().flat_map(|(name, n)| {
            let list = seen.items[n].items.iter();
            list.map(move |i| (name.as_str(), self.name(*i)))
        });
        // Which weights a sum is made of.
        let parts = |sum: i64| {
            assert!((0..1 << ITEMS.len()).contains(&sum), "a weight of {sum}");
            let names = ITEMS.into_iter().enumerate();
            names.filter_map(move |(bit, name)| (sum >> bit & 1 == 1).then_some(name))
        };
        let mut counted: Vec<_> = self
            .known
            .iter()
            .flat_map(|(name, n)| {
                let item = &seen.items[n];
                parts(item.weight - item.own_weight).map(move |part| (part, name.as_str()))
            })
            .collect();
        let stale = self.stale.iter().map(|(i, c)| (i.as_str(), c.as_str()));
        counted.extend(stale.filter(|(_, c)| self.known.contains_key(*c)));
        let load = HANDS.iter().enumerate().flat_map(|(who, name)| {
            parts(seen.characters[&who].weight).map(move |part| (part, *name))
        });
        let none: [(); 0] = [];
        json!({
            "there": self.known.keys().collect::<Vec<_>>(),
            "nowhere": none,
            "held": held.collect::<Vec<_>>(),
            "inside": inside.collect::<Vec<_>>(),
            "holds": holds.collect::<Vec<_>>(),
            "contains": contains.collect::<Vec<_>>(),
            "before": self.before(&lists),
            "counted": counted,
            "load": load.collect::<Vec<_>>(),
        })
    }

    /// Who is in which room.
    fn at(&self) -> Vec<(&str, &str)> {
        let known = self.known.iter();
        let at = known.filter_map(|(name, n)| {
            let room = self.seen.characters[n].room?;
            Some((name.as_str(), FLOORS[room]))
        });
        at.collect()
    }

    fn people(&self) -> Value {
        let nobody: [(); 0] = [];
        let rooms = FLOORS.iter().zip(&self.seen.rooms);
        let holds = rooms.flat_map(|(room, seen)| {
            let people = seen.people.iter();
            people.map(move |who| (*room, self.name(*who)))
        });
        let nowhere = self.known.iter().filter(|(_, n)| self.place(**n).is_none());
        let lists: Vec<_> = self
            .seen
            .rooms
            .iter()
            .map(|room| room.people.clone())
            .collect();
        json!({
            "there": self.known.keys().collect::<Vec<_>>(),
            "nowhere": nowhere.map(|(name, _)| name).collect::<Vec<_>>(),
            "held": self.at(),
            "inside": nobody,
            "holds": holds.collect::<Vec<_>>(),
            "contains": nobody,
            "before": self.before(&lists),
            "counted": nobody,
            "load": nobody,
        })
    }

    fn company(&self) -> Value {
        let mut lists: Vec<_> = self.known.values().map(|n| self.has(*n)).collect();
        if matches!(self.table, Table::Rust(_, Mistake::AtTheEnd)) {
            lists.iter_mut().for_each(|list| list.reverse());
        }
        let with = |n: &usize| self.with(*n);
        let has = self.known.iter().flat_map(|(name, n)| {
            let list = self.has(*n).into_iter();
            list.map(move |other| (name.as_str(), self.name(other)))
        });
        // As circle_follow goes. In a ring it would go on for ever, but no longer than all of them.
        let under = self.known.iter().flat_map(|(name, n)| {
            let up = std::iter::successors(with(n), with);
            let up = up.take(self.known.len());
            up.map(move |other| (name.as_str(), self.name(other)))
        });
        json!({
            "there": self.known.keys().collect::<Vec<_>>(),
            "at": self.at(),
            "joined": self.those(|n| with(&n).is_some()),
            "with": self.pointers(),
            "has": has.collect::<Vec<_>>(),
            "before": self.before(&lists),
            "under": under.collect::<Vec<_>>(),
        })
    }
}

/// Those who go together do so while [`together`] runs, so the requests of that time are read in there.
impl Driver {
    /// Whom each is with, for those who are with somebody.
    fn pointers(&self) -> Vec<(&str, &str)> {
        let known = self.known.iter();
        let with = known.filter_map(|(name, n)| Some((name.as_str(), self.name(self.with(*n)?))));
        with.collect()
    }

    /// The names of all of whom this is true.
    fn those(&self, is_so: impl Fn(usize) -> bool) -> Vec<&str> {
        let known = self.known.iter().filter(|(_, n)| is_so(**n));
        known.map(|(name, _)| name.as_str()).collect()
    }

    fn riders(&self) -> Value {
        let sits = |n: usize| self.seen.characters[&n].position;
        json!({
            "there": self.those(|_| true),
            "at": self.at(),
            "mounted": self.those(|n| self.with(n).is_some()),
            "rides": self.pointers(),
            "saddle": self.those(|n| sits(n) == MOUNTED),
            "feet": self.those(|n| sits(n) == STANDING),
            "away": self.away,
        })
    }

    fn answer(&self, outcome: &str) {
        println!("{}", json!({"outcome": outcome, "state": self.state()}));
        std::io::stdout().flush().unwrap();
    }

    /// Does what is asked for, one after the other, and stops where a journey does.
    fn serve(&mut self, requests: &mut impl Iterator<Item = Value>) -> End {
        while let Some(request) = requests.next() {
            let done = match request["op"].as_str() {
                Some("reset") if self.away => return End::Anew,
                Some("reset") => {
                    self.reset();
                    true
                }
                Some("step") => {
                    let action = request["action"].as_str().unwrap();
                    match action.split_once("::").unwrap().1 {
                        "all_there" if self.away => return End::AllThere,
                        "sets_out" if !self.away => {
                            match self.travels(requests) {
                                End::AllThere => {}
                                End::Anew => self.reset(),
                                End::Over => return End::Over,
                            }
                            true
                        }
                        "all_there" | "sets_out" => false,
                        action => self.step(action, &request["args"]),
                    }
                }
                Some("quit") => break,
                _ => panic!("no such request: {request}"),
            };
            self.answer(if done { "took" } else { "refused" });
        }
        End::Over
    }

    fn travels(&mut self, requests: &mut impl Iterator<Item = Value>) -> End {
        self.away = true;
        let end = match &mut self.table {
            Table::Cpp(server) => {
                self.seen = server.step(&Step::SetOut);
                self.answer("took");
                self.serve(requests)
            }
            Table::Rust(_, mistake) => {
                let is_one_by_one = *mistake == Mistake::OneByOne;
                self.answer("took");
                match is_one_by_one {
                    true => self.serve(requests),
                    false => together(self, |driver| driver.serve(requests)),
                }
            }
        };
        self.away = false;
        self.seen = match &mut self.table {
            Table::Cpp(server) => server.step(&Step::HaveCome),
            Table::Rust(ours, _) => ours.seen(),
        };
        end
    }
}

/// Why a journey is over: all have come, the next history begins, or there is no other one.
enum End {
    AllThere,
    Anew,
    Over,
}

impl View for Driver {
    fn world(&self) -> &World {
        match &self.table {
            Table::Rust(ours, _) => &ours.world,
            Table::Cpp(_) => panic!("the C++ server has its own world"),
        }
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

/// Nobody is connected, and nothing is told or drawn.
impl Connections for Driver {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Away
    }

    fn playing(&self) -> Vec<CharacterId> {
        Vec::new()
    }

    fn send(&mut self, _: CharacterId, text: &[u8]) {
        panic!("nobody reads {}", String::from_utf8_lossy(text));
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody watches, and yet {what:?}");
    }

    fn keep(&mut self, line: LogLine<'_>) {
        panic!("{} is in the log", String::from_utf8_lossy(line.text()));
    }
}

impl Chances for Driver {
    fn random(&mut self) -> &mut impl Random {
        fn none<'a>() -> &'a mut Lowest {
            panic!("nothing is drawn")
        }
        none()
    }
}

impl Stage for Driver {
    fn world_mut(&mut self) -> &mut World {
        match &mut self.table {
            Table::Rust(ours, _) => &mut ours.world,
            Table::Cpp(_) => panic!("the C++ server has its own world"),
        }
    }
}

fn main() {
    let modes: Vec<String> = std::env::args().skip(1).collect();
    let rust = |mistake| Table::Rust(Box::new(Ours::begin(&[])), mistake);
    let table = match modes[0].as_str() {
        "--cpp" => {
            let program = std::env::var_os("PLACES").expect("PLACES is not set");
            Table::Cpp(Server::new(program.as_ref()))
        }
        "--rust" => rust(Mistake::None),
        "--weighs-on" => rust(Mistake::WeighsOn),
        "--at-the-end" => rust(Mistake::AtTheEnd),
        "--one-by-one" => rust(Mistake::OneByOne),
        mode => panic!("no such table: {mode}"),
    };
    let mut driver = Driver {
        table,
        about: match modes.get(1).map(String::as_str) {
            None => About::Items,
            Some("--people") => About::People,
            Some("--following") => About::Following,
            Some("--riding") => About::Riding,
            Some("--saddle") => About::Saddle,
            Some(mode) => panic!("no such model: {mode}"),
        },
        known: BTreeMap::new(),
        came: 0,
        seen: Seen::default(),
        away: false,
        stale: Vec::new(),
    };
    let lines = std::io::stdin().lock().lines();
    let mut requests = lines.map(|line| serde_json::from_str(&line.unwrap()).expect("a JSON line"));
    driver.serve(&mut requests);
}
