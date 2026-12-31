//! Items sent by `post` to somebody who is not in the game wait in a file until they type
//! `receive` (`mail.c`). Without a folder `mail/` in the world's files, which the shipped ones
//! do not have, the server stores nothing, so each world here gets one.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use conformance::compile::Build;
use conformance::save::{Object, Save};
use conformance::server::{Client, Server, World};

use crate::game::{enter, new_reports, person};
use crate::side_by_side;
use crate::sweep::{QUIET_ROOM, assert_indoors, sheltered};

const SENDER: &str = "propsender";
const FRIEND: &str = "propfriend";
/// Nobody can read what they have.
const DAMAGED: &str = "propdamaged";
const PRICE: i32 = 500;
const SENT: [&str; 4] = ["needle", "letter", "relic", "box"];
const TUNE: &str = "The box plays a sad tune.";
/// What each pulse of the servers takes here at least, in microseconds.
// Each check of a shortened file takes a separate pulse. Keep every cut, with a shorter clock.
const PULSE: u32 = 5_000;

fn item(vnum: i16, name: &str) -> Object {
    Object {
        vnum,
        type_flag: 5,
        wear_flags: 1 | 8192,
        weight: 3,
        level: 1,
        durability: 100,
        name: name.into(),
        short: format!("a {name}").into(),
        description: format!("A {name} lies here.").into(),
        position: -1,
        ..Object::default()
    }
}

/// What a dagger, a note and a relic can have that is not in the file of items: all that is here,
/// also numbers (from 32060 on) that the world does not know.
fn things() -> Vec<Object> {
    let mut things = vec![
        Object {
            value: [0, 3, 9, 7],
            extra_flags: 64, // magic
            affects: [(18, 3), (19, 5), (0, 0), (0, 0), (0, 0)],
            ..item(3020, "needle")
        },
        Object {
            type_flag: 16,
            wear_flags: 1,
            action: b"Meet me at the pier.\n\rBring the dagger.\n\r".to_vec(),
            ..item(18, "letter")
        },
        Object {
            value: [1, 2, 3, 4],
            timer: 40,
            affects: [(1, 1), (0, 0), (0, 0), (0, 0), (0, 0)],
            ..item(32060, "relic")
        },
        Object {
            type_flag: 23,        // it is heard,
            value: [10, 0, 0, 0], // every so many pulses, one time in six
            action: TUNE.into(),
            ..item(32062, "box")
        },
    ];
    for (ident, thing) in (1..).zip(&mut things) {
        thing.ident = ident;
    }
    things
}

/// Tells a story on both servers. The C++ one has the sanitizers.
fn on_both(story: impl Fn(Build) + Sync) {
    let story = &story;
    let told = |build| Box::new(move || story(build)) as Box<dyn FnOnce() + Send>;
    side_by_side([Build::Sanitize, Build::Port].map(told).into());
}

fn world(label: &str, build: Build) -> World {
    let world = sheltered(&format!("{label}-{build:?}"), &[QUIET_ROOM]);
    fs::create_dir_all(world.lib().join("mail/p")).unwrap();
    person(&world, FRIEND, |save| save.abilities = [18; 7]);
    person(&world, SENDER, |save| {
        save.level = [0; 16];
        save.level[2] = 40;
        save.max_level = save.level;
        save.points.gold = 10 * PRICE;
        save.objects = things();
    });
    world
}

fn start(world: &World, build: Build) -> Server<'_> {
    let mut server = world.launch(build, |command| {
        World::hurry(command, PULSE); // it reads one line of each player per pulse
        if build == Build::Sanitize {
            world.watch(command, build);
        }
    });
    assert!(server.wait_until_ready(), "{}", world.log());
    server
}

fn letters(world: &World) -> PathBuf {
    world.lib().join("mail/p").join(format!("{FRIEND}.mail"))
}

/// The usual marker is a save, which could hide a missing write by
/// the command itself. Inventory also comes a pulse later and only reads.
fn shown(client: &mut Client, command: &str) -> String {
    client.send(command);
    client.send("inventory");
    client.expect("You are carrying:")
}

