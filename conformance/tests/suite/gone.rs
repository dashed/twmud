//! Who has left the game, and when the C++ server gives back their memory: spec/gone.spock.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use conformance::asked::Asked;
use conformance::compile::{Build, driver};
use conformance::playable::PASSWORD;
use conformance::save;
use conformance::server::{Client, QUICK, World, tail};
use conformance::spock::{agrees, differs};

use crate::game::{GOD, enter, new_reports, person, shown, stat};
use crate::spock_test;
use crate::sweep::{ARENA, QUIET_ROOM, edit, edit_each, quiet_world};

/// Spock takes people and items out of the game while programs run in each other, some of them
/// twice, and tries to put them back into rooms and fights. Each is freed once, none before the
/// programs are through, and whoever has left is in nothing.
#[test]
fn whoever_has_left_is_freed_once() {
    // The sanitizers want more addresses than there is memory, which spock would refuse them.
    spock_test("spec/gone.spock")
        .driver("gone-driver", env!("CARGO_BIN_EXE_gone-driver"))
        // With the sanitizers, so that memory that is given back twice ends the program.
        .env("GONE", driver("gone", Build::Sanitize))
        .env("SPOCK_MAX_MEM_GB", "0")
        .gives(&[
            agrees("gone_cpp"),
            differs(
                "gone_unguarded",
                "Game::leave_again",
                &["kept", "said", "told"],
            ),
            differs("gone_open", "Game::put_back", &["inside", "said", "told"]),
        ]);
}

// ---- A running server ---------------------------------------------------------------------------------

/// A monster of these tests.
struct Actor {
    number: i32,
    name: &'static str,
    /// `ACT_*`, besides staying where it is.
    flags: u32,
    /// `AFF_*`.
    affected: u32,
    race: i32,
    /// Its level, the roll it needs to hit, its armor, hit points and blows.
    fights: &'static str,
    /// Its programs in the newer language and in the older one.
    new: &'static str,
    old: &'static str,
}

const STEED: u32 = 1 << 21;
const WIMPY: u32 = 1 << 7;
const CHARMED: u32 = 1 << 22;
const PARALYSED: u32 = 1 << 14;
const UNDEAD: i32 = 25;
const HARMLESS: &str = "10 20 -30 30000 1d1+0";
const WEAK: &str = "1 20 10 1 1d1+0";
const DEADLY: &str = "50 -20 -30 30000 50d50+500";
const PLAIN: Actor = Actor {
    number: 0,
    name: "",
    flags: 0,
    affected: 0,
    race: 0,
    fights: HARMLESS,
    new: "",
    old: "",
};

/// Whoever has this says "deeper" once they were forced to by somebody whom they had forced, and so
/// on: [`FORCED`] is as often as there is room for it in a line.
const DEEPER: &str = ">speech_prog(deeper) {\n [\n  FORCEDsay deeper\n ]\n}\n";
const FORCED: (&str, usize) = ("mpforce reply mpforce echo ", 9);

