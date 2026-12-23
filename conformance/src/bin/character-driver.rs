//! Lets `spock test` play one character on the real server: the driver for the tests in
//! spec/character.spock. Spock chooses each step from the model, and compares the state this
//! program reports with the model's.
//!
//! What it reports is what can be seen from outside: the save, what a god's `stat` says of the
//! character in the world, what each connection was told last, what another player got, and
//! whether there is a corpse. What cannot be seen is left out: what the server has read for a
//! connection, and the bank account and password of a character in the world. This program never
//! works out what the server should have done.
//!
//! One gold of the model is [`GOLD`] coins. The one `items` is a relic, and `exp` is there when the
//! character has the experience of its last life.

use std::fs;
use std::io::{BufRead, ErrorKind, Write};
use std::path::Path;
use std::time::Duration;

use conformance::compile::Build;
use conformance::playable::{character, named, now, opens};
use conformance::save::{Object, Save};
use conformance::server::{Client, Server, World, tail};
use ephyra::Source;
use serde_json::{Value, json};
use tw::runtime::{DirLock, Use, prepare};

const OWNER: &str = "propowner";
/// A mortal who gets what the owner loses, raises them, and has something to auction.
const PRIEST: &str = "propxpriest";
const GOD: &str = "propxgod";
const PASSWORDS: [&str; 2] = ["rose", "lily"];
/// Where the corpses of players go (RM_MORGUE_HOLDING). Everybody is here.
const MORGUE: i32 = 3032;
/// SPELL_RESURRECTION, which a cleric has.
const RESURRECTION: usize = 102;
/// Poseidon, who kills anybody that a god wants to die in a fight, which costs experience.
const KILLER: (i32, &str) = (546, "poseidon");
const GOLD: i32 = 1_000_000;
const EXP: i32 = 100_000_000;
/// Daggers, one for each auction: more than there are steps in a run.
const DAGGERS: i16 = 20;
/// Microseconds. An auction ends 240 pulses after the last bid, by itself, which the model does
/// not know. That is far longer than a run at this speed.
const PULSE: u32 = 40_000;
const PATIENCE: Duration = Duration::from_secs(20);
/// What `stat` says when the character is not in the world: nothing, or something of the corpse.
const NOBODY: [&str; 2] = ["No mobile or object by that name", "Object name: ["];
/// What the server says when it cannot read a save.
const UNREADABLE: &str = "file cannot be read";

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Closed,
    AtPassword { takes_over: bool },
    AtMenu,
    Playing,
}

struct Connection {
    client: Client,
    stage: Stage,
    wrong: usize,
}

struct Game {
    world: &'static World,
    server: Option<Server<'static>>,
    god: Client,
    priest: Client,
    connections: [Option<Connection>; 2],
    /// The experience that the owner's last life began with.
    exp: i32,
    /// A character that was made here: it has nothing to lose in a death.
    new: bool,
    /// How many items a new character is given.
    outfit: usize,
}

/// Something carried.
fn carried(name: &str, kind: u8, ident: i16) -> Object {
    Object {
        vnum: 8,
        type_flag: kind,
        wear_flags: 1,
        weight: 1,
        durability: 100,
        name: name.into(),
        short: format!("a {name}").into(),
        description: format!("A {name} lies here.").into(),
        position: -1,
        ident,
        ..Object::default()
    }
}

/// Let people fight in the morgue, in the server's own copy of the world.
fn allow_fights(world: &World) {
    let path = world.lib().join("tinyworld.wld");
    let mut text = fs::read(&path).unwrap();
    let find =
        |text: &[u8], what: &str| text.windows(what.len()).position(|w| w == what.as_bytes());
    let room = find(&text, &format!("\n#{MORGUE}\n")).expect("the morgue");
    let flags = room + find(&text[room..], " 4632 0\n").expect("its flags");
    text[flags..][..5].copy_from_slice(b" 4616"); // without PEACEFUL, 16
    fs::write(path, text).unwrap();
}

/// One of the three: level 40, in the morgue, with nothing but their skills.
fn person(world: &World, name: &str, change: impl FnOnce(&mut Save)) {
    let mut save = named(character(&mut Source::new(1, 30)), name);
    save.password = conformance::playable::hash(PASSWORDS[0]);
    save.home = MORGUE;
    save.logon = now();
    save.objects.clear();
    save.affects.clear();
    save.aliases.clear();
    save.flags = 0;
    save.channels = 0; // deaf to nothing, so also not to the auction
    save.wimpy = 0;
    save.abilities = [18; 7];
    save.abilities[1] = 0;
    save.level = [0; 16];
    save.points.gold = 0;
    save.points.bank = 0;
    save.points.max_mana = 5_000;
    save.points.mana = 5_000;
    save.points.max_hit = 3_000;
    save.points.hit = 3_000;
    save.conditions = [0, 24, 24];
    change(&mut save);
    save.max_level = save.level;
    fs::write(world.save_path(name), save.encode()).unwrap();
}

