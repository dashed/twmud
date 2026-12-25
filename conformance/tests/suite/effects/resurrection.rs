//! The resurrection of a player's corpse gives back the experience and the level that the death
//! took, and changes nothing else: not the items and effects that the player has got since, nor
//! their money, aliases and rent, nor the time and place of their last save. That holds wherever
//! the player is: in the game, also with a dropped line, at the menu, half way through a login,
//! or not connected. A god's `chpwd` changes nothing but the password.

use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};

use super::*;
use conformance::playable::AUTO_RENT;
use conformance::session::Game;

/// Where the corpses of players go (RM_MORGUE_HOLDING), and the mortal who resurrects them there.
const MORGUE: i32 = 3032;
const PRIEST: &str = "propfxpriest";
/// SPELL_RESURRECTION, which a cleric has, and what the gods ask of a mortal for it.
const RESURRECTION: usize = 102;
const PRICE: i32 = 15_000;
/// SPELL_POLY_SELF, which a mage has.
const POLYMORPH: usize = 99;
/// The inn whose receptionist is [`RECEPTIONIST`].
const INN: i32 = 3008;
/// What a day there costs the one who is away.
const RENT: i32 = 1000;
/// What the priest is told: it worked, or why not.
const RISEN: &str = "You collapse from the effort";
const NOTHING_TO_UNDO: &str = "The gods like him dead";
const NOBODY: &str = "doesn't appear to be a real pc";
const NOT_NOW: &str = "The gods cannot give this soul back now.";
const NO_CORPSE: &str = "Nothing here by that name.";
const ANSWERS: [&str; 5] = [RISEN, NOTHING_TO_UNDO, NOBODY, NOT_NOW, NO_CORPSE];
/// In every corpse.
const RELIC: &str = "A relic lies here.";

/// Where the owner of the corpse is when the priest resurrects it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Playing,
    /// Their line has dropped, and the character is still in the game.
    LinkDead,
    /// Out of the game, and back in that way afterwards.
    Menu(Out, Back),
    /// Dead a moment ago, in a fight; nothing has happened since.
    Dead,
    /// Asked for the password. The server has read the save by then, but not the items.
    Name,
    /// The password was right.
    Motd,
    /// At the menu, not having played yet.
    LoggedIn,
    /// At the menu, while a second connection is asked for the password to take over.
    TakingOver,
    /// The same, but the second connection never gives the password.
    GivingUp,
    /// Not connected for half a day, which costs rent.
    Away,
}

const OWNERS: [(&str, Place); 14] = [
    ("propraa", Place::Playing),
    ("proprac", Place::LinkDead),
    ("proprae", Place::Menu(Out::Quit, Back::One)),
    ("propraf", Place::Menu(Out::Quit, Back::Six)),
    ("proprag", Place::Menu(Out::Quit, Back::Again)),
    ("proprah", Place::Menu(Out::Rent, Back::One)),
    ("proprai", Place::Menu(Out::CheckIn, Back::Again)),
    ("propraj", Place::Dead),
    ("proprak", Place::Name),
    ("propral", Place::Motd),
    ("propram", Place::LoggedIn),
    ("propran", Place::TakingOver),
    ("proprao", Place::GivingUp),
    ("proprar", Place::Away),
];
/// Plays as an orc, which carries the items and has the effects, but no record of the death.
const SHAPED: &str = "proprab";
/// Quits; then the server cannot write their save, and then not read it.
const UNLUCKY: &str = "proprap";
/// Not connected when a god changes their password.
const LOCKED_OUT: &str = "proprad";
/// Deletes itself, and is being made again.
const REMADE: &str = "propraq";

/// Something carried: `kind` is 12 for a plain thing, 15 for a bag.
fn carried(name: &str, kind: u8, ident: usize, owner: usize) -> Object {
    Object {
        vnum: 8,
        type_flag: kind,
        wear_flags: 1,
        value: [if kind == 15 { 500 } else { 0 }, 0, 0, 0],
        weight: 1,
        durability: 100,
        name: name.into(),
        short: format!("a {name}").into(),
        description: format!("A {name} lies here.").into(),
        position: -1,
        ident: ident as i16,
        owner: owner as i16,
        ..Object::default()
    }
}

