//! Who follows whom, groups and charm, on a running C++ server.

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use conformance::compile::{Build, driver};
use conformance::following::{AFF_GROUP, PLR_AFK, PLR_ECHO, PLR_NOSHOUT, PLR_NOTELL};
use conformance::land::{Character, Land, Own, Room};
use conformance::movement::flag::{
    ACT_IMMORTAL, ACT_ISNPC, AFF_CHARM, AFF_DETECT_INVISIBLE, AFF_HIDE, AFF_INVISIBLE, PLR_STEALTH,
};
use conformance::server::{self, Client, QUICK, World, tail};
use conformance::spock::{agrees, differs};
use conformance::telling::{Company, Does, Event, Magic, Ours, PLR_COLOR, Say, Scene, Server};
use ephyra::Source;
use game::commands::Command;
use game::world::text::Text;

use crate::game::{GOD, enter, god, new_reports, person, shown};
use crate::shapes::takes_shape;
use crate::sweep::{QUIET_ROOM, commands, edit, quiet_world, report};
use crate::{cover, reaches, side_by_side, spock_test};

/// `AFF_SILENCE`, and `SILENCE` of a room.
const AFF_SILENCE: i64 = 1 << 21;
const SILENCE: i64 = 1 << 10;
const ACT_AGGRESSIVE: i64 = 1 << 5;

const MASTER: &str = "propmaster";
const OTHER: &str = "propother";
/// It is charmed as soon as it is made, and obeys whom it follows.
const HOUND: i32 = 544;
const CHARMED: u32 = 1 << 22;
/// A club, which the hound carries.
const CLUB: i32 = 3023;

fn stage(label: &str) -> World {
    let world = quiet_world(label);
    edit(&world, "tinyworld.mob", HOUND, |_| {
        format!(
            "#{HOUND}\nhound~\na hound~\nA hound is here.\n~\nNobody looks at it.\n~\n\
             2 {CHARMED} 0 A 1\n40 20 -30 30000 1d1+0\n-1 0 1 0\n8 8 1 0 0 0\n"
        )
    });
    god(&world);
    player_of_forty(&world, MASTER);
    world
}

/// Somebody of all classes, whom nothing here kills.
fn player_of_forty(world: &World, name: &str) {
    person(world, name, |save| {
        save.class = 0x7ff;
        save.level = [0; 16];
        save.level[..11].fill(40);
        save.max_level = save.level;
        save.points.max_hit = 30_000;
        save.points.hit = 30_000;
        save.points.max_mana = 5_000;
        save.points.mana = 5_000;
        save.wimpy = 0;
        save.flags = 1 << 9; // PLR_ECHO: `say` shows the speaker the words
        save.conditions = [0, 24, 24];
        save.talks.fill(100);
        save.aliases.clear();
    });
}

/// A server with a master, their hound, and a god who brings the hound.
struct Kennel<'w> {
    server: server::Server<'w>,
    god: Client,
    master: Client,
    marks: usize,
}

enum Heard {
    /// The hound did as it was told, or what it could do of it. What the master then read.
    Obeyed {
        harmed: bool,
        seen: String,
    },
    /// There is no hound here that obeys.
    Nobody(String),
    Down(String),
}

