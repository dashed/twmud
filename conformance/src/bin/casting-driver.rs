//! Lets `spock test` go through casts step by step: the driver for the tests in spec/casting.spock.
//!
//! A cast is one call in both servers. This holds it where it draws for the concentration, and in
//! the spell itself, until spock has decided what happens there. With `--cpp` it is `do_cast`, in
//! the program that `CASTING` names (`drive/casting.c`), and with `--rust` it is
//! `game::spells::casting::cast`, in a thread. What each cast has cost and done is counted from
//! outside. `--god` casts as a god, and `--stale-book` is the Rust one with a mistake that spock
//! must notice.

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use conformance::drive::Program;
use conformance::places::{Lowest, MONSTER, definitions};
use game::class::{Class, ClassSet, Classes};
use game::effects::numbers::{Numbers, Strength};
use game::random::Random;
use game::sight::{Rank, View};
use game::skills::{Known, Learner, Skill};
use game::spells::casting::{Art, Caster, Page, Scene, cast};
use game::spells::target::{Aim, Around, Target, Where};
use game::telling::{Attention, Connections, Noticed};
use game::world::code::Sex;
use game::world::live::{CharacterId, RoomId, World};
use game::world::number::RoomNumber;
use rules::position::Position;
use serde_json::{Value, json};

const SPELL: Skill = Skill::Fireball;
/// `COST` and `MOST` of the models.
const MOST: i32 = 40;
/// How often a new page can be read.
const NEW: i32 = 2;

/// Where a cast is held, and what can be seen of it.
#[derive(Clone, Default)]
struct Held {
    at: At,
    works: i32,
    mana: i32,
    /// How often the page can still be read.
    uses: i32,
    read: String,
}

#[derive(Clone, Copy, Default, PartialEq)]
enum At {
    #[default]
    Nowhere,
    Drawing,
    InTheSpell,
}

/// One of the servers, with one who casts. An orc is there, and an elf who is dead.
trait Server {
    fn enter(&mut self, is_god: bool, has_a_book: bool);
    fn begin(&mut self, name: &str, is_magic_free: bool) -> Held;
    fn go_on(&mut self, keep: bool) -> Held;
    fn drop_the_book(&mut self);
    fn rest(&mut self);
    fn take_a_book(&mut self);
}

// ---- The C++ server ----

struct Cpp(Program);

impl Cpp {
    fn ask(&mut self, request: &str) -> Held {
        let answer = self.0.ask(request);
        let words: Vec<&str> = answer.split(' ').collect();
        let number = |n: usize| words[n].parse::<i32>().unwrap();
        let hex = words[4].trim_matches('"').as_bytes().chunks(2);
        let byte = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16);
        Held {
            at: [At::Nowhere, At::Drawing, At::InTheSpell][number(0) as usize],
            works: number(1),
            mana: number(2),
            uses: number(3),
            read: hex.map(|two| char::from(byte(two).unwrap())).collect(),
        }
    }
}

impl Server for Cpp {
    fn enter(&mut self, is_god: bool, has_a_book: bool) {
        let god = u8::from(is_god);
        self.0.ask(&format!(
            "who {god} 1 50 0 0 0 0 0 0 0 0 0 0 15 15 15 15 15 15 0 1 1"
        ));
        for request in [
            "scene 0",
            "other 0 orc position 8",
            "other 0 elf position 0",
            "be position 8",
        ] {
            self.0.tell(request);
        }
        self.0.tell(&format!("knows {} 50", SPELL.number()));
        self.rest();
        if has_a_book {
            self.take_a_book();
        }
    }

    fn begin(&mut self, name: &str, is_magic_free: bool) -> Held {
        const NO_MAGIC: u32 = 1 << 7;
        let flags = if is_magic_free { NO_MAGIC } else { 0 };
        self.0.tell(&format!("room {flags}"));
        self.ask(&format!("begin  'fireball' {name}"))
    }

    fn go_on(&mut self, keep: bool) -> Held {
        self.ask(if keep { "go 0" } else { "go 100" })
    }

    fn drop_the_book(&mut self) {
        self.0.tell("drop");
    }

