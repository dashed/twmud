//! Lets `spock test` have players take the shape of monsters and gods borrow them: the driver for the
//! tests in spec/bodies.spock.
//!
//! With `--cpp` it asks the C++ server, through the program that `SESSION` names
//! (`drive/session.c`), and with `--rust` `game::world::live::World`. `--forgets-the-way-back` is the
//! Rust one with a mistake that spock must notice: whoever ends a shape only sends its player back.
//! Two more mistakes copy a player's team to a shape or a player's home to a borrowed monster.
//!
//! Who is in whose body, which of them is a shape, who has which things and which client controls which
//! body is asked of the server after each step. This program knows itself only what it has done: the
//! names, and who had to go last.

use std::collections::{BTreeMap, BTreeSet};

use conformance::arrivals::login;
use conformance::effects::rust::somebody;
use conformance::places::{Lowest, MONSTER, blank, definitions};
use conformance::session::{Game, PASSWORD, hex, state};
use conformance::steps;
use conformance::world::NOW;
use game::program::{Owner, Value as Variable};
use game::world::live::{CharacterId, Place, Player, Things, World};
use game::world::number::{ItemNumber, RoomNumber};
use serde_json::{Value, json};

/// `Body` in the model.
const NAMES: [&str; 4] = ["ann", "bea", "cat", "dog"];

/// A body, as the server has it.
struct Seen {
    name: String,
    is_player: bool,
    is_shape: bool,
    is_linked: bool,
    room: RoomNumber,
    /// Whose own body this one is of, and who is in it, as the server has both.
    own: Option<String>,
    into: Option<String>,
    /// Whose things it has.
    has: Vec<String>,
    mark: Option<&'static str>,
    town: Option<&'static str>,
}

/// How somebody has to go. Of each server in turn.
type Way = usize;

trait Server {
    fn reset(&mut self);
    fn storage(&mut self, present: bool);
    fn comes(&mut self, name: &str);
    fn login(&mut self, name: &str);
    fn takes_shape(&mut self, own: &str, monster: &str);
    fn borrows(&mut self, own: &str, monster: &str);
    fn comes_back(&mut self, body: &str);
    fn ends(&mut self, body: &str, way: Way);
    fn loses_the_link(&mut self, body: &str);
    fn comes_again(&mut self, name: &str);
    fn bodies(&mut self) -> Vec<Seen>;
    fn stop(self: Box<Self>) {}
}

// ---- The C++ server ----

/// A bend in a hallway, where nobody lives, and a horse.
const ROOM: u32 = 1531;
const HORSE: u32 = 3667;
/// Things without anything special, one for each player: a barrel, a bottle, bread and a sword.
const THINGS: [u32; 4] = [3000, 3001, 3010, 3022];
/// With a name of three letters nobody may be a player.
const REST: &str = "abel";

struct Cpp {
    game: Game,
    /// The client of each player that has not lost the link.
    clients: BTreeMap<String, u32>,
    made: BTreeSet<String>,
}

fn full(name: &str) -> String {
    format!("{name}{REST}")
}

impl Cpp {
    fn see(&mut self, request: &str) {
        self.game.see(request);
    }

    /// What the server knows this body by: a player has a longer name than here.
    fn known(&mut self, body: &str) -> String {
        let is_player = |one: &Seen| one.name == body && one.is_player;
        match self.bodies().iter().any(is_player) {
            true => full(body),
            false => body.to_owned(),
        }
    }

    /// Whoever stands at the menu goes into the game.
    fn plays(&mut self, client: u32) -> bool {
        // The news of the day come first for some.
        for _ in 0..2 {
            self.game.send(client, "1");
            // They may still wait for what they did last, for some rounds of a fight. A second line would
            // wait, too, and be read by the menu when they are back there.
            for _ in 0..60 {
                let seen = self.game.see("pulse").clients;
                if seen[&client].state == Some(state::PLAYING) {
                    return true;
                }
            }
        }
        false
    }

    fn connects(&mut self, name: &str) -> u32 {
        let (client, _) = self.game.connect("10.0.0.1");
        self.see("pulse");
        self.game.types(client, &full(name));
        self.game.types(client, PASSWORD);
        self.clients.insert(name.to_owned(), client);
        client
    }
}