impl<'w> Kennel<'w> {
    fn new(world: &'w World) -> Kennel<'w> {
        let mut server = world.launch(Build::Sanitize, |command| {
            World::hurry(command, QUICK);
            world.watch(command, Build::Sanitize);
            command.env(
                "ASAN_OPTIONS",
                "halt_on_error=1:abort_on_error=0:exitcode=99:detect_leaks=0:handle_segv=2:\
                 handle_sigbus=2:handle_sigfpe=2:handle_sigill=2",
            );
        });
        assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
        let [god, master] = [GOD, MASTER].map(|name| enter(&server, name));
        let mut kennel = Kennel {
            server,
            god,
            master,
            marks: 0,
        };
        kennel.bring_a_hound();
        kennel
    }

    fn bring_a_hound(&mut self) {
        for command in [
            "purge hound".to_owned(),
            format!("goto {QUIET_ROOM}"),
            "purge hound".to_owned(),
            format!("trans {MASTER}"),
            format!("load mob {HOUND}"),
            format!("force hound follow {MASTER}"),
            format!("load obj {CLUB}"),
            "give club hound".to_owned(),
        ] {
            shown(&mut self.god, &command);
        }
    }

    fn order(&mut self, line: &str) -> Heard {
        self.marks += 1;
        let [before, after, end] =
            ["before", "after", "end"].map(|word| format!("{word}{}.", self.marks));
        self.master.send(format!(
            "wake\nstand\norder hound wake\norder hound stand\nsay {before}\norder hound {line}\n\
             say {after}\nrest\nstand\nsay {end}"
        ));
        let Some((_, seen)) = self.master.wait_for(&[&end], Duration::from_secs(20)) else {
            let ended = self.server.wait(Duration::from_secs(5));
            let log = self.server.world.log();
            return Heard::Down(match ended {
                Some(status) => report(&log, &status.to_string()),
                None => format!("no answer: {}", tail(&self.master.transcript(), 6)),
            });
        };
        let from = seen.find(&before).map_or(0, |at| at + before.len());
        let to = seen.find(&after).unwrap_or(from);
        let (answer, then) = (&seen[from..to.max(from)], &seen[to.max(from)..]);
        if !answer.contains("Ok.") {
            return Heard::Nobody(answer.to_owned());
        }
        Heard::Obeyed {
            harmed: then.contains("Rest while fighting"),
            seen: answer.to_owned(),
        }
    }
}

/// The commands that do something to somebody else, or change whom one follows and who one is. One
/// alphabet of them is enough: `hit` for `kill`, and so on.
const REACHING: [&str; 77] = [
    "adrenalize",
    "assist",
    "backstab",
    "bash",
    "befriend",
    "berserk",
    "bind",
    "blast",
    "breath",
    "canibalize",
    "cast",
    "charge",
    "chameleon",
    "circle",
    "combust",
    "constrict",
    "contract",
    "disarm",
    "dismount",
    "divert",
    "doorbash",
    "drain",
    "ego",
    "farlook",
    "feint",
    "fiddle",
    "fire",
    "flail",
    "flee",
    "follow",
    "gattack",
    "ggate",
    "give",
    "gouge",
    "group",
    "guard",
    "hit",
    "hrescue",
    "hypnotize",
    "judge",
    "junk",
    "kick",
    "kill",
    "layhands",
    "leave",
    "leeches",
    "levitate",
    "lose",
    "melt",
    "meteor",
    "mkick",
    "mount",
    "mpforce",
    "mpkill",
    "order",
    "phantkiller",
    "pulse",
    "push",
    "quit",
    "recite",
    "rent",
    "rescue",
    "return",
    "ride",
    "scatter",
    "shadow",
    "shift",
    "sing",
    "spunch",
    "steal",
    "stun",
    "taunt",
    "throw",
    "trip",
    "use",
    "warcry",
    "whisper",
];

/// What a master can tell a hound to do with one of them.
fn orders(command: &str) -> [String; 3] {
    ["", MASTER, &format!("club {MASTER}")].map(|after| format!("{command} {after}"))
}

/// Whatever such a thing somebody under a charm is told to do, the server goes on, and their master
/// is not attacked by them.
///
/// This is one monster, which can neither cast nor fight as somebody of a class, with a club in its
/// inventory: so a command that asks for a skill goes no further than that. All commands but those of
/// groups, with five arguments each, were tried once with the same monster: 2,860 orders.
#[test]
fn no_order_ends_the_server_or_harms_who_gives_it() {
    let known: Vec<String> = commands().into_iter().map(|entry| entry.name).collect();
    let unknown = REACHING
        .iter()
        .filter(|name| !known.iter().any(|is| is == *name));
    assert_eq!(unknown.collect::<Vec<_>>(), [&""; 0]);
    let findings = Mutex::new(Vec::new());
    let found = |what: String| findings.lock().unwrap().push(what);
    let part = |commands: &[&str]| {
        let mut orders: Vec<String> = commands.iter().flat_map(|name| orders(name)).collect();
        orders.reverse();
        // Each round ends with an order that ended the server, or with the last one.
        while !orders.is_empty() {
            let world = stage("orders");
            let mut kennel = Kennel::new(&world);
            let mut is_new = true;
            while let Some(line) = orders.pop() {
                match kennel.order(&line) {
                    Heard::Obeyed { harmed: false, .. } => is_new = false,
                    Heard::Obeyed { harmed: true, seen } => {
                        found(format!("{line}: harmed: {}", tail(&seen, 3)));
                        kennel.bring_a_hound();
                        is_new = true;
                    }
                    // The one before was told to go.
                    Heard::Nobody(_) if !is_new => {
                        kennel.bring_a_hound();
                        orders.push(line);
                        is_new = true;
                    }
                    Heard::Nobody(seen) => found(format!("{line}: nobody obeys: {seen}")),
                    Heard::Down(what) => {
                        found(format!("{line}: {what}"));
                        break;
                    }
                }
            }
            drop(kennel);
            new_reports(&world).into_iter().for_each(found);
            world.delete();
        }
    };
    let parts = REACHING.chunks(REACHING.len().div_ceil(4));
    side_by_side(
        parts
            .map(|names| Box::new(|| part(names)) as Box<_>)
            .collect(),
    );
    let findings = findings.into_inner().unwrap();
    assert!(findings.is_empty(), "{}", findings.join("\n"));
}

/// Somebody who may not attack a player can tell a hound to do it. Whether it should be so is for
/// the owner to say: this says how it is.
#[test]
fn a_hound_attacks_whom_its_master_may_not() {
    let world = stage("a hound of a player");
    player_of_forty(&world, OTHER);
    let mut kennel = Kennel::new(&world);
    let _other = enter(&kennel.server, OTHER);
    shown(&mut kennel.god, &format!("trans {OTHER}"));
    let refused = shown(&mut kennel.master, &format!("kill {OTHER}"));
    assert!(refused.contains("you can not hit that player"), "{refused}");
    let ordered = shown(&mut kennel.master, &format!("order hound kill {OTHER}"));
    assert!(ordered.contains("Ok."), "{ordered}");
    let room = shown(&mut kennel.god, "look");
    assert!(
        room.contains("hound") && room.contains("fighting Propother"),
        "{room}"
    );
    drop(kennel);
    assert_eq!(new_reports(&world), [""; 0]);
    world.delete();
}

// ---- Both servers, command by command ------------------------------------------------------

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("telling", Build::Normal))
}