/// Make `save` able to change its shape, and strong enough to be resurrected.
fn mage(save: &mut Save) {
    save.class |= 1;
    save.level[0] = 40;
    save.max_level[0] = 40;
    teach(save, POLYMORPH);
    save.points.max_mana = 500;
    save.points.mana = 500;
    save.wimpy = 0;
    save.abilities[5] = 18; // constitution: with 3 or less the spell does nothing
}

fn teach(save: &mut Save, skill: usize) {
    save.skills.resize(save.skills.len().max(skill + 1), (0, 0));
    save.skills[skill] = (90, 0);
}

/// The save that a resurrection should leave: what the death took is back, and nobody can give
/// it back once more.
fn risen(before: &Save) -> Save {
    let mut save = before.clone();
    let Some((class, level, exp)) = save.reserve.take() else {
        return save; // the priest is told so, which is an answer to report
    };
    save.level[usize::from(class)] = level;
    save.points.exp = exp;
    save
}

/// `save`, with what changes by itself while someone plays taken from `other`.
fn settled(save: &Save, other: &Save) -> Save {
    let mut save = save.clone();
    save.logon = other.logon;
    save.played = other.played;
    save.conditions = other.conditions;
    save.points.mana = other.points.mana;
    save.points.hit = other.points.hit;
    save.points.moves = other.points.moves;
    save
}

/// Every field, and the items in any order; not the effects.
fn same_but_effects(problems: &mut Problems, what: &str, seen: &Save, expected: &Save) {
    let fields = |save: &Save| Save {
        objects: Vec::new(),
        affects: Vec::new(),
        ..save.clone()
    };
    let different = fields(seen).differences(&fields(expected));
    problems.same(
        &format!("{what}: fields that differ, as seen and expected"),
        different,
        Vec::new(),
    );
    let names = |save: &Save| -> Vec<String> {
        let names = save.objects.iter().map(|o| o.name.clone());
        let mut names: Vec<_> = names.map(|n| String::from_utf8(n).unwrap()).collect();
        names.sort();
        names
    };
    if names(seen) != names(expected) {
        problems.same(&format!("{what}: items"), names(seen), names(expected));
    } else {
        let (seen, expected) = (seen.items(), expected.items());
        problems.same(&format!("{what}: what the items are"), seen, expected);
    }
}

/// Turn into an orc. One try in ten fails, because no skill counts for more than 90.
fn change_shape(client: &mut Client) {
    loop {
        client.send("cast 'polymorph self' orc");
        let answers = ["You lost your concentration", "You polymorph into"];
        match client.wait_for(&answers, PATIENCE) {
            Some((0, _)) => {}
            Some(_) => return,
            None => panic!("no orc:\n{}", tail(&client.transcript(), 25)),
        }
    }
}

/// The server of one case, with those who are there all the time.
struct Morgue<'a> {
    case: &'a Case,
    world: &'a World,
    server: &'a Server<'a>,
    god: Client,
    priest: Client,
    /// The connections that do not go on: another one of the same player does.
    left: Vec<Client>,
}