/// Each says something that only its program says, and then takes somebody out of the game.
const ACTORS: [Actor; 18] = [
    Actor {
        number: 530,
        name: "greeter",
        new: ">greet_prog(100, who=$n) {\n SendToRoom(\"Welcome.\", GetInRoom(who))\n [\n  mpforce $who quit\n ]\n}\n",
        old: ">greet_prog 101\nsay Welcome.\nmpforce $n quit\n~\n",
        ..PLAIN
    },
    Actor {
        number: 533,
        name: "listener",
        new: ">speech_prog(hush, who=$n) {\n SendToRoom(\"Silence!\", GetInRoom(who))\n [\n  mpforce $who quit\n ]\n}\n",
        old: ">speech_prog hush\nsay Silence!\nmpforce $n quit\n~\n",
        ..PLAIN
    },
    Actor {
        number: 534,
        name: "doorman",
        new: ">command_prog(wave, who=$n) {\n SendToRoom(\"Not here.\", GetInRoom(who))\n [\n  mpforce $who quit\n ]\n \
              return 0\n}\n",
        ..PLAIN
    },
    Actor {
        number: 535,
        name: "coward",
        new: ">fight_prog(100, me=$t) {\n SendToRoom(\"Not me.\", GetInRoom(me))\n [\n  mppurge coward\n  say Still.\n \
              ]\n}\n",
        ..PLAIN
    },
    Actor {
        number: 536,
        name: "bouncer",
        new: ">fight_prog(100, who=$n) {\n SendToRoom(\"Enough.\", GetInRoom(who))\n [\n  mpset fighting $who\n  \
              mpforce $who quit\n ]\n}\n",
        ..PLAIN
    },
    // Strikes nobody, so that whoever is nearly dead lives until it dies itself. It could give no
    // command either, but its program has whoever killed it give one.
    Actor {
        number: 537,
        name: "martyr",
        affected: PARALYSED,
        fights: WEAK,
        new: ">death_prog(100, who=$n) {\n SendToRoom(\"Follow me.\", GetInRoom(who))\n StopFighting(who)\n \
              DoWith(who) {\n  [\n   quit\n  ]\n }\n}\n",
        ..PLAIN
    },
    Actor {
        number: 538,
        name: "ghost",
        fights: WEAK,
        new: ">death_prog(100, me=$t) {\n SendToRoom(\"Nothing stays.\", GetInRoom(me))\n [\n  mppurge ghost\n ]\n}\n",
        ..PLAIN
    },
    // Whoever it kills dies in its program, before the server is through with that.
    Actor {
        number: 539,
        name: "killer",
        fights: DEADLY,
        new: ">kill_prog(100, who=$n) {\n SendToRoom(\"Mine.\", GetInRoom(who))\n [\n  mpforce $who quit\n ]\n}\n",
        ..PLAIN
    },
    Actor {
        number: 540,
        name: "horse",
        flags: STEED,
        new: ">command_prog(bow, who=$n) {\n SendToRoom(\"Gone.\", GetInRoom(who))\n [\n  mppurge horse\n ]\n return \
              0\n}\n",
        ..PLAIN
    },
    Actor {
        number: 541,
        name: "boxer",
        ..PLAIN
    },
    // Runs away from the first blow, and is nowhere then.
    Actor {
        number: 542,
        name: "hare",
        flags: WIMPY,
        fights: "1 20 10 30000 1d1+0",
        new: ">speech_prog(weak, me=$t) {\n SetFlags(me, \"Hp\", 1000)\n SendToRoom(\"It trembles.\", \
              GetInRoom(me))\n}\n>entry_prog(100, me=$t) {\n SendToRoom(\"Away.\", GetInRoom(me))\n [\n  \
              mppurge hare\n ]\n}\n",
        ..PLAIN
    },
    // It kills whoever hits it, and has no program.
    Actor {
        number: 549,
        name: "slayer",
        fights: DEADLY,
        ..PLAIN
    },
    // Ends the pal that it sees first, and speaks while that one still has to go on.
    Actor {
        number: 546,
        name: "usher",
        new: ">speech_prog(hush) {\n [\n  mppurge pal\n  say Out.\n ]\n}\n",
        ..PLAIN
    },
    // Takes orcs out of the game, but no player who only looks like one.
    Actor {
        number: 551,
        name: "sweeper",
        fights: DEADLY,
        new: ">speech_prog(hush) {\n [\n  mppurge orc\n  say Swept.\n ]\n}\n>kill_prog(100) {\n [\n  mppurge \
              orc\n  say Swept.\n ]\n}\n",
        ..PLAIN
    },
    // Each hears what the other one says, and both force each other to say it again.
    Actor {
        number: 550,
        name: "echo",
        new: DEEPER,
        ..PLAIN
    },
    Actor {
        number: 553,
        name: "reply",
        new: DEEPER,
        ..PLAIN
    },
    // Does what its master says.
    Actor {
        number: 544,
        name: "pal",
        affected: CHARMED,
        ..PLAIN
    },
    // What a god destroys.
    Actor {
        number: 545,
        name: "ghoul",
        race: UNDEAD,
        fights: WEAK,
        ..PLAIN
    },
];

/// Two swords and a jacket, and what makes whoever has them quit.
const ITEMS: [(Item, &str, &str); 3] = [
    (DAGGER, "get_prog", "It stings."),
    (SWORD, "drop_prog", "It clings."),
    (JACKET, "wear_prog", "It itches."),
];
/// And a club, gloves and a cap, which do nothing.
const CLUB: Item = (3023, "club");
const GLOVES: Item = (3071, "gloves");
const CAP: Item = (3076, "cap");
/// It can be thrown.
const KNIFE: Item = (58, "dagger");
const DART: Item = (59, "dart");
const DAGGER: Item = (3020, "dagger");
const SWORD: Item = (3021, "sword");
const JACKET: Item = (3043, "jacket");