/// The words that mean somebody, and what others read of them.
const PEOPLE: [(&str, &str); 7] = [
    ("ann", "Ann"),
    ("ben", "Ben"),
    ("cat", "Cat"),
    ("rat brown", "a brown rat"),
    ("rat grey", "a grey rat"),
    ("wolf follower", "the $CRwolf$CN"),
    ("dan", "Dan"),
];
/// The first who is a monster, if they are not in the shape of one.
const RAT: usize = 3;

const STANDING: i64 = 8;

/// Whoever has 2,000,000 gets no more from others.
const GOLD: [i32; 8] = [0, 7, 100, 1_000, 600_000, 1_999_999, 2_000_000, 2_000_100];

fn some_of(g: &mut Source, flags: &[(i64, f64)]) -> i64 {
    let of = |(flag, likely): &(i64, f64)| if g.bool_with(*likely) { *flag } else { 0 };
    flags.iter().map(of).sum()
}

fn some_character(g: &mut Source, n: usize, rooms: usize) -> Character {
    let monster = n >= RAT;
    let (words, name) = PEOPLE[n];
    Character {
        room: Some(match g.bool_with(0.8) {
            true => 0,
            false => g.int(0..=rooms - 1),
        }),
        words: words.into(),
        name: name.into(),
        body: match monster {
            true => ACT_ISNPC | some_of(g, &[(ACT_IMMORTAL, 0.1), (ACT_AGGRESSIVE, 0.2)]),
            false => 0,
        },
        flags: match monster {
            true => 0,
            false => some_of(
                g,
                &[
                    (PLR_ECHO, 0.4),
                    (PLR_COLOR, 0.2),
                    (PLR_AFK, 0.15),
                    (PLR_NOTELL, 0.1),
                    (PLR_NOSHOUT, 0.1),
                    (PLR_STEALTH, 0.1),
                ],
            ),
        },
        affected: some_of(
            g,
            &[
                (AFF_CHARM, if monster { 0.7 } else { 0.05 }),
                (AFF_GROUP, 0.4),
                (AFF_INVISIBLE, 0.1),
                (AFF_DETECT_INVISIBLE, 0.3),
                (AFF_HIDE, if monster { 0.1 } else { 0.0 }),
                (AFF_SILENCE, 0.05),
            ],
        ),
        trust: match monster || g.bool_with(0.8) {
            true => 0,
            false => *g.pick(&[1, 2, 8, 9]),
        },
        level: *g.pick(&[1, 40, 71]),
        position: match g.bool_with(0.85) {
            true => STANDING,
            false => g.int(4..=8),
        },
        sex: g.int(0..=2),
        // A monster has as much as its kind: see Land::ask_monsters.
        own: (!monster).then(|| Own {
            gold: [*g.pick(&GOLD), 0],
            ..Own::default()
        }),
        ..Character::default()
    }
}

