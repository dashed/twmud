//! Who may attack whom: `World::may_attack` must allow what `can_pkill` of the C++ server does
//! (`drive/duels.c`), whoever the two are, whatever shape they have and whatever the gods have set.

use std::path::PathBuf;
use std::sync::OnceLock;

use conformance::compile::{Build, driver};
use conformance::duels::{Membership, Scene, Server, ours};
use conformance::land::{Character, Land, Room, Thing};
use conformance::movement::flag::{ACT_ISNPC, ACT_POLYSELF};
use ephyra::Source;
use game::world::flags::{PlayerFlags, RoomFlags};
use game::world::live::CannotAttack;

use crate::shapes::{some_in_another_body, takes_shape};
use crate::{cover, reaches};

fn program() -> &'static PathBuf {
    static PROGRAM: OnceLock<PathBuf> = OnceLock::new();
    PROGRAM.get_or_init(|| driver("duels", Build::Normal))
}

const PLAYERS: [&str; 4] = ["Ann", "Ben", "Cid", "Dan"];
const MONSTERS: [&str; 4] = ["a wolf", "an orc", "a ghost", "a rat"];

/// Around the bounds of the rules: 5, and 10 or 100 apart.
const LEVELS: [i64; 12] = [1, 4, 5, 6, 14, 15, 16, 25, 26, 50, 105, 106];

/// Some are those of guilds that there are not any more.
const GUILDS: [i32; 6] = [0, 1, 1, 2, 3, 25];

fn somebody(g: &mut Source, name: &str) -> Character {
    Character {
        room: Some(g.int(0..=1)),
        words: name.into(),
        name: name.into(),
        long: format!("{name} is here.\n\r").as_str().into(),
        position: 8,
        at_rest: 8,
        level: *g.pick(&LEVELS),
        ..Character::default()
    }
}

fn some_player(g: &mut Source, name: &str) -> Character {
    let is_killer = g.bool_with(0.1);
    Character {
        classes: 4,
        trust: if g.bool_with(0.1) { g.int(1..=9) } else { 0 },
        flags: i64::from(is_killer) * PlayerFlags::PKILLER.0.cast_signed(),
        guild: *g.pick(&GUILDS),
        has_agreed: g.bool_with(0.8),
        ..somebody(g, name)
    }
}

fn some_scene(g: &mut Source) -> Scene {
    let room = |g: &mut Source| Room {
        name: "A room".into(),
        flags: i64::from(g.bool_with(0.2)) * RoomFlags::ARENA.0,
        ..Room::default()
    };
    let rooms = vec![room(g), room(g)];
    let (players, monsters) = (g.int(2..=4), g.int(1..=4));
    let players = PLAYERS
        .iter()
        .take(players)
        .map(|name| some_player(g, name));
    let mut characters: Vec<_> = players.collect();
    for name in MONSTERS.iter().take(monsters) {
        characters.push(Character {
            body: ACT_ISNPC,
            ..somebody(g, name)
        });
    }
    some_in_another_body(g, &mut characters, 0.4, None);
    // Who follows somebody follows one before them, so there is no circle.
    let mut follows = Vec::new();
    for who in 1..characters.len() {
        if g.bool_with(0.6) {
            follows.push((who, g.int(0..=who - 1)));
        }
    }
    let mut teams = Vec::new();
    for who in 0..characters.len() {
        if g.bool_with(0.3) {
            teams.push((who, Membership::Number(g.int(-1..=2))));
        }
    }
    Scene {
        land: Land {
            rooms,
            characters,
            ..Land::default()
        },
        follows,
        setting: *g.pick(&[1, 1, 1, 2, 2, 0, 3, -1]),
        guilds: vec![1, 2, 25],
        teams,
        remove: None,
    }
}

fn is_shape(who: &Character) -> bool {
    who.body & ACT_POLYSELF != 0
}

/// Whose variable the server reads.
fn themselves(land: &Land, who: usize) -> usize {
    let is = &land.characters[who];
    is.shape_of.filter(|_| is_shape(is)).unwrap_or(who)
}

const OUTCOMES: [&str; 19] = [
    "two of guilds may fight",
    "everybody may fight",
    "an arena",
    "a god",
    "a god in a shape has to keep to the rules",
    "somebody in a shape may attack",
    "somebody in a shape may be attacked",
    "a pet may attack whom its owner may",
    "a pet may not attack",
    "a pet of somebody in a shape may not attack",
    "one team",
    "no duels",
    "too young",
    "a killer",
    "too far apart",
    "no guild",
    "one guild",
    "not agreed",
    "a monster is attacked",
];

