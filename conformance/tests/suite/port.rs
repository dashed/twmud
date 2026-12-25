//! The server in Rust, played on through real connections as `login` and `play` do with the C++
//! server. Each story here is told on both, so what it expects of the one is true of the other.

use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::thread::sleep;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::playable::{self, plain_character};
use conformance::save::Save;
use conformance::server::{Client, QUICK, Server, World, tail};

use crate::side_by_side;

const PASSWORD: &str = "sesame";
const SERVERS: [Build; 2] = [Build::Normal, Build::Port];
/// Where a newcomer begins, and what is below it.
const PHOENIX: &str = "The Phoenix";
/// Where somebody has 200 hit points, and nobody else comes.
const ARMORY: i32 = 24_773;
/// The bank of the first city.
const BANK: i32 = 2_638;
/// Experience, less than anybody of level 20 has.
const LITTLE: i32 = 1_000;

/// Starts both servers, each in a world as it is shipped, but without its characters.
fn both(label: &str, story: impl Fn(&World, Build) + Sync) {
    let story = &story;
    let told = |build: Build| {
        let label = format!("{label}-{build:?}");
        Box::new(move || {
            let world = World::new(&label);
            story(&world, build);
            world.delete();
        }) as Box<dyn FnOnce() + Send>
    };
    side_by_side(SERVERS.map(told).into());
}

fn ready(world: &World, build: Build, adjust: impl FnOnce(&mut Command)) -> Server<'_> {
    let mut server = world.launch(build, |command| {
        World::hurry(command, QUICK);
        adjust(command);
    });
    let is_ready = server.wait_until_ready();
    let log = || tail(&world.log(), 30);
    assert!(is_ready, "{build:?} did not start:\n{}", log());
    server
}

/// Tells a story on both servers.
fn on_both(label: &str, story: impl Fn(&Server) + Sync) {
    both(label, |world, build| {
        let server = ready(world, build, |_| ());
        story(&server);
        server.stop();
    });
}

fn save_of(world: &World, name: &str) -> Save {
    let path = world.save_path(name);
    let bytes = fs::read(&path).unwrap_or_else(|why| panic!("{}: {why}", path.display()));
    Save::decode(&bytes).unwrap()
}

fn types(client: &mut Client, line: &str, expected: &str) -> String {
    client.send(line);
    client.expect(expected)
}

/// What the time away has cost, each time that they came into the game in this connection.
fn bills(client: &Client) -> Vec<String> {
    let text = client.transcript();
    let is_a_bill = |line: &&str| line.starts_with("Rent ") || line.starts_with("Char re");
    let lines = text.lines().map(str::trim).filter(is_a_bill);
    lines.map(str::to_owned).collect()
}

/// The way of the first milestone: somebody is made, comes in, looks, walks, speaks, and quits.
#[test]
fn a_newcomer_plays_and_is_saved() {
    on_both("newcomer", |server| {
        let mut ann = server.connect();
        ann.create("propann", PASSWORD);
        let made = save_of(server.world, "propann");
        assert_eq!(made.name, b"Propann");
        ann.enter_game();
        types(&mut ann, "look", PHOENIX);
        let below = types(&mut ann, "down", "Exits:");
        assert!(!below.contains(PHOENIX), "still there:\n{below}");
        types(&mut ann, "say hello", "You say 'hello'");
        // Nobody was in the game before they came from the menu.
        ann.quit();
        ann.enter_game();
        assert_eq!(bills(&ann), ["Rent 0 for 0.0 hours"; 2]);
        ann.leave();
        let left = save_of(server.world, "propann");
        assert_eq!((&left.name, left.birth), (&made.name, made.birth));
        assert!(left.level.iter().any(|level| *level > 0), "{left:?}");
        // They come back with the same password, and with no other.
        let mut ann = server.connect();
        ann.send("propann");
        ann.expect("Password: ");
        types(&mut ann, "simsim", "Wrong password.");
        ann.expect("Password: ");
        types(&mut ann, PASSWORD, "PRESS RETURN: ");
        types(&mut ann, "", "Pick one: ");
        ann.enter_game();
        assert_eq!(bills(&ann), ["Char reconnecting after auto-rent"]);
        ann.leave();
    });
}