fn some_scene(g: &mut Source) -> Scene {
    let rooms = g.int(1..=2);
    let mut characters: Vec<_> = (0..g.int(3..=PEOPLE.len()))
        .map(|n| some_character(g, n, rooms))
        .collect();
    // Ben has taken the shape of a rat.
    let is_shape = characters.len() > RAT && g.bool_with(0.15);
    if is_shape {
        takes_shape(&mut characters, 1, RAT, None);
        characters[RAT].flags = characters[1].flags;
    }
    // Whoever waits for the way back follows nobody, and nobody them.
    let waits = |who: usize| is_shape && who == 1;
    // Who follows somebody follows one before them, so there is no circle.
    let mut follows = Vec::new();
    for who in 1..characters.len() {
        if !waits(who) && g.bool_with(0.6) {
            let leader = if g.bool_with(0.7) {
                0
            } else {
                g.int(0..=who - 1)
            };
            if !waits(leader) {
                follows.push((who, leader));
            }
        }
    }
    let all = 0..characters.len();
    let connections = all
        .clone()
        .filter(|who| g.bool_with(if *who < RAT { 0.95 } else { 0.6 }));
    let connections = connections.filter(|who| !waits(*who));
    let connections = connections.map(Some).collect();
    let writing = all.filter(|_| g.bool_with(0.05)).collect();
    let room = |g: &mut Source| Room {
        flags: some_of(g, &[(SILENCE, 0.08)]),
        ..Room::default()
    };
    let mut land = Land {
        rooms: (0..rooms).map(|_| room(g)).collect(),
        characters,
        ..Land::default()
    };
    land.ask_monsters();
    Scene {
        land,
        connections,
        writing,
        follows,
        ..Scene::default()
    }
}

/// Whom somebody can mean.
const MEANT: [&str; 14] = [
    "ann",
    "ben",
    "cat",
    "rat",
    "2.rat",
    "brown",
    "wolf",
    "follower",
    "Followers",
    "dan",
    "self",
    "me",
    "nobody",
    "0.rat",
];
const WORDS: [&str; 7] = [
    "hello there",
    "x",
    "  two  spaces ",
    "$n",
    "$$ $CRred$CN",
    "'%s'",
    "\u{e9}t\u{e9}",
];