/// The number and a name.
type Item = (i32, &'static str);

fn number_of(name: &str) -> i32 {
    ACTORS
        .iter()
        .find(|actor| actor.name == name)
        .unwrap()
        .number
}

/// The two quiet rooms, with a door between them, and no programs but these.
fn stage() -> World {
    let world = quiet_world("gone");
    let exits = [
        (QUIET_ROOM, format!("D0\n~\n~\n0 -1 {ARENA}\n")),
        (ARENA, format!("D2\n~\n~\n0 -1 {QUIET_ROOM}\n")),
    ]
    .map(|(room, exit)| {
        (room, move |text: &str| {
            text.strip_suffix("S\n").unwrap().to_owned() + &exit + "S\n"
        })
    });
    edit_each(&world, "tinyworld.wld", exits);
    // range_hit rolls one die per value[1]. The martyr has one hit point and dies
    // at -11. Even with the two-thirds penalty for low movement, 18 dice suffice.
    // Keep the ordinary three-die dagger for the hare that must survive to flee.
    let (number, name) = DART;
    edit(&world, "tinyworld.obj", number, |_| {
        format!(
            "#{number}\n{name}~\nA dart~\nA dart lies here.~\n~\n7 0 32769\n0 18 1 1\n1 1 1\n1 -1 1\n"
        )
    });
    let (mut new, mut old) = (Vec::new(), Vec::new());
    let mut actors = Vec::new();
    for actor in &ACTORS {
        let Actor {
            number,
            name,
            flags,
            affected,
            race,
            fights,
            ..
        } = actor;
        let flags = flags | 2; // stays where it is
        let alignment = if *race == UNDEAD { -1000 } else { 0 };
        let body = format!(
            "#{number}\n{name}~\na {name}~\nA {name} is here.\n~\nNobody looks at it.\n~\n\
             {flags} {affected} {alignment} A 1\n{fights}\n-1 0 1 {race}\n8 8 1 0 0 0\n"
        );
        actors.push((*number, move |_: &str| body));
        if !actor.new.is_empty() {
            let file = world.lib().join(format!("progs/mobprogs/{name}.prg"));
            let forced = FORCED.0.repeat(FORCED.1);
            fs::write(file, actor.new.replace("FORCED", &forced)).unwrap();
            new.push(format!("{number} {name}\n"));
        }
        if !actor.old.is_empty() {
            let file = world.lib().join(format!("mobprogs/{name}.prg"));
            fs::write(file, actor.old.to_owned() + "@\n").unwrap();
            old.push(format!("{number} {name}"));
        }
    }
    edit_each(&world, "tinyworld.mob", actors);
    let items = ITEMS.map(|((number, _), trigger, says)| {
        let program = format!(
            ">{trigger}(100, who=$n) {{\n SendToRoom(\"{says}\", GetInRoom(who))\n \
             DoWith(who) {{\n  [\n   quit\n  ]\n }}\n}}\n"
        );
        let file = world.lib().join(format!("progs/objprogs/{trigger}.prg"));
        fs::write(file, program).unwrap();
        format!("{number} {trigger}\n")
    });
    for (file, text) in [
        ("progs/mobprog.ini", new.concat()),
        ("progs/objprog.ini", items.concat()),
        ("progs/roomprog.ini", String::new()),
        ("progs/zoneprog.ini", String::new()),
        // The last line of this one is read twice if it has an end.
        ("mobprogs/mobprog.ini", old.join("\n")),
    ] {
        fs::write(world.lib().join(file), text).unwrap();
    }
    world
}

/// Somebody who can do everything, but who is no god, and no monk, who holds no weapon.
fn mortal(world: &World, name: &str) {
    person(world, name, |save| {
        save.class = 0x7ff & !(1 << 9);
        save.level = [0; 16];
        save.level[..9].fill(80);
        save.level[10] = 80;
        save.max_level = save.level;
        save.points.max_hit = 500;
        save.points.hit = 500;
        save.points.max_mana = 5_000;
        save.points.mana = 5_000;
        save.wimpy = 0;
        save.flags = 0;
        save.conditions = [0, 24, 24];
        save.talks.fill(100);
        save.skills = vec![(101, 0); save::MAX_SKILLS];
        save.objects.clear();
        save.aliases.clear();
    });
}

/// What one of these scenes is, and what must be heard in it, how often.
struct Scene {
    name: &'static str,
    /// The room where the god waits with these monsters. The players begin in the quiet one.
    room: i32,
    actors: &'static [&'static str],
    play: fn(&mut Client, &mut Client, &mut Client, &str, &str),
    heard: &'static [(&'static str, usize)],
    /// Whether Anna is at the menu then.
    leaves: bool,
}

const SOON: Duration = Duration::from_secs(20);

fn ends_with(received: &[u8], text: &str) -> bool {
    let received = received.trim_ascii_end();
    received.ends_with(text.trim_end().as_bytes())
}

/// A skill can fail: nobody is better at any than 90 in 100.
const TRIES: usize = 10;

/// An unsuccessful throw that cannot make the target charge.
const DROPPED: &str = "but clumsily drop it.";