#[test]
fn who_may_attack_whom_is_as_in_the_server() {
    use Membership::{Character as Person, Colour, Item, Number, Room as Place};

    let mut server = Server::new(program());
    reaches(&OUTCOMES, 1_000, some_scene, |scene| {
        server.lay_out(&scene);
        let ours = ours(&scene);
        for (who, ours) in ours.iter().enumerate() {
            let theirs = server.may_attack(who);
            assert_eq!(theirs.len(), ours.len());
            for (whom, (ours, theirs)) in ours.iter().zip(theirs).enumerate() {
                assert_eq!(ours.is_ok(), theirs, "{who} attacks {whom}: {ours:?}");
                count(&scene, who, whom, *ours);
            }
        }
    });

    // The programs name colours. Both nonempty names count as one in this rule.
    let mut scene = Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters: vec![duellist("Ann", 1), duellist("Ben", 2)],
            items: vec![Thing::default()],
            ..Land::default()
        },
        setting: 2,
        guilds: vec![1, 2],
        ..Scene::default()
    };
    let same = Err(CannotAttack::SameTeam);
    for (ann, ben, answer) in [
        (Colour("red"), Colour("blue"), same),
        (Colour("blue"), Number(1), same),
        (Colour(""), Colour("red"), Ok(())),
        (Number(-1), Number(-1), Ok(())),
        (Number(0), Number(0), Ok(())),
        (Number(1), Number(2), Ok(())),
        (Person(1), Person(1), same),
        (Person(1), Person(0), Ok(())),
        (Item(0), Item(0), same),
        (Place(0), Place(0), same),
        (Item(0), Place(0), Ok(())),
    ] {
        scene.teams = vec![(0, ann), (1, ben)];
        assert_eq!(both_in(&mut server, &scene)[0][1], answer);
    }

    // Removing the room does not change the team that the two already share.
    scene.land.rooms.push(Room::default());
    scene.teams = vec![(0, Place(1)), (1, Place(1))];
    scene.remove = Some(1);
    assert_eq!(both_in(&mut server, &scene)[0][1], same);

    // Reusing an address in C++ is allocator dependent. In Rust the replacement
    // must have a fresh identity, even with the same room number, kind or name.
    replacements(scene.land);
}

fn replacements(mut land: Land) {
    use conformance::land::Ours;
    use game::program::{Owner, Value};
    use game::world::live::{Duels, Place, Things};

    land.characters.push(Character {
        body: ACT_ISNPC,
        ..duellist("a wolf", 0)
    });
    let mut scene = Ours::new(&land);
    scene.world.allow_duels(Duels::Everybody);
    let (ann, ben) = (scene.characters[0], scene.characters[1]);
    let value = |owner| match owner {
        Owner::Character(id) => Value::Character(Some(id)),
        Owner::Item(id) => Value::Item(Some(id)),
        Owner::Room(id) => Value::Room(Some(id)),
    };
    let same = Err(CannotAttack::SameTeam);
    for old in [
        Owner::Character(scene.characters[2]),
        Owner::Item(scene.items[0]),
        Owner::Room(scene.rooms[1]),
    ] {
        scene
            .world
            .leaves_variable(old, b"before", Value::Number(1));
        for who in [ann, ben] {
            scene
                .world
                .leaves_variable(Owner::Character(who), b"ctf_team", value(old));
        }
        assert_eq!(scene.world.may_attack(ann, ben), same);
        let fresh = match old {
            Owner::Character(id) => {
                let _ = scene.world.extract_character(id, Things::Go).unwrap();
                scene.returns(2);
                Owner::Character(scene.characters[2])
            }
            Owner::Item(id) => {
                let item = scene.world.remove_item(id).unwrap();
                let floor = Place::Room(scene.rooms[0]);
                Owner::Item(scene.world.add_item(item, floor).unwrap())
            }
            Owner::Room(id) => {
                let room = scene.world.remove_room(id).unwrap();
                Owner::Room(scene.world.enter_room(room).unwrap())
            }
        };
        assert_ne!(old, fresh);
        scene.world.leaves_variable(old, b"after", Value::Number(2));
        for owner in [old, fresh] {
            assert!(scene.world.variables_of(owner).iter().next().is_none());
        }
        let held = if matches!(old, Owner::Room(_)) {
            same
        } else {
            Ok(())
        };
        assert_eq!(scene.world.may_attack(ann, ben), held);
        scene
            .world
            .leaves_variable(Owner::Character(ben), b"ctf_team", value(fresh));
        assert_eq!(scene.world.may_attack(ann, ben), Ok(()));
    }
}

/// `IS_GOD` of the body that they are in.
fn is_god(scene: &Scene, who: usize) -> bool {
    scene.land.characters[who].trust != 0
}

fn is_player(scene: &Scene, who: usize) -> bool {
    let is = &scene.land.characters[who];
    !is.is_monster() || is_shape(is)
}