impl Server for Cpp {
    fn reset(&mut self) {
        self.game.start_again(1);
        self.clients.clear();
        self.made.clear();
    }

    fn storage(&mut self, present: bool) {
        // The game keeps its rooms between walks.
        self.game.ask("rebuild 3");
        if !present {
            self.game.ask("raze 3");
        }
    }

    fn comes(&mut self, name: &str) {
        self.game.ask(&format!("comes {name} {HORSE} {ROOM}"));
        self.game.ask(&format!("mark {name} {}", sign(name)));
    }

    fn login(&mut self, name: &str) {
        let known = self.clients.get(name).copied();
        // Whoever left stands at the menu, if they have not lost the link before.
        let clients = self.game.see("see").clients;
        let stands = |client: &u32| clients.get(client).is_some_and(|is| is.state.is_some());
        let client = match known.filter(stands) {
            Some(client) => client,
            None if self.made.insert(name.to_owned()) => self.game.make(&full(name)),
            None => self.connects(name),
        };
        self.clients.insert(name.to_owned(), client);
        assert!(self.plays(client), "{name} does not get into the game");
        self.game
            .ask(&format!("mark {} {}", full(name), sign(name)));
        let (name, thing) = (full(name), THINGS[number(name)]);
        for request in [
            format!("set {name} trust 9"),
            format!("set {name} level 20"),
            format!("empties {name}"),
            format!("give {name} {thing}"),
            format!("place {name} {ROOM}"),
        ] {
            self.see(&request);
        }
    }

    fn takes_shape(&mut self, own: &str, monster: &str) {
        // It is always a new one that the server makes.
        let is_taken = |one: &Seen| one.name == monster && one.own.is_some();
        if self.bodies().iter().any(is_taken) {
            return;
        }
        self.see(&format!("becomes {} {monster}", full(own)));
    }

    fn borrows(&mut self, own: &str, monster: &str) {
        // At once. What they type waits as long as the change into a shape before has cost them.
        let line = hex(format!("switch {monster}").as_bytes());
        self.see(&format!("do {} {line}", full(own)));
        self.see("pulse");
    }

    fn comes_back(&mut self, body: &str) {
        // Also for whoever has lost the link, as if a god forced them.
        let body = self.known(body);
        self.see(&format!("does {body} {}", hex(b"return")));
        self.see("pulse");
    }

    fn ends(&mut self, body: &str, way: Way) {
        // To purge a shape is to send its player back.
        let is_shape = |one: &Seen| one.name == body && one.is_shape;
        let way = match ["extract", "die", "kill", "purge"][way % 4] {
            "purge" if self.bodies().iter().any(is_shape) => "extract",
            way => way,
        };
        let body = self.known(body);
        self.see(&format!("ends {body} {way}"));
        self.see("pulse");
    }

    fn loses_the_link(&mut self, body: &str) {
        let bodies = self.bodies();
        let is = bodies.iter().find(|one| one.name == body);
        let who = is.map(|is| is.own.clone().unwrap_or(is.name.clone()));
        if let Some(client) = who.and_then(|who| self.clients.remove(&who)) {
            self.see(&format!("hangup {client}"));
            self.see("pulse");
        }
    }

    fn comes_again(&mut self, name: &str) {
        self.connects(name);
    }

    fn bodies(&mut self) -> Vec<Seen> {
        let named = |name: &str| match name {
            "-" => None,
            _ => {
                let name = name.to_lowercase();
                Some(name.strip_suffix(REST).unwrap_or(&name).to_owned())
            }
        };
        let of = |thing: &str| {
            let is_it = |one: &u32| one.to_string() == thing;
            let whose = THINGS.iter().position(is_it);
            whose.map_or_else(|| format!("thing {thing}"), |n| NAMES[n].to_owned())
        };
        let seen = self.game.ask("marked").into_iter().map(|line| {
            let words: Vec<_> = line.split(' ').collect();
            let [
                "is",
                name,
                player,
                shape,
                link,
                own,
                into,
                team,
                town,
                room,
                things,
            ] = words[..]
            else {
                panic!("not a body: {line}");
            };
            Seen {
                name: named(name).expect("a name"),
                is_player: player == "1",
                is_shape: shape == "1",
                is_linked: link != "0",
                room: RoomNumber(room.parse().unwrap()),
                own: named(own),
                into: named(into),
                has: things.split_terminator(',').map(of).collect(),
                mark: marked(team.parse().unwrap()),
                town: marked(town.parse().unwrap()),
            }
        });
        seen.collect()
    }