/// So many run at the same time, each with its share of the scenes.
const SERVERS: usize = 4;

fn until_she_leaves(client: &mut Client, command: &str) {
    for _ in 0..TRIES {
        client.send(command);
        let answers = ["Pick one: ", "You lost your concentration!"];
        if let Some((0, _)) = client.wait_for(&answers, SOON / 2) {
            return;
        }
    }
}

/// Whether they read these lines, and in this order.
fn reads(client: &Client, lines: &[&str]) {
    let all = client.transcript();
    let mut rest = &*all;
    for line in lines {
        let found = rest.find(line);
        let from = found.unwrap_or_else(|| panic!("no {line:?} then: {}", tail(rest, 25)));
        rest = &rest[from + line.len()..];
    }
}

fn has_left(client: &mut Client) -> bool {
    client.wait_for(&["Pick one: "], SOON).is_some()
}

/// The first program that takes them out is the last that hears of them.
const SCENES: &[Scene] = &[
    Scene {
        name: "greeted by four",
        room: ARENA,
        actors: &["greeter", "greeter"],
        play: |_, anna, _, _, _| anna.send("north"),
        heard: &[("Welcome.", 1)],
        leaves: true,
    },
    Scene {
        name: "heard by four",
        room: QUIET_ROOM,
        actors: &["listener", "listener"],
        play: |_, anna, _, _, _| anna.send("say hush"),
        heard: &[("Silence!", 1)],
        leaves: true,
    },
    Scene {
        name: "a command",
        room: QUIET_ROOM,
        actors: &["doorman", "doorman"],
        play: |_, anna, _, _, _| anna.send("wave"),
        heard: &[("Not here.", 1), (" waves", 0)],
        leaves: true,
    },
    Scene {
        name: "a monster leaves its fight",
        room: QUIET_ROOM,
        actors: &["coward"],
        play: |god, anna, _, _, _| {
            anna.send("hit coward");
            god.wait_for(&["Not me."], SOON);
        },
        heard: &[("Not me.", 1), ("Still.", 0)],
        leaves: false,
    },
    Scene {
        name: "a player leaves a fight with two",
        room: QUIET_ROOM,
        actors: &["bouncer", "boxer"],
        play: |god, anna, _, name, _| {
            god.send(format!("force boxer hit {name}"));
            anna.send("hit bouncer");
        },
        heard: &[("Enough.", 1)],
        leaves: true,
    },
    Scene {
        name: "the killer leaves with the dead",
        room: QUIET_ROOM,
        actors: &["martyr"],
        play: |_, anna, _, _, _| anna.send("hit martyr"),
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
    Scene {
        name: "the dead purges itself",
        room: QUIET_ROOM,
        actors: &["ghost"],
        play: |god, anna, _, _, _| {
            anna.send("hit ghost");
            god.wait_for(&["Nothing stays."], SOON);
        },
        heard: &[("Nothing stays.", 1), ("is dead!", 0)],
        leaves: false,
    },
    Scene {
        name: "who is killed leaves in the program",
        room: QUIET_ROOM,
        actors: &["killer"],
        play: |_, anna, _, _, _| anna.send("hit killer"),
        heard: &[("Mine.", 1)],
        leaves: true,
    },
    Scene {
        name: "a spell on all",
        room: QUIET_ROOM,
        actors: &["martyr", "martyr", "martyr"],
        play: |_, anna, _, _, _| until_she_leaves(anna, "cast 'earthquake'"),
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
    Scene {
        name: "brainstorm",
        room: QUIET_ROOM,
        actors: &["martyr", "martyr", "martyr"],
        play: |_, anna, _, _, _| until_she_leaves(anna, "brainstorm"),
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
    Scene {
        name: "explode",
        room: QUIET_ROOM,
        actors: &["martyr", "martyr", "martyr"],
        play: |_, anna, _, _, _| until_she_leaves(anna, "explode"),
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
    Scene {
        name: "turn",
        room: QUIET_ROOM,
        actors: &["ghoul"],
        play: |god, anna, _, _, _| {
            for _ in 0..TRIES {
                anna.send("cast 'turn' ghoul");
                if god.wait_for(&["is dead!"], SOON / 4).is_some() {
                    break;
                }
            }
            // A blow can finish the ghoul. The gods need not answer.
            // The common save below waits for the rest of the pulse.
        },
        heard: &[("is dead!", 1), ("A ghoul is dead!", 1)],
        leaves: false,
    },
    Scene {
        name: "flail",
        room: QUIET_ROOM,
        actors: &["martyr", "martyr", "martyr"],
        play: |god, anna, _, name, _| {
            receive(god, name, CLUB);
            shown(anna, "wield club");
            until_she_leaves(anna, "flail");
        },
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
    Scene {
        name: "get all",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, _, _| {
            for (number, _) in [CLUB, DAGGER, CLUB, DAGGER] {
                supply(god, number);
                shown(god, "drop all");
            }
            anna.send("get all");
        },
        heard: &[("It stings.", 1)],
        leaves: true,
    },
    Scene {
        name: "drop all",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            for item in [CLUB, SWORD, CLUB, SWORD] {
                receive(god, name, item);
            }
            anna.send("drop all");
        },
        heard: &[("It clings.", 1)],
        leaves: true,
    },
    Scene {
        name: "wear all",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            for item in [CAP, JACKET, GLOVES] {
                receive(god, name, item);
            }
            anna.send("wear all");
        },
        heard: &[("It itches.", 1)],
        leaves: true,
    },
    Scene {
        name: "a leader",
        room: QUIET_ROOM,
        actors: &["listener"],
        play: |_, anna, bella, name, _| {
            shown(bella, &format!("follow {name}"));
            anna.send("say hush");
            has_left(anna);
            shown(bella, "group");
            // The leader comes back, and is followed again.
            anna.enter_game();
            shown(bella, &format!("follow {name}"));
            anna.send("say hush");
        },
        heard: &[("Silence!", 2)],
        leaves: true,
    },
    Scene {
        name: "somebody comes back with their things",
        room: QUIET_ROOM,
        actors: &["listener"],
        play: |god, anna, _, name, _| {
            for item in [CAP, CLUB, GLOVES] {
                receive(god, name, item);
            }
            shown(anna, "wear cap");
            let before = things(god, anna, name);
            assert_eq!(before, ("2".to_owned(), true));
            anna.send("say hush");
            has_left(anna);
            anna.enter_game();
            assert_eq!(things(god, anna, name), before);
        },
        heard: &[("Silence!", 1)],
        leaves: false,
    },
    Scene {
        name: "a leader kills and is killed",
        room: QUIET_ROOM,
        actors: &["ghoul", "slayer"],
        play: |god, anna, bella, name, other| {
            shown(bella, &format!("follow {name}"));
            shown(anna, &format!("group {other}"));
            anna.send("hit ghoul");
            god.wait_for(&["is dead!"], SOON);
            shown(anna, "look");
            anna.send("hit slayer");
            has_left(anna);
            shown(bella, "look");
            shown(god, "look");
            // As the server said it when it gave the memory of the dead back at once.
            let called = |name: &str| name[..1].to_uppercase() + &name[1..];
            let [name, other] = [called(name), called(other)];
            let ghoul = "A ghoul is dead! R.I.P.";
            let dead = format!("{name} is dead! R.I.P.");
            let stops = format!("{other} stops following you.");
            reads(
                anna,
                &[ghoul, "You are dead!  Sorry...", &stops, "Pick one: "],
            );
            let stop = format!("You stop following {name}.");
            reads(bella, &[ghoul, &dead, &stop]);
            let stops = format!("{other} stops following {name}.");
            reads(god, &[ghoul, &dead, &stops]);
        },
        heard: &[
            ("A ghoul is dead!", 1),
            ("is dead!", 2),
            ("stops following", 1),
        ],
        leaves: true,
    },
    Scene {
        name: "somebody dies and comes back",
        room: QUIET_ROOM,
        actors: &["slayer"],
        play: |god, anna, _, name, _| {
            anna.send("hit slayer");
            has_left(anna);
            anna.enter_game();
            plays_on(god, anna, name);
        },
        heard: &[("is dead!", 1)],
        leaves: false,
    },
    Scene {
        name: "somebody is raised from the dead at the menu",
        room: QUIET_ROOM,
        actors: &["slayer"],
        play: |god, anna, _, name, _| {
            anna.send("hit slayer");
            has_left(anna);
            shown(god, "goto 3032"); // where the corpses of players are
            shown(god, "@set skill resurrection 95");
            for _ in 0..TRIES {
                god.send("cast 'resurrection' corpse");
                let answers = [
                    "You collapse from the effort",
                    "You lost your concentration",
                ];
                if let Some((0, _)) = god.wait_for(&answers, SOON) {
                    break;
                }
            }
            god.send(format!("restore {GOD}")); // the spell stuns
            shown(god, &format!("goto {QUIET_ROOM}"));
            anna.enter_game();
            plays_on(god, anna, name);
        },
        heard: &[("is dead!", 1), ("You collapse from the effort", 1)],
        leaves: false,
    },
    Scene {
        name: "another connection takes over at the menu",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            anna.send("quit");
            has_left(anna);
            let mut second = anna.again();
            second.send(name);
            second.expect("Enter Password:");
            second.send(PASSWORD);
            second.expect("PRESS RETURN: ");
            second.send("");
            second.expect("Pick one: ");
            second.enter_game();
            *anna = second;
            plays_on(god, anna, name);
        },
        heard: &[],
        leaves: false,
    },
    Scene {
        name: "a god loads a player who has left",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            let mut again = anna.again();
            anna.leave();
            shown(god, &format!("load player {name}"));
            again.send(name);
            again.expect("Password: ");
            again.send(PASSWORD);
            again.expect("Reconnecting.");
            *anna = again;
            plays_on(god, anna, name);
        },
        heard: &[("out of the smoke steps", 1)],
        leaves: false,
    },
    Scene {
        name: "a shape ends",
        room: QUIET_ROOM,
        actors: &["slayer"],
        play: |god, anna, _, name, _| {
            become_an_orc(anna);
            shown(anna, "return");
            plays_on(god, anna, name);
            become_an_orc(anna);
            anna.send("hit slayer");
            has_left(anna);
            anna.enter_game();
            shown(anna, "remove cap");
            plays_on(god, anna, name);
        },
        heard: &[("is dead!", 1)],
        leaves: false,
    },
    // Without patch 0296 the shape ends, and the player is back in their own body.
    Scene {
        name: "a program names a player in a shape",
        room: QUIET_ROOM,
        actors: &["sweeper"],
        play: |god, anna, _, name, _| {
            become_an_orc(anna);
            shown(anna, "say hush");
            let returns = shown(anna, "return");
            assert!(
                returns.contains("return to your original form"),
                "{returns}"
            );
            plays_on(god, anna, name);
        },
        heard: &[("says 'Swept.'", 1)],
        leaves: false,
    },
    // And here they live, as nobody dies in a body that they have come back to.
    Scene {
        name: "a program names a player who dies in a shape",
        room: QUIET_ROOM,
        actors: &["sweeper"],
        play: |_, anna, _, _, _| {
            become_an_orc(anna);
            anna.send("hit sweeper");
        },
        heard: &[("says 'Swept.'", 1), ("is dead!", 1), ("reforms as", 0)],
        leaves: true,
    },
    Scene {
        name: "a connection is lost, and there again",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            let mut again = anna.again();
            anna.hang_up();
            god.wait_for(&["Closing link to: "], SOON);
            again.send(name);
            again.expect("Password: ");
            again.send(PASSWORD);
            again.expect("Reconnecting.");
            *anna = again;
            plays_on(god, anna, name);
        },
        heard: &[("Closing link to: ", 1)],
        leaves: false,
    },
    Scene {
        name: "a rider",
        room: QUIET_ROOM,
        actors: &["horse", "listener"],
        play: |_, anna, bella, _, _| {
            mount(anna);
            anna.send("say hush");
            has_left(anna);
            // The horse is free again.
            mount(bella);
        },
        heard: &[("Silence!", 1)],
        leaves: true,
    },
    Scene {
        name: "a mount",
        room: QUIET_ROOM,
        actors: &["horse"],
        play: |_, anna, _, _, _| {
            mount(anna);
            shown(anna, "bow");
            shown(anna, "north");
        },
        heard: &[("Gone.", 1)],
        leaves: false,
    },
    Scene {
        name: "somebody who is snooped",
        room: QUIET_ROOM,
        actors: &["listener"],
        play: |god, anna, _, name, _| {
            shown(god, &format!("snoop {name}"));
            anna.send("say hush");
            has_left(anna);
            shown(god, "snoop");
            anna.enter_game();
            shown(god, &format!("snoop {name}"));
        },
        heard: &[
            ("Your victim is no longer among us.", 1),
            ("You aren't nosy right now", 1),
        ],
        leaves: false,
    },
    Scene {
        name: "the target flees into its end",
        room: ARENA,
        actors: &[],
        play: |god, anna, _, name, _| throw_until_one_flees(god, anna, name),
        heard: &[],
        leaves: false,
    },
    Scene {
        name: "the archer leaves with the dead",
        room: ARENA,
        actors: &["martyr"],
        play: |god, anna, _, name, _| {
            for _ in 0..TRIES {
                give_for_throw(god, name, DART);
                anna.send("throw dart martyr north");
                if let Some((0, _)) = anna.wait_for(&["Pick one: ", DROPPED], SOON / 2) {
                    break;
                }
            }
        },
        heard: &[("hits a martyr!", 1)],
        leaves: true,
    },
    Scene {
        name: "an order that ends who follows it",
        room: QUIET_ROOM,
        actors: &["usher"],
        play: |god, _, _, _, _| {
            for _ in 0..3 {
                shown(god, &format!("load mob {}", number_of("pal")));
                shown(god, &format!("force pal follow {GOD}"));
            }
            // The last to come is the first to follow, and the first pal in the room.
            shown(god, "order followers say hush");
            shown(god, "look");
        },
        heard: &[
            ("A pal says 'hush'", 3),
            ("says 'Out.'", 3),
            ("pal is here", 0),
        ],
        leaves: false,
    },
    // Without patch 0209 this ends the server.
    Scene {
        name: "commands inside commands inside programs",
        room: QUIET_ROOM,
        actors: &["echo", "reply"],
        play: |god, anna, _, _, _| {
            shown(anna, "say deeper");
            shown(god, "look");
        },
        heard: &[("says 'deeper'", 11), ("echo is here", 1)],
        leaves: false,
    },
    Scene {
        name: "an aura ends with who has it",
        room: QUIET_ROOM,
        actors: &[],
        play: |god, anna, _, name, _| {
            assert!(shown(anna, "aura fire").contains("You create a fire aura"));
            // Whoever leaves when they are nearly dead dies, and that ends their spells. The aura can
            // fail each time that it strikes, and then the martyr is still there.
            shown(god, &format!("@set hitpts {name} -7"));
            shown(god, &format!("load mob {}", number_of("martyr")));
        },
        heard: &[("Follow me.", 1)],
        leaves: true,
    },
];