impl Morgue<'_> {
    /// `name` dies, and is at the menu. Their corpse, with a relic in it, lies in the morgue.
    fn dead(&mut self, name: &str, death: Death) -> Client {
        self.case.save(self.world, name, |save| {
            mage(save);
            save.objects = vec![carried("relic", 12, 1, 0)];
            if death == Death::Fought {
                save.home = ARENA;
            }
        });
        let mut client = enter(self.server, name);
        die(&mut self.god, &mut client, name, death);
        client
    }

    /// `name` has died, and is back in the game with what the death took still to give back.
    /// They have got items, effects, money and aliases since.
    fn equipped(&mut self, name: &str) -> Client {
        let mut client = self.dead(name, Death::Killed);
        hang_up_at_menu(&mut client);
        let with = self.case.with.clone();
        self.case.save(self.world, name, |save| {
            mage(save);
            save.reserve = Some((2, save.level[2] + 1, 123_456_789));
            save.affects = with;
            save.points.gold = 1_000_000;
            save.aliases = vec![
                (b"kd".to_vec(), b"kill dummy".to_vec()),
                (b"gr".to_vec(), b"get relic".to_vec()),
            ];
            let worn = save.objects.len();
            save.objects.extend([
                carried("bag", 15, worn + 1, 0),
                carried("jewel", 12, worn + 2, worn + 1),
                carried("sceptre", 12, worn + 3, 0),
            ]);
        });
        enter(self.server, name)
    }

    /// Leave a corpse of `name`, and bring its owner to `place`.
    fn bring(&mut self, name: &str, place: Place) -> Client {
        if place == Place::Dead {
            return self.dead(name, Death::Fought);
        }
        let mut client = self.equipped(name);
        match place {
            Place::Playing => {
                stir(&mut [&mut client]);
                return client;
            }
            Place::LinkDead => {
                client.hang_up();
                self.god.expect("has lost");
                return client;
            }
            Place::Menu(out, _) => client.send(out.command()),
            _ => client.send("quit"),
        }
        client.expect("Pick one: ");
        if matches!(place, Place::Menu(..)) {
            return client;
        }
        if matches!(place, Place::TakingOver | Place::GivingUp) {
            let mut second = self.server.connect();
            second.send(name);
            second.expect("Enter Password:");
            if place == Place::TakingOver {
                std::mem::swap(&mut client, &mut second);
            }
            self.left.push(second);
            return client;
        }
        hang_up_at_menu(&mut client);
        if place == Place::Away {
            let mut save = load(self.world, name);
            save.in_room = INN;
            save.rent_cost = RENT;
            save.logon -= 12 * 60 * 60;
            fs::write(self.world.save_path(name), save.encode()).unwrap();
            return client;
        }
        client = self.server.connect();
        client.send(name);
        client.expect("Password: ");
        if place != Place::Name {
            client.send(PASSWORD);
            client.expect("PRESS RETURN: ");
        }
        if place == Place::LoggedIn {
            client.send("");
            client.expect("Pick one: ");
        }
        client
    }

    /// The owner goes on from `place`, until they play as themselves.
    fn go_on(&mut self, mut client: Client, name: &str, place: Place) -> Client {
        match place {
            Place::Playing => {}
            Place::LinkDead => {
                client = self.server.connect();
                client.send(name);
                client.expect("Password: ");
                client.send(PASSWORD);
                client.expect("Reconnecting.");
            }
            Place::Name | Place::TakingOver => {
                client.send(PASSWORD);
                client.expect("PRESS RETURN: ");
                client.send("");
                client.expect("Pick one: ");
                client.enter_game();
            }
            Place::Motd => {
                client.send("");
                client.expect("Pick one: ");
                client.enter_game();
            }
            Place::Menu(_, Back::One) | Place::Dead | Place::LoggedIn | Place::GivingUp => {
                client.enter_game()
            }
            Place::Menu(_, Back::Six) => six(&mut client),
            Place::Menu(_, Back::Again) => {
                hang_up_at_menu(&mut client);
                client = enter(self.server, name);
            }
            Place::Away => client = enter(self.server, name),
        }
        client
    }

    /// The priest casts the spell on the corpse of `name`, and is told one of [`ANSWERS`]. One
    /// try in ten fails.
    fn resurrect(&mut self, name: &str) -> &'static str {
        let answers = [&["You lost your concentration"], &ANSWERS[..]].concat();
        let answer = loop {
            self.priest.send(format!("cast 'resurrection' {name}"));
            match self.priest.wait_for(&answers, PATIENCE) {
                Some((0, _)) => {}
                Some((i, _)) => break ANSWERS[i - 1],
                None => panic!("{name}:\n{}", tail(&self.priest.transcript(), 25)),
            }
        };
        self.god.send(format!("restore {PRIEST}"));
        self.god.expect("Done.");
        self.priest.expect("You have been fully healed");
        answer
    }

    /// The gold of the priest, and what lies in the morgue.
    fn look(&mut self) -> (i32, String) {
        self.priest.send("look");
        self.priest.send("save");
        let seen = self.priest.expect("Saving.");
        // The save is made after it is announced; the next command waits for it.
        self.priest.send("get relic");
        self.priest.send("look");
        self.priest.expect("Festival Preparation Room");
        (load(self.world, PRIEST).points.gold, seen)
    }
}