    fn stop(self: Box<Self>) {
        self.game.end();
    }
}

// ---- The Rust one ----

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mistake {
    None,
    Forgets,
    Copies,
    CopiesHome,
}

struct Rust {
    world: World,
    known: BTreeMap<String, CharacterId>,
    /// The players who have a link. In which body they act, `World` knows.
    linked: BTreeSet<CharacterId>,
    mistake: Mistake,
}

impl Rust {
    fn new(mistake: Mistake) -> Rust {
        Rust {
            world: World::new(definitions().clone()),
            known: BTreeMap::new(),
            linked: BTreeSet::new(),
            mistake,
        }
    }

    fn enters(&mut self, name: &str, who: CharacterId) {
        let room = self.world.find_room(RoomNumber(1)).expect("a room");
        let _ = self.world.enter(who, room).expect("both are there");
        let owner = Owner::Character(who);
        assert!(self.world.variables_of(owner).get(TEAM).is_none());
        self.world
            .leaves_variable(owner, TEAM, Variable::Number(sign(name)));
        self.world.has_a_home(who, town(name));
        self.known.insert(name.to_owned(), who);
    }

    fn name(&self, who: CharacterId) -> String {
        let mut known = self.known.iter();
        let found = known.find(|(_, id)| **id == who);
        found.map_or_else(|| "?".to_owned(), |(name, _)| name.clone())
    }
}

impl Server for Rust {
    fn reset(&mut self) {
        *self = Rust::new(self.mistake);
    }

    fn storage(&mut self, present: bool) {
        let _ = self.world.makes_a_room(RoomNumber::VOID);
        if !present {
            let store = self.world.find_room(RoomNumber::STORAGE).expect("a store");
            self.world.remove_room(store).expect("nobody is there");
        }
    }

    fn comes(&mut self, name: &str) {
        let new = self.world.new_monster(MONSTER, NOW, &mut Lowest);
        self.enters(name, new.expect("a kind"));
    }

    fn login(&mut self, name: &str) {
        let new = somebody(&mut self.world);
        let player = Player::default();
        let who = self.world.enter_player(login(full(name)), new, player);
        self.enters(name, who);
        self.linked.insert(who);
        let mut thing = blank(ItemNumber::NONE);
        thing.short_description = name.into();
        let given = self.world.add_item(thing, Place::Carried(who));
        given.expect("they are there");
    }

    fn takes_shape(&mut self, own: &str, monster: &str) {
        let (own, monster) = (self.known[own], self.known[monster]);
        // Whoever has no link does nothing. All else is refused by the world.
        if self.linked.contains(&own) {
            let taken = self.world.take_shape(own, monster, NOW);
            if taken.is_ok() && self.mistake == Mistake::Copies {
                let owner = Owner::Character(monster);
                let team = Variable::Number(sign(&self.name(own)));
                self.world.leaves_variable(owner, TEAM, team);
            }
        }
    }

    fn borrows(&mut self, own: &str, monster: &str) {
        let (own, monster) = (self.known[own], self.known[monster]);
        if self.linked.contains(&own) {
            let took = self.world.borrow(own, monster);
            if took.is_ok() && self.mistake == Mistake::CopiesHome {
                let home = town(&self.name(own));
                self.world.has_a_home(monster, home);
            }
        }
    }

    fn comes_back(&mut self, body: &str) {
        let _ = self.world.come_back(self.known[body], NOW);
    }

    fn ends(&mut self, body: &str, way: Way) {
        let body = self.known[body];
        if self.mistake == Mistake::Forgets && self.world.come_back(body, NOW).is_ok() {
            return;
        }
        if way.is_multiple_of(2) {
            let _ = self.world.extract_unsaved(body, Things::Go);
        } else if let Some(death) = self.world.kill(body) {
            let corpse = blank(ItemNumber::NONE);
            let _ = self.world.bury(death.unrewarded(), corpse, &mut Lowest);
        }
    }