fn some_command(g: &mut Source, depth: usize) -> (&'static str, String) {
    let whom = g.pick(&MEANT).to_string();
    let words = g.pick(&WORDS).to_string();
    let command = *g.pick(&[
        "follow", "follow", "shadow", "lose", "group", "group", "order", "order", "order", "tell",
        "tell", "reply", "gtell", "split", "split",
    ]);
    let nothing = g.bool_with(0.05);
    let argument = match command {
        _ if nothing => String::new(),
        "follow" | "shadow" => whom,
        "lose" => {
            if g.bool_with(0.3) {
                "all".into()
            } else {
                whom
            }
        }
        "group" => {
            if g.bool_with(0.35) {
                String::new()
            } else {
                whom
            }
        }
        "tell" if g.bool_with(0.2) => format!("group {words}"),
        "tell" => format!("{whom} {words}"),
        "order" if depth < 2 => match g.int(0..=9) {
            // No such command, one for gods, and one that does nothing for monsters.
            0 => format!("{whom} abracadabra {words}"),
            1 => format!("{whom} shutdown now"),
            2 => format!("{whom} quit"),
            3 => whom,
            _ => {
                let (command, argument) = some_command(g, depth + 1);
                format!("{whom} {command} {argument}")
            }
        },
        "order" => format!("{whom} reply {words}"),
        "split" => match g.int(0..=9) {
            0 => words,
            1 => (*g.pick(&[
                "-1",
                "+5",
                " 12 34",
                "7x",
                "4294967297",
                "99999999999999999999",
            ]))
            .into(),
            2 => g.int(0..=2_000_100).to_string(),
            _ => (*g.pick(&[0, 1, 5, 7, 100, 600_000])).to_string(),
        },
        _ => words,
    };
    // Whoever types has a space before the argument, and none if there is no argument.
    (command, argument)
}