/// Two who hear each other. One loses the link and finds the body where it was. Then the player comes
/// again while they are connected, and the end of the old connection, which comes last, changes nothing.
#[test]
fn a_body_waits_for_its_player() {
    on_both("two", |server| {
        let [mut ann, mut bob] = ["propann", "propbob"].map(|name| {
            let mut client = server.connect();
            client.create(name, PASSWORD);
            client.enter_game();
            client
        });
        bob.send("say hello");
        ann.expect("Propbob says 'hello'");
        bob.hang_up();
        ann.expect("Propbob has lost ");

        let comes = |question: &str| {
            let mut bob = server.connect();
            types(&mut bob, "propbob", question);
            types(&mut bob, PASSWORD, "Reconnecting.");
            bob
        };
        let mut old = comes("Password: ");
        ann.expect("Propbob has reconnected.");
        types(&mut old, "say back", "You say 'back'");
        ann.expect("Propbob says 'back'");

        let mut new = comes("Enter Password:");
        types(&mut new, "say again", "You say 'again'");
        ann.expect("Propbob says 'again'");
        old.hang_up();
        types(&mut new, "say still", "You say 'still'");
        let heard = ann.expect("Propbob says 'still'");
        assert!(!heard.contains("has lost"), "{heard}");
        new.leave();
        ann.leave();
        save_of(server.world, "propbob");
    });
}

/// From the room where a newcomer begins to the bank of the first city, and from there to the general store.
const TO_THE_BANK: [&str; 6] = ["down", "down", "south", "south", "up", "west"];
const TO_THE_STORE: [&str; 4] = ["east", "down", "down", "south"];
/// From the room where a newcomer begins to the board that is for everybody.
const TO_THE_BOARD: [&str; 5] = ["down", "down", "north", "north", "north"];

fn walks(client: &mut Client, way: &[&str], to: &str) {
    for step in way {
        types(client, step, "Exits:");
    }
    types(client, "look", to);
}

/// What the whole story of the shop and the bank leaves them, in hand and in the bank.
fn gold_of(world: &World, name: &str) -> (i32, i32) {
    let points = save_of(world, name).points;
    (points.gold, points.bank)
}

/// A keeper and the bank take the words that mean nothing anywhere else, and the gold goes where they say.
///
/// They trade in bags. One in 25 new lights, weapons, wands and pieces of armor has more in its name, such
/// as "a torch of Loiterers". A container never has: `add_random_obj`.
#[test]
fn a_keeper_sells_and_the_bank_keeps() {
    const NOT_HERE: &str = "Sorry, but you cannot do that here!";
    on_both("trade", |server| {
        let mut ann = server.connect();
        ann.create("propann", PASSWORD);
        let mut save = save_of(server.world, "propann");
        save.points.gold = 1000;
        fs::write(server.world.save_path("propann"), save.encode()).unwrap();
        ann.enter_game();
        types(&mut ann, "list", NOT_HERE);
        types(&mut ann, "balance", NOT_HERE);

        walks(&mut ann, &TO_THE_BANK, "Bank of Sanctuary");
        types(&mut ann, "balance", "Your balance is 0.");
        types(&mut ann, "deposit 2000", "You don't have enough for that!");
        types(&mut ann, "deposit 900", "Your balance is 900.");
        assert_eq!(gold_of(server.world, "propann"), (100, 900));
        types(
            &mut ann,
            "withdraw 901",
            "You don't have enough in the bank",
        );
        types(&mut ann, "withdraw 100", "Your balance is 800.");
        types(&mut ann, "list", NOT_HERE);

        walks(&mut ann, &TO_THE_STORE, "General Store");
        types(&mut ann, "balance", NOT_HERE);
        let wares = types(&mut ann, "list", "A bag for 3 ");
        assert!(wares.contains("You can buy:"), "{wares}");
        types(
            &mut ann,
            "buy crown",
            "Haven't got that on storage - try list!",
        );
        types(&mut ann, "buy bag", "You buy a bag");
        types(
            &mut ann,
            "value bag",
            "I'll give you 0 gold coins for that!",
        );
        types(&mut ann, "sell bag", "The shopkeeper now has a bag.");
        // The one that every newcomer has is worth nothing.
        types(&mut ann, "sell bag", "I don't buy THAT,");
        types(&mut ann, "cast 'light'", "No magic here - kid!");
        ann.leave();
        assert_eq!(gold_of(server.world, "propann"), (197, 800));
    });
}