    fn loses_the_link(&mut self, body: &str) {
        let who = self.world.who_is(self.known[body]);
        self.linked.remove(&who);
    }

    fn comes_again(&mut self, name: &str) {
        self.linked.insert(self.known[name]);
    }

    fn bodies(&mut self) -> Vec<Seen> {
        assert_eq!(self.world.check(), Vec::<String>::new());
        // A program resuming after death or extraction can still name an old
        // handle. It can neither read a mark nor leave one with that body.
        for &id in self.known.values() {
            if self.world.character(id).is_none() {
                let owner = Owner::Character(id);
                assert!(self.world.variables_of(owner).iter().next().is_none());
                self.world.leaves_variable(owner, TEAM, Variable::Number(1));
                assert!(self.world.variables_of(owner).iter().next().is_none());
            }
        }
        let world = &self.world;
        let acts: BTreeSet<_> = self.linked.iter().map(|who| world.body_of(*who)).collect();
        let other = |this: CharacterId, one: CharacterId| (one != this).then(|| self.name(one));
        let seen = world.characters().map(|(id, is)| {
            let things = world.items_in(Place::Carried(id));
            let things = things.filter_map(|thing| world.item(thing));
            let has = things.map(|thing| thing.short_description.to_string());
            Seen {
                name: self.name(id),
                is_player: is.player().is_some(),
                is_shape: is.is_shape(),
                is_linked: acts.contains(&id),
                room: world
                    .room_of(id)
                    .and_then(|here| world.room(here))
                    .map_or(RoomNumber::NOWHERE, |room| room.number()),
                own: other(id, world.who_is(id)),
                into: other(id, world.body_of(id)),
                has: has.collect(),
                town: world.home_of(id).and_then(|room| marked(room.0)),
                mark: match world.variables_of(Owner::Character(id)).get(TEAM) {
                    Some(Variable::Number(team)) => marked(*team),
                    _ => None,
                },
            }
        });
        seen.collect()
    }
}

// ---- The steps ----

fn number(name: &str) -> usize {
    let mut names = NAMES.iter();
    names.position(|one| *one == name).expect("a name")
}

const TEAM: &[u8] = b"ctf_team";

fn sign(name: &str) -> i64 {
    i64::try_from(number(name) + 1).unwrap()
}

fn town(name: &str) -> i32 {
    i32::try_from(sign(name)).unwrap()
}

fn marked(signum: i64) -> Option<&'static str> {
    NAMES.into_iter().find(|name| sign(name) == signum)
}

struct Driver {
    server: Box<dyn Server>,
    seen: Vec<Seen>,
    named: Option<String>,
    steps: usize,
    waiting_room: Option<RoomNumber>,
}

impl Driver {
    fn reset(&mut self) {
        self.server.reset();
        self.seen = self.server.bodies();
        self.named = None;
        self.steps = 0;
        self.waiting_room = None;
    }

    fn body(&self, name: &str) -> Option<&Seen> {
        self.seen.iter().find(|one| one.name == name)
    }

    /// The body `b` that has `p` in it, as the own body says and the other one, too.
    fn is_in(&self, p: &str, b: &str) -> bool {
        let into = self.body(p).is_some_and(|is| is.into.as_deref() == Some(b));
        let own = self.body(b).is_some_and(|is| is.own.as_deref() == Some(p));
        into && own
    }