fn owns(world: &World, client: &mut Client, name: &str) -> (Vec<Object>, i32) {
    client.send("save");
    client.expect("Saving.");
    saved(world, name)
}

/// What the character has in its save, apart from the places, in a fixed order; and its gold.
fn saved(world: &World, name: &str) -> (Vec<Object>, i32) {
    let save = Save::decode(&fs::read(world.save_path(name)).unwrap()).unwrap();
    let mut objects = save.objects;
    for object in &mut objects {
        object.ident = 0;
    }
    objects.sort_by(|a, b| a.name.cmp(&b.name));
    (objects, save.points.gold)
}

/// Every hour of the game takes one from what perishes. Since `then`, when they had it, no more hours
/// can have begun than this allows: no pulse is shorter than [`PULSE`], and an hour has 300.
fn forget_the_hours(now: &mut [Object], had: &[Object], then: Instant) {
    let hour = Duration::from_micros(u64::from(PULSE * 300));
    let begun = then.elapsed().as_micros() / hour.as_micros() + 1;
    for (now, had) in now.iter_mut().zip(had) {
        let passed = i128::from(had.timer) - i128::from(now.timer);
        if now.timer > 0 && (1..=begun as i128).contains(&passed) {
            now.timer = had.timer;
        }
    }
}

/// Both stories post the same four things. Each cut of the file costs a separate
/// exchange with the running server, so the second story continues at the first
/// cut where two complete letters are waiting.
struct Posted {
    then: Instant,
    sent: Vec<Object>,
    ends: Vec<usize>,
    whole: Vec<u8>,
}

fn post(world: &World, server: &Server<'_>, problems: &mut Vec<String>) -> (Client, Posted) {
    let mut sender = enter(server, SENDER);
    let then = Instant::now();
    let (sent, gold) = owns(world, &mut sender, SENDER);
    assert_eq!(sent.len(), 4);
    let mut ends = vec![0];
    let mut remaining = sent.clone();
    let mut purse = gold;
    for name in SENT {
        let said = shown(&mut sender, &format!("post {name} {FRIEND}"));
        if !said.contains(&format!("You give her {PRICE} coins, and a a {name}.")) {
            problems.push(format!("post {name}: {said}"));
        }
        remaining.retain(|thing| thing.name != name.as_bytes());
        purse -= PRICE;
        let (mut bag, coins) = saved(world, SENDER);
        forget_the_hours(&mut bag, &remaining, then);
        assert_eq!(bag, remaining, "post {name}");
        assert_eq!(coins, purse, "post {name}");
        ends.push(fs::metadata(letters(world)).map_or(0, |file| file.len() as usize));
    }
    let left = owns(world, &mut sender, SENDER);
    if left != (Vec::new(), gold - 4 * PRICE) {
        problems.push(format!("the sender has {left:?} of {gold}"));
    }

    assert!(ends.windows(2).all(|pair| pair[0] < pair[1]));
    let whole = fs::read(letters(world)).unwrap();
    (
        sender,
        Posted {
            then,
            sent,
            ends,
            whole,
        },
    )
}

fn check_cuts(
    world: &World,
    friend: &mut Client,
    posted: &Posted,
    cuts: std::ops::Range<usize>,
    problems: &mut Vec<String>,
) {
    let Posted { ends, whole, .. } = posted;
    let near_an_end = |cut: usize| ends.iter().any(|&end| cut.abs_diff(end) < 3);
    for cut in cuts.filter(|&cut| cut % 7 == 0 || near_an_end(cut)) {
        fs::write(letters(world), &whole[..cut]).unwrap();
        let answer = match ends[1..].iter().filter(|&&end| end <= cut).count() {
            0 => "Nope... nothing for you.".into(),
            count => format!("You have {count} items waiting in storage."),
        };
        friend.send("check");
        if friend
            .wait_for(&[&answer], Duration::from_secs(5))
            .is_none()
        {
            problems.push(format!("cut to {cut} of {}: not {answer:?}", whole.len()));
            break;
        }
    }
}