    fn rest(&mut self) {
        self.0.tell(&format!("be mana {MOST}"));
    }

    fn take_a_book(&mut self) {
        self.0.tell(&format!("book {} {NEW}", SPELL.number()));
    }
}

// ---- The Rust server ----

enum Order {
    GoOn { keep: bool },
    DropTheBook,
}

/// All that a cast needs, and the way to whoever holds it.
struct Room {
    is_god: bool,
    /// By mistake, the caster is never told that the book is gone.
    is_stale: bool,
    is_magic_free: bool,
    world: World,
    hero: CharacterId,
    orc: CharacterId,
    elf: CharacterId,
    page: Option<Page>,
    has_book: bool,
    now: Held,
    held: Sender<Held>,
    orders: Receiver<Order>,
}

impl Room {
    /// Waits until it is told to go on, and whether they keep their concentration.
    fn hold(&mut self, at: At) -> bool {
        self.now.at = at;
        let _ = self.held.send(self.now.clone());
        self.now.at = At::Nowhere;
        loop {
            match self.orders.recv() {
                Ok(Order::DropTheBook) => self.has_book = false,
                Ok(Order::GoOn { keep }) => return keep,
                // Spock is done with this run.
                Err(_) => return false,
            }
        }
    }
}

impl Random for Room {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        if self.hold(At::Drawing) { from } else { to }
    }

    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("a cast draws from the other generator");
    }
}

impl Around for Room {
    fn find(&self, name: &[u8], _: Where) -> Option<Target<'static>> {
        match name {
            b"orc" => Some(Target::Character(self.orc)),
            b"elf" => Some(Target::Character(self.elf)),
            _ => None,
        }
    }

    fn myself(&self) -> CharacterId {
        self.hero
    }

    fn enemy(&self) -> Option<CharacterId> {
        None
    }

    fn aim(&self, _: CharacterId) -> Aim {
        Aim {
            attackers: 0,
            is_fair_game: true,
            is_a_greater_god: false,
            is_liquid: false,
            is_the_master: false,
        }
    }
}

impl View for Room {
    fn world(&self) -> &World {
        &self.world
    }