/// See the top of the file. A resurrection that cannot change the save changes nothing, and
/// costs nothing: when the save cannot be written, or not be read, or when the character that
/// left the corpse is gone.
fn gives_back_what_the_death_took(case: &Case) -> Vec<String> {
    let mut problems = Problems {
        seed: case.seed,
        found: Vec::new(),
    };
    let world = quiet_world("resurrection");
    edit(&world, "tinyworld.mob", DUMMY, |m| dummy(m, 0, DEADLY));
    save_god(&world, &case.base);
    case.save(&world, PRIEST, |save| {
        save.objects.clear();
        save.home = MORGUE;
        save.class = 2;
        save.level = [0; 16];
        save.level[1] = 40;
        save.max_level = save.level;
        save.skills.clear();
        teach(save, RESURRECTION);
        save.points.max_mana = 500;
        save.points.mana = 500;
        save.points.gold = 1_000_000;
    });
    let mut server = world.launch(Build::Normal, |command| World::hurry(command, PULSE_US));
    assert!(server.wait_until_ready(), "{}", tail(&world.log(), 30));
    let mut morgue = Morgue {
        case,
        world: &world,
        server: &server,
        god: enter(&server, GOD),
        priest: enter(&server, PRIEST),
        left: Vec::new(),
    };
    morgue.god.send(format!("load mobile {RECEPTIONIST}"));
    morgue.god.expect("You load");

    for (name, place) in OWNERS {
        let mut client = morgue.bring(name, place);
        let before = load(&world, name);
        let (gold, _) = morgue.look();
        let answer = morgue.resurrect(name);
        problems.same(&format!("{place:?}: the answer"), answer, RISEN);
        let after = load(&world, name);

        // The save that the spell leaves.
        let what = format!("{place:?}: the save");
        let mut expected = risen(&before);
        if matches!(place, Place::Playing | Place::LinkDead) {
            expected = settled(&expected, &after);
            expected.invis_level = after.invis_level; // of one whose line has dropped
            same_time_left(&mut problems, &what, &before, &after);
        } else {
            problems.same(&format!("{what}: effects"), timed(&after), timed(&before));
        }
        same_but_effects(&mut problems, &what, &after, &expected);

        // The corpse has fallen apart, for the usual price, and its owner is with the priest.
        let (gold_left, seen) = morgue.look();
        problems.same(&format!("{place:?}: the price"), gold - gold_left, PRICE);
        let corpse = seen.contains("The corpse of");
        let lies = (corpse, seen.contains(RELIC));
        problems.same(
            &format!("{place:?}: a corpse, and the relic"),
            lies,
            (false, true),
        );
        if place == Place::Playing {
            client.expect("You feel strangely disembodied");
        }

        // The owner goes on, and has it all.
        let mut client = morgue.go_on(client, name, place);
        client.leave();
        let now = load(&world, name);
        let what = format!("{place:?}: back, and out again");
        let mut expected = settled(&risen(&before), &now);
        expected.in_room = AUTO_RENT;
        expected.rent_cost = 0;
        expected.delete_flag = 0; // no longer checked in
        if place == Place::Away {
            expected.points.gold -= RENT / 2;
        }
        same_time_left(&mut problems, &what, &before, &now);
        same_but_effects(&mut problems, &what, &now, &expected);
    }

    let refused = |problems: &mut Problems, morgue: &mut Morgue, name: &str, answer: &str| {
        let bytes = || fs::read(world.save_path(name)).unwrap();
        let (before, (gold, _)) = (bytes(), morgue.look());
        let what = format!("{name}, to be refused");
        let seen = morgue.resurrect(name);
        problems.same(&format!("{what}: the answer"), seen, answer);
        problems.same(
            &format!("{what}: the save is unchanged"),
            bytes() == before,
            true,
        );
        let (gold_left, seen) = morgue.look();
        problems.same(&format!("{what}: the price"), gold - gold_left, 0);
        let corpse = seen.contains("The corpse of");
        problems.same(&format!("{what}: the corpse is still there"), corpse, true);
    };
    let mut shaped = morgue.equipped(SHAPED);
    change_shape(&mut shaped);
    stir(&mut [&mut shaped]);
    refused(&mut problems, &mut morgue, SHAPED, NOTHING_TO_UNDO);
    shaped.send("return");
    shaped.expect("You return to your original form.");
    stir(&mut [&mut shaped]);
    let before = load(&world, SHAPED);
    let answer = morgue.resurrect(SHAPED);
    problems.same("after a return: the answer", answer, RISEN);
    shaped.leave();
    let now = load(&world, SHAPED);
    let what = "risen after a return";
    same_time_left(&mut problems, what, &before, &now);
    same_but_effects(&mut problems, what, &now, &settled(&risen(&before), &now));

    let mut unlucky = morgue.equipped(UNLUCKY);
    unlucky.send("quit");
    unlucky.expect("Pick one: ");
    let path = world.save_path(UNLUCKY);
    let before = load(&world, UNLUCKY);
    let in_the_way = path.with_extension("tmp");
    fs::create_dir(&in_the_way).unwrap();
    refused(&mut problems, &mut morgue, UNLUCKY, NOT_NOW);
    fs::remove_dir(&in_the_way).unwrap();
    let whole = fs::read(&path).unwrap();
    fs::write(&path, &whole[..100]).unwrap();
    refused(&mut problems, &mut morgue, UNLUCKY, NOBODY);
    fs::write(&path, &whole).unwrap();
    // Nothing of that has reached the character at the menu.
    unlucky.enter_game();
    unlucky.leave();
    let now = load(&world, UNLUCKY);
    let what = "refused twice, and back";
    same_but_effects(&mut problems, what, &now, &settled(&before, &now));
    // Whoever may not read the folder cannot flush it. The save is there all the same.
    let folder = path.parent().unwrap();
    let may = fs::metadata(folder).unwrap().permissions();
    fs::set_permissions(folder, fs::Permissions::from_mode(0o300)).unwrap();
    let answer = morgue.resurrect(UNLUCKY);
    fs::set_permissions(folder, may).unwrap();
    problems.same("refused twice, and then: the answer", answer, RISEN);
    let what = "refused twice, and then not";
    same_but_effects(&mut problems, what, &load(&world, UNLUCKY), &risen(&now));

    // The other command that writes back the save of someone who is not there.
    morgue.bring(LOCKED_OUT, Place::Away);
    let before = load(&world, LOCKED_OUT);
    morgue.god.send(format!("chpwd {LOCKED_OUT} changed"));
    stir(&mut [&mut morgue.god]);
    let after = load(&world, LOCKED_OUT);
    let what = "a new password: effects";
    problems.same(what, timed(&after), timed(&before));
    let expected = Save {
        password: after.password.clone(),
        ..before
    };
    same_but_effects(&mut problems, "a new password", &after, &expected);
    let mut locked_out = server.connect();
    locked_out.log_in(LOCKED_OUT, "changed");
    hang_up_at_menu(&mut locked_out);

    // Somebody else, who has only the name of the one who died.
    let mut deleted = morgue.dead(REMADE, Death::Killed);
    deleted.send("5");
    deleted.expect("delete your character");
    deleted.send("y");
    assert!(!deleted.is_open(PATIENCE), "still connected after a delete");
    let mut made = server.connect();
    made.send(REMADE);
    made.expect("(Y/N)? ");
    made.send("y");
    made.expect("Give me a password for ");
    let answer = morgue.resurrect(REMADE);
    problems.same("being made: the answer", answer, NOBODY);
    let there = world.save_path(REMADE).exists();
    problems.same("being made: a save", there, false);
    made.send(PASSWORD);
    made.expect("retype password: ");
    made.send(PASSWORD);
    made.expect("1) ");
    made.make();
    let answer = morgue.resurrect(REMADE);
    problems.same("made again: the answer", answer, NOTHING_TO_UNDO);
    made.enter_game();
    made.leave();
    let made = load(&world, REMADE);
    problems.same("made again: experience", made.points.exp, 0);

    let Morgue {
        mut god,
        mut priest,
        ..
    } = morgue;
    priest.leave();
    god.leave();
    stop(server, &mut problems);
    let stray = world.log().contains("not in people list");
    problems.same("somebody left a room without being in it", stray, false);
    keep_if_wrong(world, problems, case.describe())
}