/// A cut in either of the first two letters leaves nothing or just the first one.
#[test]
fn mail_counts_only_complete_letters() {
    on_both(|build| {
        let world = world("first-mail", build);
        let server = start(&world, build);
        let mut problems = Vec::new();
        let (_sender, posted) = post(&world, &server, &mut problems);
        let mut friend = enter(&server, FRIEND);
        check_cuts(
            &world,
            &mut friend,
            &posted,
            0..posted.ends[2],
            &mut problems,
        );
        problems.extend(new_reports(&world));
        drop(server);
        assert!(problems.is_empty(), "{problems:#?}");
        if build == Build::Sanitize {
            world.shows_commands("mail::mail_counts_only_complete_letters");
        }
        world.delete();
    });
}

/// Cuts in the last two letters leave the earlier ones. Damage inside a complete
/// letter stops delivery. With the whole file the elf brings exactly what was sent.
#[test]
fn mail_brings_what_was_sent() {
    on_both(brings);
}

fn brings(build: Build) {
    let world = world("mail", build);
    let mut server = start(&world, build);
    let mut problems = Vec::new();
    let (mut sender, posted) = post(&world, &server, &mut problems);
    let mut friend = enter(&server, FRIEND);
    let (_, old_gold) = owns(&world, &mut friend, FRIEND);
    check_cuts(
        &world,
        &mut friend,
        &posted,
        posted.ends[2]..posted.whole.len(),
        &mut problems,
    );
    let Posted {
        then,
        sent,
        ends,
        whole,
    } = posted;
    // The second letter does not begin as one does. Nobody loses anything by it.
    let mut before = whole.clone();
    before[ends[1]] = b'x';
    fs::write(letters(&world), &before).unwrap();
    let nothing = "Sorry, I have nothing in storage for you.";
    for (client, command, answer) in [
        (&mut friend, "receive".to_owned(), nothing),
        (
            &mut sender,
            format!("post dagger {FRIEND}"),
            "Hmmmm, you have no dagger.",
        ),
    ] {
        let said = shown(client, &command);
        if !said.contains(answer) {
            problems.push(format!("{command}: {said}"));
        }
    }
    if fs::read(letters(&world)).unwrap() != before {
        problems.push("a damaged file was changed".into());
    }

    fs::write(letters(&world), &whole).unwrap();
    let said = shown(&mut friend, "receive");
    let (mut arrived, coins) = saved(&world, FRIEND);
    forget_the_hours(&mut arrived, &sent, then);
    assert_eq!(coins, old_gold);
    assert_eq!(arrived, sent);
    let mut rest = said.as_str();
    assert_eq!(said.matches("She hands you ").count(), SENT.len());
    for name in SENT {
        let line = format!("She hands you a {name} from Propsender.");
        rest = rest.split_once(&line).unwrap_or_else(|| panic!("{said}")).1;
    }
    if !rest.contains("she vanishes with a POP!") {
        problems.push(format!("receive: {said}"));
    }
    let patience = Duration::from_secs(20);
    if friend.wait_for(&[TUNE], patience).is_none() {
        problems.push("the box plays no more".into());
    }
    let (mut got, _) = owns(&world, &mut friend, FRIEND);
    let log = world.log();
    for who in ["Propsender", "Propfriend"] {
        for what in ["relic", "box"] {
            let made = format!("{who}: Made {what} from whole cloth!");
            assert_eq!(log.matches(&made).count(), 1, "{made}");
        }
    }
    forget_the_hours(&mut got, &sent, then);
    if got != sent {
        problems.push(format!("sent {sent:#?}\nbut brought {got:#?}"));
    }
    if letters(&world).exists() || server.ended().is_some() {
        problems.push("the letters are still there, or the server is not".into());
    }
    problems.extend(new_reports(&world));
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    if build == Build::Sanitize {
        world.shows_commands("mail::mail_brings_what_was_sent");
    }
    world.delete();
}