    fn rank(&self, _: CharacterId) -> Rank {
        Rank::default()
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

/// Only the one who casts reads.
impl Connections for Room {
    fn attention(&self, who: CharacterId) -> Attention {
        if who == self.hero {
            Attention::Reads
        } else {
            Attention::Away
        }
    }

    fn sees_colors(&self, _: CharacterId) -> bool {
        false
    }

    fn playing(&self) -> Vec<CharacterId> {
        vec![self.hero]
    }

    fn send(&mut self, _: CharacterId, text: &[u8]) {
        self.now.read += std::str::from_utf8(text).unwrap();
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        unreachable!("nobody has a program, and yet {what:?}");
    }

    fn log(&mut self, text: &[u8]) {
        unreachable!("{} is in the log", String::from_utf8_lossy(text));
    }
}

impl Scene for Room {
    fn random(&mut self) -> &mut impl Random {
        self
    }

    fn caster(&self) -> Caster {
        let mut classes = Classes::default();
        classes.set.0 = 1 << Class::Mage as u16;
        classes.levels.0[Class::Mage as usize] = 50;
        let can_read = self.page.is_some() && (self.has_book || self.is_stale);
        Caster {
            is_god: self.is_god,
            learner: Learner {
                classes,
                numbers: Numbers {
                    strength: Strength {
                        points: 15,
                        percent: 0,
                    },
                    intelligence: 15,
                    wisdom: 15,
                    dexterity: 15,
                    constitution: 15,
                    charisma: 15,
                    sex: Sex::Male as i8,
                    ..Numbers::default()
                },
                alignment: 0,
                race: 1,
            },
            has_skills: true,
            position: Position::Standing,
            mana: self.now.mana,
            is_charmed: false,
            is_a_gods: false,
            is_humanoid: true,
            hands_are_full: false,
            pages: can_read.then_some(SPELL).into_iter().collect(),
            silence: None,
            in_peace: false,
        }
    }

    fn known(&self, _: Skill) -> Known {
        Known(50)
    }

    fn is_dead(&self, who: CharacterId) -> bool {
        who == self.elf
    }

    fn is_magic_free(&self) -> bool {
        self.is_magic_free
    }

    fn classes_of(&self, _: CharacterId) -> ClassSet {
        ClassSet::default()
    }

    fn waits(&mut self, _: u8) {}

    fn works(&mut self, _: Art, _: Skill, _: Target, _: &[u8]) {
        self.now.works += 1;
        self.hold(At::InTheSpell);
    }

    fn takes_mana(&mut self, mana: i32) {
        self.now.mana -= mana;
    }

    fn reads_page(&mut self, _: Skill) {
        self.page = self.page.expect("the page that was read").read();
        self.now.uses = self.page.map_or(0, |page| page.0);
    }

    fn has_used(&mut self, _: Skill) {}
}

struct Rust {
    is_stale: bool,
    /// Between two casts. In one, the thread has it.
    room: Option<Room>,
    cast: Option<JoinHandle<Room>>,
    held: Receiver<Held>,
    orders: Sender<Order>,
}

impl Rust {
    fn new(is_stale: bool) -> Rust {
        Rust {
            is_stale,
            room: None,
            cast: None,
            held: channel().1,
            orders: channel().0,
        }
    }

    fn room(&mut self) -> &mut Room {
        self.room.as_mut().expect("nobody casts now")
    }

    /// Where the cast is held next, or how it has ended.
    fn next(&mut self) -> Held {
        if let Ok(held) = self.held.recv()
            && held.at != At::Nowhere
        {
            return held;
        }
        let cast = self.cast.take().expect("a cast");
        let mut room = cast.join().expect("a cast ends");
        let now = room.now.clone();
        room.now.read.clear();
        self.room = Some(room);
        now
    }
}

impl Server for Rust {
    fn enter(&mut self, is_god: bool, has_a_book: bool) {
        let mut world = World::new(definitions().clone());
        let room = world.find_room(RoomNumber(1)).unwrap();
        let [hero, orc, elf] = [(); 3].map(|()| {
            let somebody = world.new_monster(MONSTER, &mut Lowest).unwrap();
            let _ = world.enter(somebody, room).unwrap();
            somebody
        });
        let (held, to_us) = channel();
        let (orders, to_them) = channel();
        self.held = to_us;
        self.orders = orders;
        self.cast = None;
        self.room = Some(Room {
            is_god,
            is_stale: self.is_stale,
            is_magic_free: false,
            world,
            hero,
            orc,
            elf,
            page: None,
            has_book: false,
            now: Held {
                mana: MOST,
                ..Held::default()
            },
            held,
            orders: to_them,
        });
        if has_a_book {
            self.take_a_book();
        }
    }

    fn begin(&mut self, name: &str, is_magic_free: bool) -> Held {
        let mut room = self.room.take().expect("nobody casts now");
        room.is_magic_free = is_magic_free;
        room.now.works = 0;
        let line = format!(" 'fireball' {name}");
        self.cast = Some(std::thread::spawn(move || {
            cast(&mut room, Art::Magic, line.as_bytes());
            // It has ended.
            let _ = room.held.send(Held::default());
            room
        }));
        self.next()
    }

    fn go_on(&mut self, keep: bool) -> Held {
        self.orders.send(Order::GoOn { keep }).unwrap();
        self.next()
    }

    fn drop_the_book(&mut self) {
        self.orders.send(Order::DropTheBook).unwrap();
    }

    fn rest(&mut self) {
        self.room().now.mana = MOST;
    }

    fn take_a_book(&mut self) {
        let room = self.room();
        room.has_book = true;
        room.page = Some(Page(NEW));
        room.now.uses = NEW;
    }
}

// ---- What spock asks ----

struct Driver {
    server: Box<dyn Server>,
    is_god: bool,
    now: Held,
    holds: bool,
    /// Of the last cast.
    way: String,
    began_with_page: bool,
    end: Option<&'static str>,
    /// Mana and uses of the page when it began.
    before: (i32, i32),
    /// Mana and uses that it has cost.
    paid: (i32, i32),
}

impl Driver {
    fn reset(&mut self, has_a_book: bool) {
        self.server.enter(self.is_god, has_a_book);
        self.now = Held {
            mana: MOST,
            uses: if has_a_book { NEW } else { 0 },
            ..Held::default()
        };
        self.holds = has_a_book;
        self.way = "Free".to_owned();
        self.began_with_page = false;
        self.end = None;
        self.paid = (0, 0);
    }

    /// What has come of a step in a cast.
    fn is_now(&mut self, held: Held) {
        self.paid = (self.before.0 - held.mana, self.before.1 - held.uses);
        let ends = [
            ("You lost your concentration!", "Lost"),
            ("The magic fizzles", "Fizzled"),
            ("The magic fades away.", "Faded"),
        ];
        let said = ends.iter().find(|(text, _)| held.read.contains(text));
        self.end = match held.at {
            At::Nowhere => Some(said.map_or("Done", |(_, end)| *end)),
            _ => None,
        };
        self.now = held;
    }

    /// Whether the server does this step now.
    fn step(&mut self, action: &str, args: &Value) -> bool {
        let has_page = self.holds && self.now.uses > 0;
        match (action, self.now.at) {
            ("begin", At::Nowhere) => {
                let way = args[0].as_str().unwrap();
                let name = if way == "Dead" { "elf" } else { "orc" };
                let held = self.server.begin(name, way == "NoMagic");
                if held.read.contains("You can't summon enough energy") {
                    return false;
                }
                self.way = way.to_owned();
                self.began_with_page = has_page;
                self.before = (self.now.mana, self.now.uses);
                self.is_now(held);
            }
            ("concentrate", At::Drawing) => {
                let held = self.server.go_on(args[0].as_bool().unwrap());
                self.is_now(held);
            }
            ("lose_the_book", At::InTheSpell) if self.holds => {
                self.server.drop_the_book();
                self.holds = false;
            }
            ("finish", At::InTheSpell) => {
                let held = self.server.go_on(true);
                self.is_now(held);
            }
            ("rest", At::Nowhere) if self.now.mana < MOST => {
                self.server.rest();
                self.now.mana = MOST;
            }
            ("take_a_book", At::Nowhere) if !has_page => {
                self.server.take_a_book();
                self.holds = true;
                self.now.uses = NEW;
            }
            _ => return false,
        }
        true
    }

    fn state(&self) -> Value {
        json!({
            "stage": match self.now.at {
                At::Nowhere => "Quiet",
                At::Drawing => "Concentrating",
                At::InTheSpell => "Working",
            },
            "way": self.way,
            "mana": self.now.mana,
            "page": (self.now.uses > 0).then_some(self.now.uses),
            "holds": self.holds,
            "began_with_page": self.began_with_page,
            "end": self.end,
            "works": self.now.works,
            "paid_mana": self.paid.0,
            "paid_pages": self.paid.1,
        })
    }
}

fn main() {
    let modes: Vec<String> = std::env::args().skip(1).collect();
    let server: Box<dyn Server> = match modes[0].as_str() {
        "--cpp" => {
            let program = std::env::var_os("CASTING").expect("CASTING names the C++ program");
            Box::new(Cpp(Program::new(Path::new(&program))))
        }
        "--rust" => Box::new(Rust::new(false)),
        "--stale-book" => Box::new(Rust::new(true)),
        other => panic!("no such mode: {other}"),
    };
    let mut driver = Driver {
        server,
        is_god: modes.iter().any(|mode| mode == "--god"),
        now: Held::default(),
        holds: false,
        way: String::new(),
        began_with_page: false,
        end: None,
        before: (0, 0),
        paid: (0, 0),
    };
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let done = match request["op"].as_str() {
            Some("reset") => {
                driver.reset(request["seed"].as_u64().unwrap().is_multiple_of(2));
                true
            }
            Some("step") => {
                let action = request["action"].as_str().unwrap();
                let action = action.strip_prefix("Caster::").unwrap_or(action);
                driver.step(action, &request["args"])
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        let outcome = if done { "took" } else { "refused" };
        println!("{}", json!({"outcome": outcome, "state": driver.state()}));
        std::io::stdout().flush().unwrap();
    }
}