/// Whoever kills players cannot use the bank, and now and then somebody comes to hunt them. For level 50
/// nobody can come.
#[test]
fn the_bank_sends_a_hunter() {
    const PKILLER: i32 = 1 << 3;
    /// It is so 9 times in 100. That it never is in so many is less likely than 1 in a million.
    const MOST: usize = 200;
    let story = [
        ("propann", 1, "Launching bounty hunter 12010"),
        ("propben", 50, "Problem loading bounty hunter: 10760"),
    ];
    on_both("hunter", |server| {
        for (name, level, told) in story {
            let mut killer = server.connect();
            killer.create(name, PASSWORD);
            // Whoever comes for the first time has no flags yet, whatever their save says.
            killer.enter_game();
            killer.quit();
            let mut save = save_of(server.world, name);
            save.flags |= PKILLER;
            let class = save.level.iter().position(|level| *level > 0);
            save.level[class.expect("they have a class")] = level;
            // On the way there the guards of the city would kill them.
            save.home = BANK;
            fs::write(server.world.save_path(name), save.encode()).unwrap();
            killer.enter_game();
            types(&mut killer, "look", "Bank of Sanctuary");
            let is_hunted = (0..MOST).any(|_| {
                types(&mut killer, "balance", "a poster on the wall.");
                server.world.log().contains(told)
            });
            assert!(is_hunted, "{told}: {}", tail(&server.world.log(), 30));
            killer.leave();
        }
    });
}

/// What somebody asks about themselves and about others, and shows them.
#[test]
fn people_ask_and_show() {
    on_both("asks", |server| {
        let [mut ann, mut bob] = ["propann", "propbob"].map(|name| {
            let mut client = server.connect();
            client.create(name, PASSWORD);
            client.enter_game();
            client
        });
        let score = types(&mut ann, "score", "You own ");
        assert!(score.contains("You are Propann"), "{score}");
        types(&mut ann, "consider propbob", "borrow a cross and a shovel?");
        types(&mut ann, "consider self", "Very easy indeed!");
        types(&mut ann, "consider nobody", "Consider killing who?");
        types(&mut ann, "pkill on", "You must be in a clan");
        types(&mut ann, "pkill stat", "Your pkill flag is OFF");
        let players = types(&mut ann, "who", "Total visible players: 2");
        assert!(players.contains("Propbob"), "{players}");
        types(&mut ann, "whozone", "Propbob");
        // Nobody is meant by what somebody types.
        ann.send("emote waves at $N");
        bob.expect("Propann waves at $N");
        bob.send(": bows");
        ann.expect("Propbob bows");
        ann.leave();
        bob.leave();
    });
}

/// Comes into the game, new or not, and walks to the board that is for everybody.
fn at_the_board(server: &Server, name: &str, is_new: bool) -> Client {
    let mut client = server.connect();
    if is_new {
        client.create(name, PASSWORD);
    } else {
        types(&mut client, name, "Password: ");
        types(&mut client, PASSWORD, "PRESS RETURN: ");
        types(&mut client, "", "Pick one: ");
    }
    client.enter_game();
    walks(&mut client, &TO_THE_BOARD, "The Writing Room");
    client
}