/// What somebody does, or what happens to them.
#[derive(Clone, Debug)]
enum Deed {
    /// A command, and what is behind it.
    Types(&'static str, String),
    /// They obey this one from now on.
    IsCharmedBy(usize),
    Leaves,
}

fn some_deed(g: &mut Source, people: &[Character], may_leave: bool) -> Deed {
    match g.int(0..=19) {
        0..=2 => Deed::IsCharmedBy(somebody(g, people)),
        3 if may_leave => Deed::Leaves,
        _ => {
            let (command, argument) = some_command(g, 0);
            Deed::Types(command, argument)
        }
    }
}

/// Who is somewhere. Whoever is in the shape of a rat does nothing with their own body, which is
/// nowhere.
fn somebody(g: &mut Source, people: &[Character]) -> usize {
    let who = g.int(0..=people.len() - 1);
    if people[who].room.is_some() { who } else { 0 }
}

/// Some deeds that seldom come one after the other by themselves.
fn some_play(g: &mut Source, people: &[Character]) -> Vec<(usize, Deed)> {
    let types = |command, argument: &str| Deed::Types(command, argument.to_owned());
    let words = *g.pick(&WORDS);
    let grey = RAT + 1;
    match g.int(0..=4) {
        1 if people.len() > grey => {
            let whom = if g.bool() { "all" } else { "grey" };
            vec![
                (RAT, Deed::IsCharmedBy(0)),
                (grey, Deed::IsCharmedBy(RAT)),
                (0, types("order", &format!("brown lose {whom}"))),
            ]
        }
        2 if people.len() > grey => vec![
            (RAT, Deed::IsCharmedBy(0)),
            (grey, Deed::IsCharmedBy(0)),
            (0, types("order", &format!("followers abracadabra {words}"))),
        ],
        3 | 4 if people[1].room.is_some() => {
            let coins = *g.pick(&[1, 7, 100, 100, 1_000, 600_000]);
            let split = types("split", &coins.to_string());
            vec![
                (1, types("follow", "ann")),
                (0, types("group", "self")),
                (0, types("group", "ben")),
                (g.int(0..=1), split),
            ]
        }
        _ => {
            let [one, other] = [(); 2].map(|()| somebody(g, people));
            let name = people[other].words.clone();
            let name = String::from_utf8(name.as_bytes().to_vec()).unwrap();
            let name = name.split(' ').next_back().unwrap();
            vec![
                (one, types("tell", &format!("{name} {words}"))),
                (other, types("reply", words)),
            ]
        }
    }
}

const OUTCOMES: [&str; 23] = [
    "somebody follows",
    "somebody shadows",
    "somebody is free of a charm",
    "a circle",
    "somebody is taken in",
    "somebody is put out",
    "a list of a group",
    "an order is carried out",
    "an order ends a charm",
    "two obey one order",
    "nobody obeys",
    "somebody is told",
    "a group is told",
    "somebody answers",
    "a leader goes over to another one, and their group ends",
    "somebody is charmed",
    "whom somebody follows cannot be charmed by them",
    "a leader leaves",
    "gold is split",
    "coins do not divide",
    "somebody can carry no more",
    "whoever splits can carry no more",
    "a large split is in the log",
];

type Seen = (Vec<Option<Company>>, Magic);

/// After any commands by anybody, and after somebody is charmed or leaves, everybody has read the same
/// in both servers, follows the same leader, is charmed by the same and in a group in both or in
/// neither, and would answer the same one.
#[test]
fn commands_about_company_are_the_servers() {
    let mut server = Server::new(program());
    let scenes = |g: &mut Source| {
        let scene = some_scene(g);
        let people = &scene.land.characters;
        let may_leave = people.iter().all(|one| one.shape_of.is_none());
        let steps = (0..g.int(1..=8)).flat_map(|_| {
            if g.bool_with(0.3) {
                return some_play(g, people);
            }
            // The one whom most follow does most.
            let who = if g.bool_with(0.5) {
                0
            } else {
                somebody(g, people)
            };
            vec![(who, some_deed(g, people, may_leave))]
        });
        let steps: Vec<_> = steps.collect();
        (scene, steps)
    };
    reaches(&OUTCOMES, 1500, scenes, |(scene, steps)| {
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        server.takes_points_of(&ours);
        assert_eq!(ours.company(), server.company(), "at the beginning");
        for (who, deed) in steps {
            let before = (ours.company(), ours.magic());
            let is_gone = |who: usize| before.0[who].is_none();
            if is_gone(who) {
                continue;
            }
            let (we, they) = match &deed {
                Deed::Types(command, argument) => {
                    let say = Say::Do(Does {
                        who,
                        command: Command::find(command.as_bytes()).unwrap(),
                        argument: match argument.is_empty() {
                            true => Text::default(),
                            false => format!(" {argument}").into_bytes().into(),
                        },
                    });
                    (ours.say(&say), server.say(&say))
                }
                Deed::IsCharmedBy(leader) if is_gone(*leader) => continue,
                Deed::IsCharmedBy(leader) => (ours.charm(who, *leader), server.charm(who, *leader)),
                Deed::Leaves => (ours.leaves(who), server.leaves(who)),
            };
            assert_eq!(we, they, "{who}: {deed:?}");
            let after = (ours.company(), ours.magic());
            let theirs = (server.company(), server.magic());
            assert_eq!(after, theirs, "after {who}: {deed:?}");
            covers(who, &deed, &they, &before, &after);
        }
    });
}

/// Spock has people come, go, follow, charm, group and order each other in both servers, and compares
/// who follows, obeys and is in a group with the model after each step.
#[test]
fn both_do_what_the_model_says() {
    spock_test("spec/followers.spock")
        .driver("followers-driver", env!("CARGO_BIN_EXE_followers-driver"))
        .env("TELLING", program())
        .gives(&[
            agrees("followers_cpp"),
            agrees("followers_rust"),
            differs("followers_lead_on", "Followers::change", &["grouped"]),
        ]);
}

/// Whoever is told something remembers by whom, and nothing of those before that.
#[test]
fn a_tell_takes_no_memory() {
    let mut server = Server::new(program());
    let person = |name: &str| Character {
        room: Some(0),
        words: name.to_lowercase().into_bytes().into(),
        name: name.into(),
        position: STANDING,
        ..Character::default()
    };
    let scene = Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![person("Ann"), person("Ben"), person("Cid")],
            ..Land::default()
        },
        connections: vec![Some(0), Some(1), Some(2)],
        ..Scene::default()
    };
    server.lay_out(&scene);
    let tell = Say::Do(Does {
        who: 0,
        command: Command::find(b"tell").unwrap(),
        argument: b" ben hello".to_vec().into(),
    });
    // Cid is awake and connected in the same room. Ben alone hears Ann.
    let heard = [Event::Read(1, "Ann tells you 'hello'\n\r".into())];
    assert_eq!(Ours::new(&scene).say(&tell), heard);
    let mut tells = |times| {
        for _ in 0..times {
            assert_eq!(server.say(&tell), heard);
        }
        server.held()
    };
    let before = tells(10);
    let after = tells(1_000);
    assert!(after - before < 1_000, "{} bytes more", after - before);
}