fn start(world: &'static World) -> (Server<'static>, Client, Client) {
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let enter = |name| {
        let mut client = server.connect();
        client.log_in(name, PASSWORDS[0]);
        client.enter_game();
        client
    };
    let (mut god, priest) = (enter(GOD), enter(PRIEST));
    // To bid with. A god comes into the game with little.
    god.send(format!("@set gold {GOD} {}", 5 * GOLD));
    wait_a_turn(&mut god);
    (server, god, priest)
}

/// Send a line, and tell which of the answers came.
fn ask(client: &mut Client, line: &str, answers: &[&str]) -> usize {
    client.send(line);
    hear(client, answers).unwrap_or_else(|| {
        let said = tail(&client.transcript(), 25);
        panic!("no answer to {line:?}, but:\n{said}")
    })
}

/// None when the server closes the connection.
fn hear(client: &mut Client, answers: &[&str]) -> Option<usize> {
    let heard = client.wait_for(answers, PATIENCE).map(|(i, _)| i);
    assert!(
        heard.is_some() || client.closed,
        "none of {answers:?}, but:\n{}",
        tail(&client.transcript(), 25)
    );
    heard
}

/// Let the server take note of what others did.
fn wait_a_turn(client: &mut Client) {
    for _ in 0..2 {
        ask(client, "save", &["Saving."]);
    }
}

impl Game {
    fn new() -> Game {
        let world: &'static World = Box::leak(Box::new(World::new("character")));
        allow_fights(world);
        person(world, OWNER, |save| {
            save.level[2] = 40;
            save.points.gold = GOLD;
            save.points.exp = EXP;
            save.points.max_hit = 10;
            save.points.hit = 10;
            save.objects = vec![carried("relic", 12, 1)];
        });
        person(world, PRIEST, |save| {
            save.class = 2;
            save.level[1] = 40;
            save.skills = vec![(0, 0); RESURRECTION + 1];
            save.skills[RESURRECTION] = (90, 0);
            save.points.gold = GOLD / 2; // the gods ask a price for each resurrection
            save.objects = (1..=DAGGERS).map(|i| carried("dagger", 5, i)).collect();
        });
        person(world, GOD, |save| {
            save.trust = 9;
            save.god_info = [1, -1]; // position, and every command group
            save.class = 0x7ff;
            save.level[..11].fill(40);
        });
        let (server, god, priest) = start(world);
        Game {
            world,
            server: Some(server),
            god,
            priest,
            connections: [None, None],
            exp: EXP,
            new: false,
            outfit: 0,
        }
    }

    // ---- What there is to see ----