/// What somebody writes on a board is there for others when it ends, also when they lose the link in the
/// middle, and when the server has started again.
#[test]
fn a_message_stays_on_the_board() {
    both("board", |world, build| {
        let server = ready(world, build, |_| ());
        let mut ann = at_the_board(&server, "propann", true);
        let mut bob = at_the_board(&server, "propbob", true);
        let list = types(&mut bob, "look at board", " messages on the board.");
        let count = list.split("There are ").nth(1).unwrap();
        let count: usize = count.split(' ').next().unwrap().parse().unwrap();
        // The rest of a long list.
        bob.send("q");
        for (n, ends) in [(1, true), (2, false)] {
            let write = format!("write for {n} friends");
            types(&mut ann, &write, "Write your message.");
            types(&mut bob, "write another", "someone has stolen the pen");
            ann.send(format!("The text of {n}."));
            if ends {
                ann.send("@");
                types(&mut ann, "save", "Saving.");
            } else {
                ann.hang_up();
                bob.expect("Propann has lost ");
            }
            let read = format!("read {}", count + n);
            let text = types(&mut bob, &read, &format!("The text of {n}."));
            assert!(
                text.contains(&format!("Propann/  for {n} friends")),
                "{text}"
            );
        }
        bob.leave();
        server.stop();
        let server = ready(world, build, |_| ());
        let mut bob = at_the_board(&server, "propbob", false);
        types(&mut bob, &format!("read {}", count + 2), "The text of 2.");
        bob.leave();
        server.stop();
    });
}

/// Two kill somebody together. The one strikes, the other helps, and both learn by it. The corpse of the
/// dead lies there.
#[test]
fn two_kill_somebody() {
    on_both("fights", |server| {
        let names = ["propann", "propbob"];
        for name in names {
            let mut save = plain_character(name);
            (save.home, save.flags) = (ARMORY, 0);
            (save.points.hit, save.points.max_hit) = (30_000, 30_000);
            (save.points.exp, save.points.damroll) = (LITTLE, 20);
            fs::write(server.world.save_path(name), save.encode()).unwrap();
        }
        let [mut ann, mut bob] = names.map(|name| {
            let mut client = server.connect();
            client.log_in(name, playable::PASSWORD);
            client.enter_game();
            client
        });

        types(&mut ann, "hit", "Hit who?");
        types(&mut ann, "hit nobody", "They aren't here.");
        types(&mut ann, "hit self", "You hit yourself..OUCH!.");
        types(&mut ann, "flee", "From whom are you fleeing?");
        types(&mut bob, "assist propann", "not fighting anyone.");
        types(&mut bob, "rescue propann", "But nobody is fighting ");
        types(&mut bob, "follow propann", "You now follow Propann.");
        types(&mut ann, "group self", "You are now a member of ");
        types(&mut ann, "group propbob", "Propbob is now in your group!");
        ann.send("kill armorer");
        bob.expect("Propann ");
        types(&mut bob, "assist propann", "the armorer");
        types(
            &mut bob,
            "assist propann",
            "You have your hands full right now",
        );
        for client in [&mut ann, &mut bob] {
            client.expect("the armorer is dead!");
        }
        types(&mut ann, "look", "corpse of the armorer");
        for (mut client, name) in [(ann, names[0]), (bob, names[1])] {
            client.leave();
            assert!(save_of(server.world, name).points.exp > LITTLE, "{name}");
        }
    });
}

/// The disk of the log is full. The game goes on all the same.
#[test]
fn the_game_goes_on_without_a_log() {
    both("full", |world, build| {
        let full = || fs::File::options().write(true).open("/dev/full").unwrap();
        let mut server = world.launch(build, |command| {
            World::hurry(command, QUICK);
            command.stdout(full()).stderr(full());
        });
        // It cannot say when it is ready.
        let start = Instant::now();
        let mut ann = loop {
            let ended = server.ended();
            assert_eq!(ended, None, "{build:?} ended");
            assert!(start.elapsed() < Duration::from_secs(90), "{build:?}");
            match server.try_connect() {
                Some(client) => break client,
                None => sleep(Duration::from_millis(50)),
            }
        };
        ann.create("propann", PASSWORD);
        ann.enter_game();
        types(&mut ann, "say hello", "You say 'hello'");
        ann.leave();
        save_of(world, "propann");
        assert_eq!(world.log(), "", "{build:?} could write");
        server.stop();
    });
}