/// Fifty can follow somebody, and ten in room 500. The next one reads it, and so does whom they
/// wanted to follow.
#[test]
fn a_leader_has_place_for_so_many() {
    let mut server = Server::new(program());
    for (before, most) in [(0, 50), (499, 10), (500, 50)] {
        let person = |n: usize| Character {
            room: Some(0),
            words: format!("p{n}x").into_bytes().into(),
            name: format!("P{n}x").into_bytes().into(),
            position: STANDING,
            ..Character::default()
        };
        let scene = Scene {
            land: Land {
                rooms_before: before,
                rooms: vec![Room::default()],
                characters: (0..most + 2).map(person).collect(),
                ..Land::default()
            },
            connections: (0..most + 2).map(Some).collect(),
            ..Scene::default()
        };
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let mut follows = |who: usize| {
            let say = Say::Do(Does {
                who,
                command: Command::find(b"follow").unwrap(),
                argument: b" p0x".to_vec().into(),
            });
            let (we, they) = (ours.say(&say), server.say(&say));
            assert_eq!(we, they, "{who} of {most}");
            assert_eq!(ours.company(), server.company(), "{who} of {most}");
            ours.company()[0].as_ref().unwrap().followers.len()
        };
        // The first to arrive follows last. When the leader loses the link,
        // everybody reads in which order the others are freed.
        for (n, who) in (2..=most).chain([1]).enumerate() {
            assert_eq!(follows(who), n + 1);
        }
        assert_eq!(follows(most + 1), most);
        assert!(
            ours.loses_link(0) == server.loses_link(0),
            "the partings differ"
        );
        assert_eq!(ours.company(), server.company());
    }
}

/// A share that nobody can carry comes back to whoever splits before they are asked in their turn, and
/// may be what makes them have too much for their own.
#[test]
fn a_share_that_comes_back_counts() {
    let person = |(name, gold): (&str, i32)| Character {
        room: Some(0),
        words: name.as_bytes().to_vec().into(),
        name: name.as_bytes().to_vec().into(),
        position: STANDING,
        own: Some(Own {
            gold: [gold, 0],
            ..Own::default()
        }),
        ..Character::default()
    };
    // The last who follows is asked first. With three shares of 100 gone Ben has less than the most,
    // and more than that with one back.
    for (cat, ben_has_room) in [(0, true), (2_000_000, false)] {
        let people = [("ann", 0), ("ben", 2_000_250), ("cat", cat)];
        let scene = Scene {
            land: Land {
                rooms: vec![Room::default()],
                characters: people.map(person).to_vec(),
                ..Land::default()
            },
            connections: (0..people.len()).map(Some).collect(),
            ..Scene::default()
        };
        let mut server = Server::new(program());
        server.lay_out(&scene);
        let mut ours = Ours::new(&scene);
        let mut last = Vec::new();
        for (who, command, argument) in [
            (1, "follow", " ann"),
            (2, "follow", " ann"),
            (0, "group", " self"),
            (0, "group", " ben"),
            (0, "group", " cat"),
            (1, "split", " 300"),
        ] {
            let say = Say::Do(Does {
                who,
                command: Command::find(command.as_bytes()).unwrap(),
                argument: argument.as_bytes().to_vec().into(),
            });
            last = ours.say(&say);
            assert_eq!(last, server.say(&say), "{command}{argument}");
            assert_eq!(ours.company(), server.company(), "{command}{argument}");
        }
        let told = |event: &&Event| match event {
            Event::Read(1, text) => text.as_bytes().windows(5).any(|part| part == b"Visit"),
            _ => false,
        };
        assert_eq!(last.iter().find(told).is_none(), ben_has_room, "{last:?}");
        let gold: Vec<_> = ours
            .company()
            .iter()
            .flatten()
            .map(|one| one.gold)
            .collect();
        let ben = if ben_has_room { 2_000_050 } else { 2_000_150 };
        assert_eq!(gold[..2], [100, ben]);
    }
}