/// Somebody who is back can do all that they could before: the server does not take them for gone.
fn plays_on(god: &mut Client, anna: &mut Client, name: &str) {
    receive(god, name, CAP);
    shown(anna, "wear cap");
    assert!(
        things(god, anna, name).1,
        "{}",
        tail(&anna.transcript(), 25)
    );
    let before = god.received().len();
    shown(anna, "say I am back.");
    shown(god, "look");
    let heard = String::from_utf8_lossy(&god.received()[before..]).into_owned();
    assert!(heard.contains("I am back."), "{heard}");
}

fn become_an_orc(client: &mut Client) {
    for _ in 0..TRIES {
        client.send("cast 'polymorph self' orc");
        let answers = ["You polymorph into", "You lost your concentration"];
        if let Some((0, _)) = client.wait_for(&answers, SOON) {
            return;
        }
    }
}

/// What the god sees of somebody's things: how many they carry, as the server counts them.
fn things(god: &mut Client, anna: &mut Client, name: &str) -> (String, bool) {
    let sheet = stat(god, name);
    let count = sheet.split("Carried items: ").nth(1).expect(&sheet);
    let count = count.split_whitespace().next().unwrap().to_owned();
    (count, shown(anna, "equipment").contains("cap"))
}

/// Throws knives from the quiet room at hares in the arena, until one flees from the blow. The
/// others come for the archer.
fn throw_until_one_flees(god: &mut Client, anna: &mut Client, name: &str) {
    for _ in 0..TRIES {
        give_for_throw(god, name, KNIFE);
        shown(god, &format!("load mob {}", number_of("hare")));
        let heard = shown(god, "say weak");
        assert!(heard.contains("It trembles."), "{heard}");
        let before = god.received().len();
        anna.send("throw dagger hare north");
        if !matches!(anna.wait_for(&["Away.", DROPPED], SOON), Some((0, _))) {
            shown(god, "purge"); // the throw has failed
            continue;
        }
        shown(god, "look");
        let seen = String::from_utf8_lossy(&god.received()[before..]).into_owned();
        if seen.contains("attempts to flee") {
            assert!(!seen.contains("charges!"), "{seen}");
            return;
        }
    }
    panic!("no hare flees: {}", tail(&anna.transcript(), 25));
}