    fn save_of(&self, name: &str) -> Option<Save> {
        match fs::read(self.world.save_path(name)) {
            Ok(bytes) => Some(Save::decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"))),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => panic!("{name}: {e}"),
        }
    }

    fn things(&self, gold: i32, exp: i64, items: usize) -> Value {
        json!({
            "gold": gold / GOLD,
            "exp": i32::from(exp == i64::from(self.exp)),
            "items": items,
        })
    }

    fn stage(&self, c: usize) -> Stage {
        self.connections[c]
            .as_ref()
            .map_or(Stage::Closed, |c| c.stage)
    }

    /// The gold, the experience and the number of items of the character in the world, if there
    /// is one.
    fn stat(&mut self) -> Option<(i32, i64, usize)> {
        const PAGER: &str = "*** Press return to continue / Any other key to exit ***";
        let mut text = String::new();
        self.god.send(format!("stat {OWNER}"));
        loop {
            let seen = self.god.wait_for(
                &[&[PAGER, "Carried items: "], &NOBODY[..]].concat(),
                PATIENCE,
            );
            let (i, seen) = seen.unwrap_or_else(|| {
                panic!("stat:\n{}", tail(&self.god.transcript(), 40));
            });
            text += &seen;
            match i {
                0 => self.god.send(""),
                _ => break,
            }
        }
        // Out of the pager, if there is another page.
        self.god.send("zzz");
        self.god.send("save");
        text += &self.god.expect("Saving.");
        let number = |after: &str| -> Option<i64> {
            let rest = text.split_once(after)?.1;
            let end = rest.find(|c: char| !c.is_ascii_digit() && c != '-')?;
            rest[..end].parse().ok()
        };
        match (
            number("Coins: ["),
            number("Exp: ["),
            number("Carried items: "),
        ) {
            (Some(gold), Some(exp), Some(items)) => Some((gold as i32, exp, items as usize)),
            (None, None, None) => None,
            _ => panic!("half an answer to stat:\n{text}"),
        }
    }

    fn sees_a_corpse(&mut self) -> bool {
        self.priest.send("look");
        self.priest.send("save");
        self.priest.expect("Saving.").contains("The corpse of")
    }

    fn state(&mut self) -> Value {
        // The save is made after it is announced, and before the next command.
        ask(&mut self.priest, "save", &["Saving."]);
        let corpse = self.sees_a_corpse();
        let priest = self.save_of(PRIEST).expect("the priest's save");
        let relics = |save: &Save| save.objects.iter().filter(|o| o.name == b"relic").count();
        let body = self.stat();
        let body = body.map(|(gold, exp, items)| self.things(gold, exp, items - self.outfit));
        let save = self.save_of(OWNER);
        let account = save.as_ref().map(|save| {
            let known = PASSWORDS.iter().find(|p| opens(p, &save.password));
            json!({
                "bank": save.points.bank / GOLD,
                "password": known.expect("one of the two passwords"),
            })
        });
        let has =
            save.map(|save| self.things(save.points.gold, save.points.exp.into(), relics(&save)));
        let stages = [0, 1].map(|c| match self.stage(c) {
            Stage::Closed => json!("Closed"),
            Stage::AtPassword { takes_over } => json!({"AtPassword": {"takes_over": takes_over}}),
            Stage::AtMenu => json!("AtMenu"),
            Stage::Playing => json!("Playing"),
        });
        json!({
            "save": some(has),
            "account": some(account),
            "body": some(body),
            "stage": {"you": stages[0], "other": stages[1]},
            "others": [priest.points.gold / GOLD, relics(&priest)],
            "corpse": corpse,
        })
    }

    // ---- The steps ----

    /// Take a step. False when the server refused it, or when there was nothing to try.
    /// None when this program cannot take it.
    fn step(&mut self, action: &str, args: &[Value]) -> Option<bool> {
        let c = usize::from(args.first().and_then(Value::as_str) == Some("other"));
        let password = args.last().and_then(Value::as_str).unwrap_or_default();
        let stage = self.stage(c);
        let player = [0, 1]
            .into_iter()
            .find(|c| self.stage(*c) == Stage::Playing);
        let took = match action {
            "type_name" => stage == Stage::Closed && self.type_name(c),
            "type_password" => {
                let Stage::AtPassword { .. } = stage else {
                    return Some(false);
                };
                return self.type_password(c, password);
            }
            "enter" => stage == Stage::AtMenu && self.enter(c),
            "change_password" if stage == Stage::AtMenu => {
                let client = self.client(c);
                ask(client, "4", &["Enter a new password: "]);
                ask(client, password, &["retype password: "]);
                ask(client, password, &["Pick one: "]);
                true
            }
            "delete" if stage == Stage::AtMenu => {
                let client = self.client(c);
                ask(client, "5", &["Do you really wish"]);
                client.send("y");
                self.closed(c);
                true
            }
            "make" => {
                let closed = [0, 1].iter().all(|c| self.stage(*c) == Stage::Closed);
                closed && self.save_of(OWNER).is_none() && self.make(c, password)
            }
            "drop_line" if stage != Stage::Closed => {
                if stage == Stage::AtMenu {
                    self.client(c).send("0");
                    self.closed(c);
                } else {
                    self.client(c).hang_up();
                    self.connections[c] = None;
                    wait_a_turn(&mut self.god);
                }
                true
            }
            "quit" if stage == Stage::Playing => {
                let left = ask(self.client(c), "quit", &["Pick one: ", "Wait till you"]) == 0;
                if left {
                    self.set(c, Stage::AtMenu);
                }
                left
            }
            "die" => return self.die(player),
            "crash" => {
                self.crash();
                true
            }
            "save_in_play" => player.is_some_and(|c| {
                ask(self.client(c), "save", &["Saving."]);
                ask(self.client(c), "save", &["Saving."]);
                true
            }),
            "give_gold" => player.is_some_and(|c| {
                let line = format!("give {GOLD} coins {PRIEST}");
                ask(self.client(c), &line, &["Ok.", "that many coins"]) == 0
            }),
            "give_items" => player.is_some_and(|c| {
                let line = format!("give relic {PRIEST}");
                ask(self.client(c), &line, &["You give", "You do not seem"]) == 0
            }),
            // A body that a god loaded could get something too, which the model leaves out.
            "get_gold" | "get_items" if player.is_none() => false,
            "get_gold" => {
                let line = format!("give {GOLD} coins {OWNER}");
                ask(&mut self.priest, &line, &["Ok.", "that many coins"]) == 0
            }
            "get_items" => {
                let line = format!("give relic {OWNER}");
                ask(&mut self.priest, &line, &["You give", "You do not seem"]) == 0
            }
            "bid" => player.is_some_and(|c| self.bid(c)),
            "outbid" => {
                let line = format!("auction bid {}", GOLD + 100);
                let answers = ["A bid of", "isn't anything being auctioned"];
                let more = ask(&mut self.god, &line, &answers) == 0;
                if more {
                    // The god has their own gold back, and the dagger.
                    ask(
                        &mut self.god,
                        "auction stop",
                        &["Your money has been returned"],
                    );
                }
                more
            }
            "resurrect" => self.resurrect(),
            "chpwd" => {
                // It says nothing when it is done.
                self.god.send(format!("chpwd {OWNER} {password}"));
                let answers = ["They're in the game", "No such player", "Saving."];
                ask(&mut self.god, "save", &answers) == 2 || {
                    self.god.expect("Saving.");
                    false
                }
            }
            "load_player" => {
                let line = format!("load player {OWNER}");
                let answers = [
                    "out of the smoke steps",
                    "already playing",
                    "No player by that name",
                    "at the menu",
                ];
                ask(&mut self.god, &line, &answers) == 0
            }
            // Steps for which the connection is not at the right place.
            "change_password" | "delete" | "drop_line" | "quit" => false,
            _ => return None,
        };
        Some(took)
    }

    fn client(&mut self, c: usize) -> &mut Client {
        &mut self.connections[c].as_mut().unwrap().client
    }

    fn set(&mut self, c: usize, stage: Stage) {
        self.connections[c].as_mut().unwrap().stage = stage;
    }

    /// The server is about to close this connection.
    fn closed(&mut self, c: usize) {
        assert_eq!(hear(self.client(c), &["\0"]), None);
        self.connections[c] = None;
    }

    fn type_name(&mut self, c: usize) -> bool {
        let mut client = self.server.as_ref().unwrap().connect();
        let answers = ["Password: ", "Enter Password:", "(Y/N)? "];
        let answer = ask(&mut client, OWNER, &answers);
        if answer == 2 {
            client.hang_up();
            wait_a_turn(&mut self.god);
            return false;
        }
        let takes_over = answer == 1;
        self.connections[c] = Some(Connection {
            client,
            stage: Stage::AtPassword { takes_over },
            wrong: 0,
        });
        true
    }

    fn type_password(&mut self, c: usize, password: &str) -> Option<bool> {
        // After the third wrong one the server hangs up, which is in spec/login/Login.tla.
        if self.connections[c].as_ref().unwrap().wrong == 2 {
            return None;
        }
        let client = self.client(c);
        client.send(password);
        match hear(
            client,
            &["Reconnecting.", "PRESS RETURN: ", "Wrong password."],
        ) {
            Some(0) => self.set(c, Stage::Playing),
            Some(1) => {
                ask(client, "", &["Pick one: "]);
                self.set(c, Stage::AtMenu);
            }
            Some(_) => {
                client.expect("Password: ");
                self.connections[c].as_mut().unwrap().wrong += 1;
            }
            None => self.connections[c] = None,
        }
        // Whoever was taken over has been hung up on.
        let other = 1 - c;
        let let_in = matches!(self.stage(c), Stage::Playing | Stage::AtMenu);
        if let_in && self.stage(other) != Stage::Closed {
            wait_a_turn(&mut self.god);
            if !self.client(other).is_open(Duration::from_millis(100)) {
                self.connections[other] = None;
            }
        }
        Some(true)
    }

    fn enter(&mut self, c: usize) -> bool {
        let client = self.client(c);
        client.send("1");
        client.send("save");
        match hear(client, &["Saving.", UNREADABLE]) {
            Some(0) => {
                self.set(c, Stage::Playing);
                if self.new {
                    // A new character does not come to the morgue by itself.
                    self.god.send(format!("transfer {OWNER}"));
                    wait_a_turn(&mut self.god);
                    if self.outfit == 0 {
                        self.outfit = self.stat().map_or(0, |(_, _, items)| items);
                    }
                }
            }
            Some(_) => self.closed(c),
            None => self.connections[c] = None,
        }
        true
    }

    fn make(&mut self, c: usize, password: &str) -> bool {
        let mut client = self.server.as_ref().unwrap().connect();
        client.create(OWNER, password);
        self.connections[c] = Some(Connection {
            client,
            stage: Stage::AtMenu,
            wrong: 0,
        });
        self.exp = self.save_of(OWNER).expect("the new save").points.exp;
        self.new = true;
        self.outfit = 0;
        true
    }

    fn die(&mut self, player: Option<usize>) -> Option<bool> {
        let Some(c) = player else {
            return Some(false);
        };
        if self.new {
            return None;
        }
        // The model has no second death before the resurrection.
        let alive = self.stat().map(|(_, exp, _)| exp);
        if alive != Some(self.exp.into()) || self.sees_a_corpse() {
            return Some(false);
        }
        let (number, killer) = KILLER;
        ask(
            &mut self.god,
            &format!("load mobile {number}"),
            &["You load"],
        );
        ask(
            &mut self.god,
            &format!("force {killer} hit {OWNER}"),
            &["Ok."],
        );
        self.client(c).expect("Pick one: ");
        self.set(c, Stage::AtMenu);
        ask(&mut self.god, &format!("purge {killer}"), &["Ok."]);
        self.priest.send("get all corpse");
        wait_a_turn(&mut self.priest);
        Some(true)
    }

    fn crash(&mut self) {
        let mut server = self.server.take().unwrap();
        server.signal(libc::SIGSEGV);
        server.wait(PATIENCE).expect("the server ends");
        drop(server);
        // `tw serve` puts the saves of the crash in their place before it starts a server.
        let (lib, root) = (self.world.lib(), &self.world.root);
        let _lock = DirLock::acquire(root).unwrap();
        prepare(&lib, root, Use::Serve).unwrap();
        let (server, god, priest) = start(self.world);
        self.server = Some(server);
        self.god = god;
        self.priest = priest;
        self.connections = [None, None];
    }

    fn bid(&mut self, c: usize) -> bool {
        let line = format!("auction dagger {}", GOLD - 100);
        let answers = ["A new item has been received", "One auction at a time"];
        if ask(&mut self.priest, &line, &answers) == 1 {
            return false;
        }
        let line = format!("auction bid {GOLD}");
        let bid = ask(self.client(c), &line, &["A bid of", "that much money"]) == 0;
        if !bid {
            ask(&mut self.god, "auction stop", &["Item confiscated"]);
        }
        bid
    }

    /// One try in ten fails, because no skill counts for more than 90.
    fn resurrect(&mut self) -> bool {
        let line = format!("cast 'resurrection' {OWNER}");
        let answers = [
            "You lost your concentration",
            "You collapse from the effort",
            "Nothing here by that name",
            "The gods like him dead",
        ];
        let answer = loop {
            match ask(&mut self.priest, &line, &answers) {
                0 => {}
                answer => break answer,
            }
        };
        if answer == 1 {
            ask(&mut self.god, &format!("restore {PRIEST}"), &["Done."]);
            self.priest.expect("You have been fully healed");
        }
        answer == 1
    }

    fn end(mut self) {
        self.server = None;
        let _ = fs::remove_dir_all(Path::new(&self.world.root));
    }
}

/// An `Option` as spock writes it.
fn some(value: Option<Value>) -> Value {
    value.map_or(json!("None"), |value| json!({"Some": value}))
}

fn main() {
    let mut game: Option<Game> = None;
    for line in std::io::stdin().lock().lines() {
        let request: Value = serde_json::from_str(&line.unwrap()).expect("a JSON line");
        let answer = match request["op"].as_str() {
            Some("reset") => {
                if let Some(game) = game.take() {
                    game.end();
                }
                json!({"state": game.insert(Game::new()).state()})
            }
            Some("step") => {
                let game = game.as_mut().expect("a reset first");
                let action = request["action"].as_str().unwrap();
                let action = action.rsplit("::").next().unwrap();
                let args = request["args"].as_array().cloned().unwrap_or_default();
                let outcome = match game.step(action, &args) {
                    Some(true) => "took",
                    Some(false) => "refused",
                    None => "unsupported",
                };
                json!({"outcome": outcome, "state": game.state()})
            }
            Some("quit") => break,
            _ => panic!("no such request: {request}"),
        };
        println!("{answer}");
        std::io::stdout().flush().unwrap();
    }
    if let Some(game) = game {
        game.end();
    }
}