/// Somebody new, who is a god as they come into the game.
fn a_god(server: &Server, name: &str) -> Client {
    /// `GCMD_REDIT`
    const COMMANDS: i32 = 1 << 1;
    let mut god = server.connect();
    god.create(name, PASSWORD);
    let mut save = save_of(server.world, name);
    (save.trust, save.god_info[1]) = (9, COMMANDS);
    fs::write(server.world.save_path(name), save.encode()).unwrap();
    god.enter_game();
    god
}

/// Gods write one text for everybody at a time. Nobody changes meanwhile which one it is, it waits until it
/// is in its file, and whoever has written nothing has nothing for a file.
#[test]
fn gods_write_the_news() {
    const SAVED_NOT: &str = "It could not be saved, and the log says why.";
    on_both("news", |server| {
        let mut ann = a_god(server, "propann");
        let mut ben = a_god(server, "propben");
        let file = |name: &str| server.world.lib().join(name);
        let today = fs::read(file("motd")).unwrap();
        types(&mut ann, "fsave", "There is no file to be saved.");

        types(&mut ann, "fedit news", "Writing news.");
        let refused = types(&mut ben, "fedit motd", "writing a message.");
        assert!(refused.contains("Someone is currently"), "{refused}");
        ann.send("It rains.");
        ann.send("@");
        types(&mut ann, "fedit", "fedit report: show what's ready");
        types(&mut ann, "fedit report", "Filename: news");

        // Nothing takes the place of a folder.
        fs::remove_file(file("news")).unwrap();
        fs::create_dir(file("news")).unwrap();
        types(&mut ben, "fsave", SAVED_NOT);
        fs::remove_dir(file("news")).unwrap();
        types(&mut ben, "fsave", "NEWS saved.");
        types(&mut ben, "news", "It rains.");
        assert_eq!(fs::read(file("news")).unwrap(), b"It rains.\n\r");
        assert_eq!(fs::read(file("motd")).unwrap(), today);

        types(&mut ann, "fedit imotd", "Writing imotd.");
        ann.hang_up();
        ben.expect("Propann has lost ");
        types(&mut ben, "fsave", "There is no file to be saved.");
        types(&mut ben, "fedit imotd", "Writing imotd.");
        ben.send("Mend the clock.@");
        types(&mut ben, "fsave", "IMOTD saved.");
        ben.leave();
        let mut ben = server.connect();
        types(&mut ben, "propben", "Password: ");
        types(&mut ben, PASSWORD, "Mend the clock.");
        types(&mut ben, "", "Pick one: ");
        ben.leave_menu();
    });
}

/// No more files than these can be open: enough to load the world and for some connections.
const FEW_FILES: libc::rlim_t = 12;

fn has_few_files(command: &mut Command) {
    let few = || {
        let limit = libc::rlimit {
            rlim_cur: FEW_FILES,
            rlim_max: FEW_FILES,
        };
        // SAFETY: setrlimit(2) reads one struct, and is allowed after a fork.
        match unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) } {
            0 => Ok(()),
            _ => Err(io::Error::last_os_error()),
        }
    };
    // SAFETY: `few` allocates nothing and takes no lock.
    unsafe { command.pre_exec(few) };
}

/// Whoever finds no room waits until somebody leaves. The log says why once, and not in each pulse.
#[test]
fn whoever_cannot_be_let_in_waits() {
    const GREETING: &str = "wish to be known? ";
    let world = World::new("few-files");
    let server = ready(&world, Build::Port, has_few_files);
    let mut clients: Vec<_> = (0..FEW_FILES).map(|_| server.dial(false)).collect();
    let mut first = clients.remove(0);
    first.expect(GREETING);
    let mut last = clients.pop().unwrap();
    let is_let_in = last.wait_for(&[GREETING], Duration::from_secs(1));
    assert!(is_let_in.is_none(), "there was room for all");
    let refused = || world.log().matches("Nobody can be let in: ").count();
    assert_eq!(refused(), 1, "{}", world.log());

    first.hang_up();
    drop(clients);
    last.expect(GREETING);
    server.stop();
    world.delete();
}