/// The god comes from the arena for that, and goes back.
fn give_for_throw(god: &mut Client, name: &str, item: Item) {
    shown(god, &format!("goto {QUIET_ROOM}"));
    receive(god, name, item);
    shown(god, &format!("goto {ARENA}"));
}

/// Use the items as written. A random power can blind the wearer on putting
/// on the cap, so even the right cap would show as "Something" on return.
fn supply(god: &mut Client, number: i32) {
    shown(god, &format!("load obj full {number}"));
}

/// The god gives `name` a new one.
fn receive(god: &mut Client, name: &str, (number, item): Item) {
    supply(god, number);
    shown(god, &format!("give {item} {name}"));
}

pub fn mount(client: &mut Client) {
    for _ in 0..30 {
        if shown(client, "mount horse").contains("You hop on") {
            return;
        }
        shown(client, "stand");
    }
    panic!("fell off each time: {}", client.transcript());
}

/// Programs take players and monsters out of a running server in the middle of what it does with
/// them: greets them, does their command, fights, or goes through all that they carry. Nobody
/// else's program begins for them, nothing more is done to them, no memory is used that was given
/// back, and nobody is taken out twice.
#[test]
fn programs_take_people_out_of_a_running_server() {
    let only = Asked::GoneScenes.text().unwrap_or_default();
    let scenes: Vec<&Scene> = SCENES.iter().filter(|s| s.name.contains(&only)).collect();
    let share = scenes.len().div_ceil(SERVERS);
    let problems: Vec<String> = std::thread::scope(|scope| {
        let played: Vec<_> = scenes
            .chunks(share)
            .map(|scenes| scope.spawn(|| play(scenes)))
            .collect();
        let ended = played.into_iter().map(|played| played.join());
        ended.flat_map(|problems| problems.unwrap()).collect()
    });
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// Play them one after the other on a server of their own, and say what went wrong.
fn play(scenes: &[&Scene]) -> Vec<String> {
    let world = stage();
    person(&world, GOD, |save| {
        save.trust = 9;
        save.god_info = [1, -1];
    });
    let names: Vec<[String; 2]> = (0..scenes.len())
        .map(|scene| {
            let letter = char::from(b'a' + scene as u8);
            ["anna", "bella"].map(|name| format!("{name}{letter}"))
        })
        .collect();
    names.iter().flatten().for_each(|name| mortal(&world, name));
    let start = || {
        let mut server = world.launch(Build::Sanitize, |command| {
            World::hurry(command, QUICK);
        });
        assert!(server.wait_until_ready(), "{}", world.log());
        let god = enter(&server, GOD);
        (server, god)
    };
    let (mut server, mut god) = start();
    let mut problems = Vec::new();
    for (scene, [anna, bella]) in scenes.iter().zip(&names) {
        shown(&mut god, &format!("goto {}", scene.room));
        shown(&mut god, "purge"); // those who live there, and who is left of the scene before
        for actor in scene.actors {
            shown(&mut god, &format!("load mob {}", number_of(actor)));
        }
        let mut players = [anna, bella].map(|name| enter(&server, name));
        let reported = new_reports(&world);
        let before = god.received().len();
        let arrived = players[0].received().len();
        let [first, second] = &mut players;
        let mut wrong = Vec::new();
        let play = AssertUnwindSafe(|| (scene.play)(&mut god, first, second, anna, bella));
        if let Err(why) = catch_unwind(play) {
            let why = why.downcast_ref::<String>().cloned();
            wrong.push(why.unwrap_or_else(|| "it cannot be played".into()));
        }
        let at_menu = |client: &Client| ends_with(&client.received()[arrived..], "Pick one: ");
        if scene.leaves && !at_menu(first) && !has_left(first) {
            let saw = tail(&first.transcript(), 25);
            wrong.push(format!("{anna} is still there: {saw}"));
        }
        // Both answer after that, and the pulse is over.
        for (who, client) in [("the god", &mut god), (bella.as_str(), second)] {
            client.send("save");
            if client.wait_for(&["Saving."], SOON).is_none() {
                wrong.push(format!("no answer for {who}"));
            }
        }
        let heard = String::from_utf8_lossy(&god.received()[before..]).into_owned();
        for (words, times) in scene.heard {
            let found = heard.matches(words).count();
            if found != *times {
                let heard = tail(&heard, 25);
                wrong.push(format!("{words:?} {found} times and not {times}: {heard}"));
            }
        }
        if let Some(texts) = Asked::GoneTexts.text() {
            for (who, client, from) in [
                ("god", &god, before),
                ("anna", &players[0], 0),
                ("bella", &players[1], 0),
            ] {
                let text = String::from_utf8_lossy(&client.received()[from..]).into_owned();
                fs::write(format!("{texts}/{}-{who}", scene.name), text).unwrap();
            }
        }
        if god.closed || server.ended().is_some() {
            let reports = new_reports(&world).join("\n");
            let how = server.wait(SOON).map(|status| status.to_string());
            wrong.push(format!(
                "the server ended, {how:?}: {reports}\n{}",
                tail(&world.log(), 10)
            ));
            (server, god) = start();
        } else if wrong.is_empty() {
            let [mut first, mut second] = players;
            second.leave();
            if scene.leaves {
                first.send("0");
            } else {
                first.leave();
            }
        }
        wrong.extend(
            new_reports(&world)
                .into_iter()
                .filter(|r| !reported.contains(r)),
        );
        problems.extend(
            wrong
                .into_iter()
                .map(|what| format!("{}: {what}", scene.name)),
        );
    }
    server.stop();
    world.delete();
    problems
}