/// Nothing is stored where it could not be found or written again: the sender keeps it.
#[test]
fn what_cannot_be_stored_stays_with_its_owner() {
    on_both(cannot_be_stored);
}

fn cannot_be_stored(build: Build) {
    let world = world("no-mail", build);
    let mut server = start(&world, build);
    let mut sender = enter(&server, SENDER);
    assert_indoors(&mut sender);
    let then = Instant::now();
    let before = owns(&world, &mut sender, SENDER);
    let mut problems = Vec::new();
    if build == Build::Port {
        // The sender's temporary save is unavailable. The mailbox is writable.
        // Look at both primaries before the next save can change either of them.
        let blocked = world.save_path(SENDER).with_extension("tmp");
        assert!(!letters(&world).try_exists().unwrap());
        let needles = before.0.iter().filter(|o| o.name == b"needle".as_slice());
        assert_eq!(needles.count(), 1);
        fs::create_dir(&blocked).unwrap();
        let said = shown(&mut sender, &format!("post needle {FRIEND}"));
        let original = saved(&world, SENDER);
        let letter = fs::read(letters(&world));
        fs::remove_dir(blocked).unwrap();

        assert!(
            world
                .log()
                .contains("Delivery decision: Finished { owner: Previous")
        );
        assert_eq!(original, before);
        assert!(
            matches!(letter, Err(e) if e.kind() == std::io::ErrorKind::NotFound),
            "mail appeared while the sender's save still held the needle: {said}"
        );
        assert!(said.contains("Sorry, I am unable to store mail at this time."));
        assert!(!said.contains("She smiles and melts into the earth."));
        let mut after = owns(&world, &mut sender, SENDER);
        forget_the_hours(&mut after.0, &before.0, then);
        assert_eq!(after, before);
    }
    let mut refused = |why: &str| {
        let said = shown(&mut sender, &format!("post needle {FRIEND}"));
        if !said.contains("Sorry, I am unable to store mail at this time.") {
            problems.push(format!("{why}: {said}"));
        }
        let mut after = owns(&world, &mut sender, SENDER);
        forget_the_hours(&mut after.0, &before.0, then);
        if after != before {
            problems.push(format!("{why}: {before:?}\nbecame {after:?}"));
        }
    };

    // One of the server before patch 0133, and what is no letter at all.
    for old in ["305419782\nSomebody\npropfriend\n0\n3020\n", "3054x"] {
        fs::write(letters(&world), old).unwrap();
        refused(old);
        assert_eq!(fs::read(letters(&world)).unwrap(), old.as_bytes());
    }
    fs::remove_file(letters(&world)).unwrap();
    // No new file can be there.
    let in_the_way = letters(&world).with_extension("mail.tmp");
    fs::create_dir(&in_the_way).unwrap();
    refused("in the way");
    assert!(!letters(&world).exists());
    fs::remove_dir(&in_the_way).unwrap();

    // Half a letter, as the server left it when it was killed: another one takes its place.
    let half = "305419783\nSomebody\npropfriend\n0\n0000000000\n\x01\x02";
    fs::write(letters(&world), half).unwrap();
    let said = shown(&mut sender, &format!("post needle {FRIEND}"));
    if !said.contains("She smiles and melts into the earth.") {
        problems.push(format!("half a letter: {said}"));
    }
    let now = fs::read(letters(&world)).unwrap();
    if !now.starts_with(b"305419783\nPropsender\npropfriend\n") {
        problems.push(format!("half a letter is still there: {now:?}"));
    }
    if !world
        .log()
        .contains("half a letter for propfriend is taken away")
    {
        problems.push("nothing in the log about half a letter".into());
    }
    if server.ended().is_some() {
        problems.push("the server ended".into());
    }
    problems.extend(new_reports(&world));
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.delete();
}