fn covers(who: usize, deed: &Deed, events: &[Event], before: &Seen, after: &Seen) {
    let read = |text: &str| {
        let has = |event: &&Event| match event {
            Event::Read(_, read) => {
                let mut parts = read.as_bytes().windows(text.len());
                parts.any(|part| part == text.as_bytes())
            }
            _ => false,
        };
        events.iter().filter(has).count()
    };
    let flags = |at: &Seen, flag| {
        let has = at.1.0.iter().map(move |flags| flags & flag != 0);
        has.collect::<Vec<_>>()
    };
    let gone = |flag| {
        let (before, after) = (flags(before, flag), flags(after, flag));
        before
            .iter()
            .zip(after)
            .any(|(before, after)| *before && !after)
    };
    let came = |flag| {
        let (before, after) = (flags(before, flag), flags(after, flag));
        before
            .iter()
            .zip(after)
            .any(|(before, after)| !*before && after)
    };
    let is_put_out = read("You are no longer a member of") > 0;
    let (command, argument) = match deed {
        Deed::Types(command, argument) => (*command, argument.as_str()),
        Deed::IsCharmedBy(leader) => {
            let is_charmed = after.0[who] != before.0[who];
            let leads = |who: usize| before.0[who].as_ref().and_then(|one| one.leader);
            cover(is_charmed, OUTCOMES[15]);
            cover(!is_charmed && leads(*leader) == Some(who), OUTCOMES[16]);
            cover(is_put_out, OUTCOMES[14]);
            return;
        }
        Deed::Leaves => {
            let one = before.0[who].as_ref().unwrap();
            return cover(!one.followers.is_empty(), OUTCOMES[17]);
        }
    };
    cover(command == "follow" && is_put_out, OUTCOMES[14]);
    let to_all = argument.to_lowercase().starts_with("follower");
    let ok = command == "order" && read("Ok.") > 0;
    cover(
        command == "follow" && read("You now follow") > 0,
        OUTCOMES[0],
    );
    cover(read("You start shadowing") > 0, OUTCOMES[1]);
    cover(gone(AFF_CHARM), OUTCOMES[2]);
    cover(read("'loops'") > 0, OUTCOMES[3]);
    cover(came(AFF_GROUP), OUTCOMES[4]);
    cover(command == "group" && gone(AFF_GROUP), OUTCOMES[5]);
    cover(read("Your group consists of") > 0, OUTCOMES[6]);
    cover(ok, OUTCOMES[7]);
    cover(ok && gone(AFF_CHARM), OUTCOMES[8]);
    cover(
        ok && to_all && read("What the") + read("Wanna try") > 1,
        OUTCOMES[9],
    );
    cover(read("loyal subject") > 0, OUTCOMES[10]);
    cover(command == "tell" && read("tells you") > 0, OUTCOMES[11]);
    cover(read("tells the group") > 0, OUTCOMES[12]);
    cover(command == "reply" && read("tells you") > 0, OUTCOMES[13]);
    if command == "split" {
        let has = |at: &Seen| {
            let people = at.0.iter().flatten();
            people.map(|one| one.gold).collect::<Vec<_>>()
        };
        let coins = argument.trim().parse::<i64>().unwrap_or_default();
        let shares = read("You receive ") as i64;
        cover(has(before) != has(after), OUTCOMES[18]);
        cover(shares > 0 && coins % (shares + 1) != 0, OUTCOMES[19]);
        let others = read("carry any more coins!\n\r");
        cover(others > 0, OUTCOMES[20]);
        cover(read("Visit a bank") > others, OUTCOMES[21]);
        let logged = |event: &Event| matches!(event, Event::Log(_));
        cover(events.iter().any(logged), OUTCOMES[22]);
    }
}