fn count(scene: &Scene, who: usize, whom: usize, answer: Result<(), CannotAttack>) {
    let is = &scene.land.characters;
    let may = answer.is_ok();
    if !is_player(scene, whom) {
        return cover(may, "a monster is attacked");
    }
    if is_god(scene, who) {
        return cover(may, "a god");
    }
    if answer == Err(CannotAttack::SameTeam) {
        return cover(true, "one team");
    }
    let room = is[who].room.map(|room| &scene.land.rooms[room]);
    let is_arena = room.is_some_and(|room| room.flags & RoomFlags::ARENA.0 != 0);
    let leader = scene.follows.iter().find(|(one, _)| *one == who);
    let leader = leader.map(|(_, leader)| *leader);
    if !is_player(scene, who) {
        let owner = leader.filter(|leader| is_player(scene, *leader));
        let has_a_shape = owner.is_some_and(|owner| is_shape(&is[owner]));
        cover(
            owner.is_some() && may && !is_arena,
            "a pet may attack whom its owner may",
        );
        cover(!may, "a pet may not attack");
        cover(
            !may && has_a_shape,
            "a pet of somebody in a shape may not attack",
        );
        return;
    }
    if is_arena {
        return cover(may, "an arena");
    }
    let own = themselves(&scene.land, who);
    cover(
        own != who && is_god(scene, own) && !may,
        "a god in a shape has to keep to the rules",
    );
    cover(own != who && may, "somebody in a shape may attack");
    cover(
        themselves(&scene.land, whom) != whom && may,
        "somebody in a shape may be attacked",
    );
    cover(may && scene.setting == 2, "everybody may fight");
    cover(may && scene.setting != 2, "two of guilds may fight");
    for (why, outcome) in [
        (CannotAttack::Off, "no duels"),
        (CannotAttack::TooYoung, "too young"),
        (CannotAttack::Killer, "a killer"),
        (CannotAttack::TooFarApart, "too far apart"),
        (CannotAttack::NoGuild, "no guild"),
        (CannotAttack::SameGuild, "one guild"),
        (CannotAttack::NotAgreed, "not agreed"),
    ] {
        cover(answer == Err(why), outcome);
    }
}

/// A player of the tenth level, in this guild and ready to be attacked.
fn duellist(name: &str, guild: i32) -> Character {
    Character {
        room: Some(0),
        words: name.into(),
        name: name.into(),
        position: 8,
        level: 10,
        classes: 4,
        guild,
        has_agreed: true,
        ..Character::default()
    }
}

/// What `may_attack` of both says: they agree.
fn both(scene: &Scene) -> Vec<Vec<Result<(), CannotAttack>>> {
    both_in(&mut Server::new(program()), scene)
}

fn both_in(server: &mut Server, scene: &Scene) -> Vec<Vec<Result<(), CannotAttack>>> {
    server.lay_out(scene);
    let ours = ours(scene);
    for (who, ours) in ours.iter().enumerate() {
        let ours: Vec<_> = ours.iter().map(Result::is_ok).collect();
        assert_eq!(server.may_attack(who), ours, "{who}");
    }
    ours
}

/// Whoever is in a shape may attack as before, but what follows them may not: the server asks their
/// shape whether it has agreed, and only the own body has. Whether that should be so is the owner's
/// decision.
#[test]
fn the_pet_of_a_shape_may_attack_nobody() {
    let monster = |name| Character {
        body: ACT_ISNPC,
        classes: 0,
        has_agreed: false,
        ..duellist(name, 0)
    };
    let [ann, ben, bear, wolf] = [0, 1, 2, 3];
    let mut characters = vec![duellist("Ann", 1), duellist("Ben", 2)];
    characters.extend([monster("a bear"), monster("a wolf")]);
    let mut scene = Scene {
        land: Land {
            rooms: vec![Room::default()],
            characters,
            ..Land::default()
        },
        follows: vec![(wolf, ann)],
        setting: 1,
        guilds: vec![1, 2],
        ..Scene::default()
    };
    let may = both(&scene);
    assert_eq!([may[ann][ben], may[wolf][ben]], [Ok(()); 2]);
    takes_shape(&mut scene.land.characters, ann, bear, None);
    scene.follows = vec![(wolf, bear)];
    let may = both(&scene);
    assert_eq!(may[bear][ben], Ok(()));
    assert_eq!(may[wolf][ben], Err(CannotAttack::NotAgreed));
}

/// A god can give anybody any number, and it is saved: `set ann gnumber 1000000000`.
#[test]
fn nobody_is_in_a_guild_whose_number_cannot_be() {
    for number in [-1_000_000_000, -1, 26, 27, 1_000_000_000] {
        let scene = Scene {
            land: Land {
                rooms: vec![Room::default()],
                characters: vec![
                    duellist("Ann", number),
                    duellist("Ben", 1),
                    duellist("Cid", 2),
                ],
                ..Land::default()
            },
            setting: 1,
            guilds: vec![1, 2],
            ..Scene::default()
        };
        let may = both(&scene);
        assert!(may[0].iter().all(Result::is_err), "{number}");
        assert_eq!(may[0][1], Err(CannotAttack::NoGuild), "{number}");
        assert_eq!(may[1][2], Ok(()), "{number}");
    }
}