/// See [`gives_back_what_the_death_took`].
#[test]
fn a_resurrection_changes_only_what_the_death_took() {
    let seed = seed();
    let cases: Vec<Case> = (0..2).map(|i| Case::new(seed + i)).collect();
    let jobs = cases
        .iter()
        .map(|case| {
            Box::new(move || gives_back_what_the_death_took(case))
                as Box<dyn FnOnce() -> _ + Send + '_>
        })
        .collect();
    let found: Vec<String> = side_by_side(jobs).into_iter().flatten().collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The spell brings the player of the corpse to the caster. If that was the caster, it asked for their
/// room when they had left it, and put them into the Void.
#[test]
fn whoever_raises_themselves_stays_with_their_corpse() {
    let mut game = Game::start(Build::Normal);
    game.start_again(1);
    let god = game.make("zorbane");
    game.types(god, "1");
    game.see("set zorbane level 30");
    game.see("kill zorbane");
    game.see("pulse");
    game.types(god, "1");
    game.see(&format!("place zorbane {MORGUE}"));
    game.see("set zorbane trust 9");
    for tries in 0.. {
        assert!(tries < 40, "nobody is raised");
        game.types(god, "restore zorbane");
        let read = game.types(god, "cast 'resurrection' corpse").text();
        if read.contains(RISEN) {
            assert!(read.contains("You feel strangely disembodied"), "{read:?}");
            break;
        }
        assert!(read.contains("You lost your concentration"), "{read:?}");
    }
    let rooms: Vec<_> = (game.see("pulse").bodies.iter())
        .map(|body| body.room)
        .collect();
    assert_eq!(rooms, [i64::from(MORGUE)]);
    game.end();
}

/// A character at the menu, in a login, or whose items are on another shape is not saved, so
/// that no command can lose the items. `drive/unplayed.c` asks for it.
#[test]
fn only_a_whole_character_is_saved() {
    const NAME: &str = "propras";
    let program = compile::driver("unplayed", Build::Normal);
    let world = World::new("unplayed");
    let mut save = named(character(&mut Source::new(7, 30)), NAME);
    save.objects.clear();
    save.affects.clear();
    save.logon -= 60 * 60; // or a new save made in this second could be the same
    let bytes = save.encode();
    let mut problems = Vec::new();
    for (state, saves) in [
        ("login", false),
        ("menu", false),
        ("shape", false),
        ("whole", true),
    ] {
        fs::write(world.save_path(NAME), &bytes).unwrap();
        let output = Command::new(&program)
            .args([NAME, state])
            .current_dir(world.lib())
            .stderr(Stdio::null()) // the server's log
            .output()
            .unwrap();
        let answer = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        let seen = (
            output.status.code(),
            answer == "0",
            fs::read(world.save_path(NAME)).unwrap() != bytes,
        );
        if seen != (Some(0), saves, saves) {
            problems.push(format!("{state}: {output:?}, a new save: {}", seen.2));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
    world.delete();
}