/// For somebody who is in the game but carries too much, the item waits, and they are told. Then
/// it is put on the floor. It waits for somebody, too, of whose save only the items are damaged.
#[test]
fn mail_waits_for_who_carries_too_much() {
    on_both(waits);
}

fn waits(build: Build) {
    let world = world("heavy-mail", build);
    person(&world, FRIEND, |save| {
        save.points.gold = 41;
        save.objects = vec![Object {
            weight: 5_000,
            ident: 1,
            ..item(32061, "boulder")
        }];
    });
    person(&world, DAMAGED, |save| save.objects = things());
    let mut server = start(&world, build);
    let mut save = fs::read(world.save_path(DAMAGED)).unwrap();
    // The header says there where the items begin.
    let items = i32::from_le_bytes(save[12..16].try_into().unwrap());
    save.truncate(items as usize + 50);
    fs::write(world.save_path(DAMAGED), save).unwrap();
    let mut sender = enter(&server, SENDER);
    let mut friend = enter(&server, FRIEND);
    let before = owns(&world, &mut friend, FRIEND);
    assert_eq!(before.0.len(), 1);
    assert_eq!(before.0[0].name.as_slice(), b"boulder");
    let mut problems = Vec::new();
    let mut tell = |client: &mut Client, command: &str, answer: &str| {
        let said = shown(client, command);
        if !said.contains(answer) {
            problems.push(format!("{command}: {said}"));
        }
    };
    let lists = world.lib().join("eqlist.d/p");
    fs::create_dir_all(&lists).unwrap();
    let from = lists.join(SENDER);
    let to = lists.join(FRIEND);
    fs::write(&to, b"waiting").unwrap();
    let post = format!("post needle {FRIEND}");
    tell(&mut sender, &post, "She smiles and melts into the earth.");
    // Posting updates the sender's list, never the mailbox owner's.
    let posted = fs::read_to_string(&from).unwrap();
    assert!(posted.contains(" - letter\n") && !posted.contains(" - needle\n"));
    assert_eq!(fs::read(&to).unwrap(), b"waiting");
    tell(
        &mut friend,
        "check",
        "You have a package waiting in storage.",
    );
    // A blocked save must leave even a heavy parcel in its letter.
    let waiting = fs::read(letters(&world)).unwrap();
    let blocked = world.save_path(FRIEND).with_extension("tmp");
    fs::create_dir(&blocked).unwrap();
    tell(
        &mut friend,
        "receive",
        "cannot write down that you have got it",
    );
    fs::remove_dir(&blocked).unwrap();
    assert_eq!(fs::read(letters(&world)).unwrap(), waiting);
    assert_eq!(fs::read(&to).unwrap(), b"waiting");
    assert_eq!(saved(&world, FRIEND), before);
    assert!(!shown(&mut friend, "look").contains("A needle lies here."));

    let floor = "Hey... you can't carry that... here I'll put it on the floor for you.";
    tell(&mut friend, "receive", floor);
    assert_eq!(
        saved(&world, FRIEND),
        before,
        "the floor was saved as his bag"
    );
    assert!(!letters(&world).exists());
    tell(&mut friend, "look", "A needle lies here.");

    // Coins can still change hands. Read both files before either player saves again.
    let carried = fs::read_to_string(&to).unwrap();
    assert!(carried.ends_with(" - boulder\n"));
    // The coins do not change either list. Require a fresh copy of both.
    fs::remove_file(&from).unwrap();
    fs::remove_file(&to).unwrap();
    let purse = saved(&world, SENDER).1;
    tell(&mut sender, &format!("give 37 coins {FRIEND}"), "Ok.");
    assert_eq!(saved(&world, SENDER).1, purse - 37);
    assert_eq!(saved(&world, FRIEND).1, before.1 + 37);
    assert_eq!(fs::read_to_string(&from).unwrap(), posted);
    assert_eq!(fs::read_to_string(&to).unwrap(), carried);
    tell(&mut friend, "look", "gives you 37 gold coins.");
    let (left, _) = owns(&world, &mut friend, FRIEND);
    if left.len() != 1 || server.ended().is_some() {
        problems.push(format!("the friend has {left:?}"));
    }
    let post = format!("post letter {DAMAGED}");
    let said = shown(&mut sender, &post);
    if !said.contains("She smiles and melts into the earth.") {
        problems.push(format!("{post}: {said}"));
    }
    problems.extend(new_reports(&world));
    drop(server);
    assert!(problems.is_empty(), "{problems:#?}");
    world.delete();
}