    /// Whether the server did it. Of what it would never be asked, this program says so; whether a body
    /// is free, whether somebody is away and whether they have a link, the server has to know itself.
    fn step(&mut self, action: &str, args: &[&str]) -> bool {
        self.steps += 1;
        let one = args[0];
        let is = self.body(one);
        let (is_there, is_player) = (is.is_some(), is.is_some_and(|is| is.is_player));
        let is_linked = is.is_some_and(|is| is.is_linked);
        let other = args.get(1).copied().unwrap_or(one);
        let is_monster = self.body(other).is_some_and(|is| !is.is_player);
        let may = match action {
            "comes" | "login" => !is_there,
            "takes_shape" | "borrows" => is_player && is_monster,
            "comes_back" => self.is_in(one, other),
            "ends" => is_there,
            "loses_the_link" => is_linked,
            "comes_again" => {
                let acts = is.is_some_and(|is| is.into.is_none()) && one == other;
                let is_linked = self.body(other).is_some_and(|is| is.is_linked);
                is_player && (acts || self.is_in(one, other)) && !is_linked
            }
            _ => panic!("no such step: {action}"),
        };
        if !may {
            return false;
        }
        // Vary the starting world by the first name, reproducibly even for a shorter walk.
        if self.waiting_room.is_none() {
            let present = matches!(one, "ann" | "cat");
            self.server.storage(present);
            self.waiting_room = Some(if present {
                RoomNumber::STORAGE
            } else {
                RoomNumber::VOID
            });
        }
        let was_in = self.is_in(one, other);
        match action {
            "comes" => self.server.comes(one),
            "login" => self.server.login(one),
            "takes_shape" => self.server.takes_shape(one, other),
            "borrows" => self.server.borrows(one, other),
            "comes_back" => self.server.comes_back(other),
            "ends" => self.server.ends(one, self.steps),
            "loses_the_link" => self.server.loses_the_link(one),
            _ => self.server.comes_again(one),
        }
        self.seen = self.server.bodies();
        let took = match action {
            "takes_shape" | "borrows" => !was_in && self.is_in(one, other),
            _ => true,
        };
        if took {
            self.named = (action == "ends").then(|| one.to_owned());
        }
        took
    }

    fn state(&self) -> Value {
        let those = |is_it: fn(&Seen) -> bool| {
            let those = self.seen.iter().filter(move |one| is_it(one));
            those.map(|one| one.name.as_str()).collect::<Vec<_>>()
        };
        let mut into = BTreeSet::new();
        // Read both links. Who has a shape is observed independently, by where they wait.
        let mut shaped = BTreeSet::new();
        for one in &self.seen {
            if let Some(own) = &one.own {
                assert!(self.is_in(own, &one.name));
                into.insert((own, &one.name));
            }
            if let Some(other) = &one.into {
                assert!(self.is_in(&one.name, other));
                into.insert((&one.name, other));
            }
            if Some(one.room) == self.waiting_room {
                shaped.insert(&one.name);
            }
        }
        let has = self.seen.iter().flat_map(|one| {
            let has = one.has.iter();
            has.map(move |whose| (&one.name, whose))
        });
        let marked = self.seen.iter().filter_map(|one| {
            let whose = one.mark?;
            Some((&one.name, whose))
        });
        let town = self.seen.iter().filter_map(|one| {
            let whose = one.town?;
            Some((&one.name, whose))
        });
        json!({
            "there": those(|_| true),
            "players": those(|one| one.is_player),
            "into": into,
            "away": those(|one| one.into.is_some()),
            "taken": those(|one| one.own.is_some()),
            "shapes": those(|one| one.is_shape),
            "shaped": shaped,
            "has": has.collect::<Vec<_>>(),
            "marked": marked.collect::<Vec<_>>(),
            "town": town.collect::<Vec<_>>(),
            "linked": those(|one| one.is_linked),
            "named": self.named.iter().collect::<Vec<_>>(),
        })
    }
}

fn main() {
    let server: Box<dyn Server> = match std::env::args().nth(1).as_deref() {
        Some("--cpp") => {
            let program = std::env::var_os("SESSION").expect("SESSION is not set");
            Box::new(Cpp {
                game: Game::of(program.into()),
                clients: BTreeMap::new(),
                made: BTreeSet::new(),
            })
        }
        Some("--rust") => Box::new(Rust::new(Mistake::None)),
        Some("--forgets-the-way-back") => Box::new(Rust::new(Mistake::Forgets)),
        Some("--copies-the-team") => Box::new(Rust::new(Mistake::Copies)),
        Some("--copies-the-home") => Box::new(Rust::new(Mistake::CopiesHome)),
        mode => panic!("no such mode: {mode:?}"),
    };
    let mut driver = Driver {
        server,
        seen: Vec::new(),
        named: None,
        steps: 0,
        waiting_room: None,
    };
    steps::serve(|step| {
        let took = match step {
            None => {
                driver.reset();
                true
            }
            Some((action, args)) => driver.step(action, args),
        };
        (took, driver.state())
    });
    driver.server.stop();
}