/// If a player-to-player gift or online mail handoff cannot be written to disk,
/// the server refuses it cleanly and leaves both players' inventories, purses,
/// and saved files unchanged.
#[test]
fn a_refused_gift_or_online_post_leaves_both_players_unchanged() {
    let world = world("gift-refused", Build::Port);
    person(&world, FRIEND, |save| {
        save.points.gold = 41;
        save.objects = Vec::new();
    });
    let server = start(&world, Build::Port);
    let mut sender = enter(&server, SENDER);
    let mut friend = enter(&server, FRIEND);
    let sender_before = saved(&world, SENDER);
    let friend_before = saved(&world, FRIEND);
    let blocked = world.save_path(FRIEND).with_extension("tmp");
    fs::create_dir(&blocked).unwrap();

    // Refused coin gift: both files and in-memory purses stay unchanged.
    let said = shown(&mut sender, &format!("give 37 coins {FRIEND}"));
    assert!(said.contains("nothing changed hands"), "{said}");
    assert_eq!(saved(&world, SENDER), sender_before);
    assert_eq!(saved(&world, FRIEND), friend_before);
    assert!(shown(&mut sender, "gold").contains(&format!("{}", sender_before.1)));
    assert!(shown(&mut friend, "gold").contains(&format!("{}", friend_before.1)));

    // Refused item gift: both files and in-memory inventories stay unchanged.
    let said = shown(&mut sender, &format!("give letter {FRIEND}"));
    assert!(said.contains("nothing changed hands"), "{said}");
    assert_eq!(saved(&world, SENDER), sender_before);
    assert_eq!(saved(&world, FRIEND), friend_before);
    assert!(shown(&mut sender, "examine letter").contains("Meet me at the pier."));
    assert!(!shown(&mut friend, "examine letter").contains("Meet me at the pier."));

    // Refused online mail handoff: sender keeps both the parcel and postage.
    let said = shown(&mut sender, &format!("post letter {FRIEND}"));
    assert!(said.contains("unable to store mail"), "{said}");
    assert_eq!(saved(&world, SENDER), sender_before);
    assert_eq!(saved(&world, FRIEND), friend_before);
    assert!(shown(&mut sender, "examine letter").contains("Meet me at the pier."));
    assert!(!shown(&mut friend, "examine letter").contains("Meet me at the pier."));
    assert!(shown(&mut sender, "gold").contains(&format!("{}", sender_before.1)));

    // Once the disk can write again, gifts and online handoffs succeed cleanly.
    fs::remove_dir(&blocked).unwrap();
    let said = shown(&mut sender, &format!("give 37 coins {FRIEND}"));
    assert!(said.contains("Ok."), "{said}");
    assert_eq!(saved(&world, SENDER).1, sender_before.1 - 37);
    assert_eq!(saved(&world, FRIEND).1, friend_before.1 + 37);
    let said = shown(&mut sender, &format!("give letter {FRIEND}"));
    assert!(said.contains("You give a letter"), "{said}");
    let exam = shown(&mut sender, "examine letter");
    assert!(!exam.contains("Meet me at the pier."), "{exam}");
    let exam = shown(&mut friend, "examine letter");
    assert!(exam.contains("Meet me at the pier."), "{exam}");
    assert_eq!(saved(&world, FRIEND).0.len(), 1);
    assert_eq!(saved(&world, FRIEND).0[0].name.as_slice(), b"letter");
    assert_eq!(saved(&world, SENDER).0.len(), sender_before.0.len() - 1);

    drop((sender, friend, server));
    world.delete();
}
