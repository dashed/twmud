//! Players in the shape of a monster, and gods in one that they have borrowed: in the whole C++
//! server, and for the scenes of other tests.

use std::fs;
use std::path::{Path, PathBuf};

use conformance::arrivals::login;
use conformance::compile::{self, Build};
use conformance::effects::rust::somebody;
use conformance::land::Character;
use conformance::movement::flag::{ACT_ISNPC, ACT_POLYSELF};
use conformance::places::{Lowest, MONSTER, definitions};
use conformance::save::Save;
use conformance::session::{Body, Game, hex, state};
use conformance::spock::{agrees, differs};
use conformance::world::NOW;
use ephyra::Source;
use game::effects::change::Change;
use game::effects::lasting::{Effect, Lasts};
use game::skills::Skill;
use game::world::flags::AffectFlags;
use game::world::live::{CannotChange, Player, World};
use game::world::number::{RoomNumber, ZoneNumber};

use crate::spock_test;
use crate::sweep::KNOWN_UNDEFINED;

const STUNNED: i64 = 3;
const STANDING: i64 = 8;

/// Some of the monsters are in truth somebody else, so likely if there is one: a player who has taken
/// their shape, or one who acts in them. The first of all, who often looks, is in no shape. Whoever
/// has one waits in this room, or nowhere.
pub fn some_in_another_body(
    g: &mut Source,
    characters: &mut [Character],
    likely: f64,
    store: Option<usize>,
) {
    let mut away = Vec::new();
    for body in 1..characters.len() {
        let is_monster = |who: &Character| who.body & ACT_ISNPC != 0;
        let is_one_of_many = |who: &Character| who.like == Some(body);
        let is_free = |who: &usize| !is_monster(&characters[*who]) && !away.contains(who);
        let players: Vec<usize> = (0..body).filter(is_free).collect();
        let is = &characters[body];
        let is_like_another = is.like.is_some() || characters.iter().any(is_one_of_many);
        if !is_monster(is) || is_like_another || players.is_empty() || !g.bool_with(likely) {
            continue;
        }
        let own = *g.pick(&players);
        away.push(own);
        match own == 0 || g.bool() {
            true => characters[body].shape_of = Some(own),
            false => takes_shape(characters, own, body, store),
        }
    }
}

/// One of them has the shape of another, who is a monster, and waits in this room or nowhere. They are
/// under nothing. The scene says of the shape what goes along from one body into the other. Both servers
/// make the shape themselves, so a scene that says something else of it is noticed.
pub fn takes_shape(characters: &mut [Character], own: usize, body: usize, store: Option<usize>) {
    let waits = Character {
        room: store,
        affected: 0,
        more: 0,
        under: Vec::new(),
        paid: Vec::new(),
        mount: None,
        opponent: None,
        hit_points: None,
        ..characters[own].clone()
    };
    let shape = &mut characters[body];
    shape.shape_of = Some(own);
    shape.body |= ACT_POLYSELF;
    (shape.classes, shape.level) = (waits.classes, waits.level);
    shape.knows.clone_from(&waits.knows);
    (shape.alignment, shape.search) = (waits.alignment, waits.search);
    (shape.flags, shape.guild, shape.role) = (waits.flags, waits.guild, waits.role);
    if let (Some(of), Some(their)) = (&mut shape.vitals, &waits.vitals) {
        (of.mana, of.movement) = (their.mana, their.movement);
        (of.drunk, of.full, of.quenched) = (their.drunk, their.full, their.quenched);
        of.meditation = their.meditation;
    }
    // Files have monsters that lie there wounded with all their hit points. No shape does.
    if shape.position <= STUNNED && shape.hit_points.is_none_or(|left| left > 0) {
        shape.position = STANDING;
    }
    characters[own] = waits;
}

/// Whether this is the own body of somebody who has another shape.
pub fn waits(characters: &[Character], who: usize) -> bool {
    let is_shape = |other: &Character| other.body & ACT_POLYSELF != 0;
    let mut others = characters.iter();
    others.any(|other| other.shape_of == Some(who) && is_shape(other))
}

// ---- In the whole server ----

/// A bend in a hallway, where nobody lives, the store in which bodies wait, and a horse.
const ROOM: u32 = 1531;
const STORE: u32 = 3;
const HORSE: u32 = 3667;
/// Where the corpses of players are taken.
const MORGUE: u32 = 3032;
/// A long sword.
const SWORD: u32 = 3022;
/// It can speak and has hands.
const ORC: u32 = 4004;
/// Nobody but polymorph makes this kind of wolf.
const WOLF: u32 = 60;

const GOD: &str = "zorbane";
const OTHER: &str = "mirabel";

/// What the server says of the bodies of its players, whose clients are 1 and 2.
struct Play(Game);

impl Play {
    /// A god, and another one or a mortal, who stand together.
    fn new(trust: i32) -> Play {
        let mut game = Game::start(Build::Sanitize);
        game.start_again(1);
        for name in [GOD, OTHER] {
            let client = game.make(name);
            game.types(client, "1");
        }
        let mut play = Play(game);
        play.see(&format!("set {GOD} trust 9"));
        play.see(&format!("set {OTHER} trust {trust}"));
        play.see(&format!("set {OTHER} level 20"));
        // With a skill of 101 nobody ever fails.
        play.see(&format!("set {OTHER} melt 101"));
        play.see(&format!("set {OTHER} shifting 101"));
        for name in [GOD, OTHER] {
            play.see(&format!("place {name} {ROOM}"));
        }
        play
    }

    fn see(&mut self, request: &str) -> String {
        let seen = self.0.see(request);
        let read = seen
            .clients
            .values()
            .map(conformance::session::Client::text);
        read.collect()
    }

    /// They do it, in whatever body they are. What everybody reads.
    fn does(&mut self, who: &str, line: &str) -> String {
        let done = self.see(&format!("do {who} {}", hex(line.as_bytes())));
        done + &self.see("pulse")
    }

    fn loses_the_link(&mut self, client: u32) {
        self.see(&format!("hangup {client}"));
        self.see("pulse");
    }

    /// Whoever is in the game by this name, in the body in which they act.
    fn body(&mut self, name: &str) -> Option<Body> {
        let mut bodies = self.0.see("see").bodies;
        bodies.retain(|body| body.name.to_lowercase() == name);
        assert!(bodies.len() < 2, "{bodies:?}");
        bodies.pop()
    }

    /// How many of a kind the zones count, and how many there are.
    fn kind(&mut self, number: u32) -> (i32, i32) {
        let answer = self.0.ask(&format!("kind {number}"));
        let (counted, there) = answer[0].split_once(' ').unwrap();
        (counted.parse().unwrap(), there.parse().unwrap())
    }

    /// What `@set` shows of the other one, in the body in which they act.
    fn number(&mut self, field: &str) -> i64 {
        let fields = self.0.ask(&format!("fields {OTHER}"));
        let is_it = |line: &String| line.strip_prefix(field)?.strip_prefix(' ')?.parse().ok();
        fields.iter().find_map(is_it).expect(field)
    }

    /// The file with what is kept of the other one.
    fn save(&self) -> PathBuf {
        self.0.lib().join("players.d/m").join(OTHER)
    }

    /// Whether they still have a link.
    fn is_linked(&mut self, client: u32) -> bool {
        self.0.see("see").clients.contains_key(&client)
    }

    fn end(self) {
        let mut reports = self.0.sanitizer_reports();
        reports.retain(|r| !KNOWN_UNDEFINED.iter().any(|file| r.starts_with(file)));
        assert_eq!(reports, Vec::<String>::new());
        self.0.end();
    }
}

/// Whoever dies in the shape of a wolf, or falls into a trap as one, leaves the same corpse, the same
/// things in it or on the floor, and the same save as in their own body.
#[test]
fn whoever_dies_in_a_shape_dies_as_in_their_own_body() {
    for way in ["die", "kill", "trap"] {
        let [own, shape] = [OTHER, "wolf"].map(|dies| {
            let mut play = Play::new(0);
            play.see(&format!("set {OTHER} gold 777"));
            play.see(&format!("give {OTHER} {SWORD}"));
            // The first time costs mana.
            play.see(&format!("shape {OTHER} {WOLF}"));
            play.does(OTHER, "return");
            if dies != OTHER {
                play.see(&format!("comes {dies} {WOLF} {ROOM}"));
                play.see(&format!("becomes {OTHER} {dies}"));
            }
            play.see(&format!("ends {dies} {way}"));
            play.see("pulse");
            let save = Save::decode(&fs::read(play.save()).unwrap()).expect("a whole save");
            // Whoever falls into a trap leaves things on the floor, and the others a corpse.
            let look = [ROOM, MORGUE].map(|room| {
                play.see(&format!("place {GOD} {room}"));
                ["look", "look in corpse"].map(|line| {
                    let seen = play.does(GOD, line);
                    // By chance the head of the body that died falls down, which is the wolf's in a trap.
                    let lines = seen
                        .lines()
                        .filter(|line| !line.contains("the bloody head of"));
                    lines.collect::<Vec<_>>().join("\n")
                })
            });
            assert_eq!(play.kind(WOLF), (0, 0), "{way}");
            play.end();
            (save, look)
        });
        let is_there = own.1.as_flattened().concat().contains("long sword");
        assert!(is_there, "{way}: {:?}", own.1);
        assert_eq!(shape, own, "{way}");
    }
}

/// A god ends the own body of another one, who is in a horse meanwhile. They leave with it, and the
/// horse has nobody in it. It pointed to a body that was gone, and `return` led there.
#[test]
fn whoever_is_ended_while_they_are_away_leaves_the_game() {
    for ends in ["purge", "kill"] {
        let mut play = Play::new(5);
        let horses = play.kind(HORSE);
        play.does(GOD, &format!("load mob {HORSE}"));
        play.does(OTHER, "switch horse");
        play.does(GOD, &format!("{ends} {OTHER}"));
        play.0.send(2, "return");
        for _ in 0..3 {
            play.see("pulse");
        }
        assert_eq!(play.body(OTHER), None, "{ends}");
        // Whoever is purged is thrown out, and the dead stand at the menu.
        assert_eq!(play.is_linked(2), ends == "kill");
        play.does(GOD, &format!("{ends} horse"));
        assert_eq!(play.kind(HORSE), horses, "{ends}");
        play.end();
    }
}

/// The same for a player in another shape, whose own body waits in the store. The shape goes, too.
#[test]
fn whoever_is_ended_in_the_store_leaves_the_game() {
    for ends in ["purge", "kill"] {
        let mut play = Play::new(0);
        play.see(&format!("shape {OTHER} {WOLF}"));
        play.see(&format!("place {GOD} {STORE}"));
        play.does(GOD, &format!("{ends} {OTHER}"));
        play.0.send(2, "return");
        for _ in 0..3 {
            play.see("pulse");
        }
        assert_eq!(play.body(OTHER), None, "{ends}");
        assert_eq!(play.kind(WOLF), (0, 0), "{ends}");
        assert_eq!(play.is_linked(2), ends == "kill");
        play.see(&format!("place {GOD} {ROOM}"));
        let read = play.does(GOD, "look");
        assert!(!read.to_lowercase().contains("wolf"), "{ends}: {read:?}");
        play.end();
    }
}

/// Nobody gets into a shape whose player has lost the link. A god who did had all that was theirs
/// after the way back, and the player came back into a body that was gone.
#[test]
fn nobody_gets_into_the_shape_of_a_player() {
    let mut play = Play::new(0);
    play.see(&format!("set {OTHER} gold 777"));
    play.see(&format!("shape {OTHER} {WOLF}"));
    play.loses_the_link(2);
    let read = play.does(GOD, &format!("switch {OTHER}"));
    assert!(read.contains("the body is already in use"), "{read:?}");
    play.does(GOD, "return");
    let body = play.body(OTHER).expect("still in the game");
    assert_eq!((body.room, body.by), (i64::from(ROOM), None));
    play.end();
}

/// Whoever goes back into their own body reads who stops following them, as who follows the shape. By the
/// time that they stopped, nobody was in the shape any more, and the player stood by and read of
/// somebody who stops following a wolf.
#[test]
fn whoever_comes_back_reads_who_follows_no_longer() {
    let mut play = Play::new(0);
    play.see(&format!("shape {OTHER} {WOLF}"));
    let read = play.does(GOD, &format!("follow {OTHER}"));
    assert!(read.contains("starts following you"), "{read:?}");
    let returns = format!("do {OTHER} {}", hex(b"return"));
    let mut read = String::new();
    for request in [returns.as_str(), "pulse"] {
        read += &play.0.see(request).clients[&2].text();
    }
    let stops: Vec<_> = read
        .lines()
        .filter(|line| line.contains("stops following"))
        .collect();
    assert_eq!(stops.len(), 1, "{read:?}");
    assert!(stops[0].ends_with("stops following you."), "{read:?}");
    play.end();
}

/// How well the other one has learned to break doors, by the save that they make now.
fn knows(play: &mut Play) -> i32 {
    play.does(OTHER, "save");
    let save = Save::decode(&fs::read(play.save()).unwrap()).expect("a whole save");
    i32::from(save.skills[usize::from(Skill::DoorBash.number())].0)
}

/// What somebody learns in another shape is theirs from then on, and is in the save that is written
/// meanwhile. It was the shape alone that learned it, and that was gone after the way back. What the
/// shape holds to be better at it is not learned.
#[test]
fn what_a_shape_learns_its_player_knows() {
    let mut play = Play::new(0);
    play.see(&format!("set {OTHER} doorbash 10"));
    play.see(&format!("shape {OTHER} {WOLF}"));
    assert_eq!(knows(&mut play), 10);
    let mut learned = 10;
    for held in [None, Some(30)] {
        if let Some(better) = held {
            play.see(&format!("set {OTHER} ram {better}"));
        }
        let before = learned;
        for _ in 0..10 {
            // They read it with the next pulse.
            let read = play.see(&format!("fails {OTHER}")) + &play.see("pulse");
            learned += 2 * i32::from(read.contains("You learn from your mistake."));
        }
        assert!(learned > before, "{held:?}");
        assert_eq!(knows(&mut play), learned, "in the shape, {held:?}");
    }
    play.does(OTHER, "return");
    assert_eq!(knows(&mut play), learned, "back again");
    play.end();
}

/// What a healer gains is in their save at once, in another shape as in their own body. In a shape it
/// was not written before something else saved them, and a crash took it.
#[test]
fn what_a_healer_gains_in_a_shape_is_saved() {
    let mut play = Play::new(0);
    let experience = |play: &Play| {
        let save = Save::decode(&fs::read(play.save()).unwrap());
        save.expect("a whole save").points.exp
    };
    play.see(&format!("set {OTHER} healing 20"));
    for shape in [None, Some(ORC)] {
        if let Some(orc) = shape {
            play.see(&format!("shape {OTHER} {orc}"));
        }
        play.see(&format!("set {OTHER} mana 100"));
        play.does(OTHER, "save");
        for _ in 0..3 {
            play.see(&format!("set {GOD} hit 1"));
            let before = experience(&play);
            let read = play.does(OTHER, &format!("cast 'cure light' {GOD}"));
            assert!(read.contains("experience"), "{shape:?}: {read:?}");
            assert!(experience(&play) > before, "{shape:?}: {read:?}");
        }
    }
    play.end();
}

/// The save of a god has a copy, also when it is written while they have another shape.
#[test]
fn a_god_in_a_shape_has_a_copy_of_their_save() {
    let mut play = Play::new(1);
    let copy = play.save().to_string_lossy().replace("players.d", "gods.d");
    play.see(&format!("shape {OTHER} {ORC}"));
    // They are a god only since their last save.
    assert!(!fs::exists(&copy).unwrap());
    play.does(OTHER, "save");
    assert_eq!(fs::read(copy).unwrap(), fs::read(play.save()).unwrap());
    play.end();
}

/// Whatever somebody holds that makes them better or worse at something, they learn as much as with
/// empty hands: from mistakes, from what goes well, and from teachers, in their own body and in a
/// shape. The save has what they have learned, and nothing of what they hold. Before patch 0251 one who
/// held something for 20 percent less learned on up to 110, and one who held something for 30 percent
/// more was told at 60 that there is no more to learn.
#[test]
fn what_one_holds_is_not_learned() {
    let mut play = Play::new(0);
    play.see(&format!("comes teacher {WOLF} {ROOM}"));
    for in_a_shape in [false, true] {
        if in_a_shape {
            play.see(&format!("shape {OTHER} {WOLF}"));
        }
        for how in ["mistakes", "uses", "practices", "master"] {
            let mut learned = |held: i32| {
                let breaks = |play: &mut Play| -> i32 {
                    play.0.ask(&format!("breaks {OTHER}"))[0].parse().unwrap()
                };
                play.see(&format!("set {OTHER} doorbash 10"));
                play.see(&format!("set {OTHER} ram {held}"));
                assert_eq!(breaks(&mut play), (10 + held).clamp(0, 255));
                play.see(&format!("lessons {OTHER} {how} 20000"));
                let learned = knows(&mut play);
                assert_eq!(breaks(&mut play), (learned + held).clamp(0, 255));
                play.see(&format!("set {OTHER} ram 0"));
                assert_eq!(breaks(&mut play), learned);
                learned
            };
            let alone = learned(0);
            for held in [30, -20, 250, -300] {
                assert_eq!(learned(held), alone, "{how}, {held}, {in_a_shape}");
            }
            match how {
                // Nobody teaches a monster.
                "practices" | "master" if in_a_shape => assert_eq!(alone, 10),
                // The master teaches up to 45, and one lesson can be more than that.
                "master" => assert!((45..=90).contains(&alone), "{alone}"),
                _ => assert_eq!(alone, 90, "{how}"),
            }
        }
    }
    play.end();
}

/// The special procedures of some monsters give them skills, and none of it is for a player in such a
/// shape. They do there what they have learned themselves, as well as they have learned it, and read
/// nothing of what they lack. Without patch 0283 it is theirs for good: the shape of a jabberwocky
/// teaches four skills, and whoever knows the blast of the mind and is no psionicist loses it to the
/// shape of a mind flayer. None of the shapes that players can take today has a procedure like these:
/// this is for one that is added.
///
/// Whoever is to bash in such a fight trips instead, as the server has always had it. So these players
/// have learned that, too.
#[test]
fn no_shape_gives_what_was_not_learned() {
    const SKILLS: [Skill; 6] = [
        Skill::Bash,
        Skill::Disarm,
        Skill::Berserk,
        Skill::Kick,
        Skill::Trip,
        Skill::Blast,
    ];
    /// One of each procedure that gives skills in a fight, what one of that kind knows after some
    /// rounds, and what a player reads who can do it.
    const KINDS: [(u32, &[Skill], &str); 3] = [
        // The jabberwocky, a hill giant and an eye tyrant, which knows its blast for one moment.
        (1470, SKILLS.split_at(4).0, "You kick"),
        (261, &[Skill::Disarm], ""),
        (32226, &[], "You stare at"),
    ];
    let mut play = Play::new(0);
    play.see(&format!("comes foe {ORC} {ROOM}"));
    let learned = |play: &mut Play, who: &str| {
        SKILLS.map(|which| {
            let answer = play.0.ask(&format!("learned {who} {}", which.number()));
            answer[0].parse::<i32>().unwrap()
        })
    };
    for (nth, (kind, gives, reads)) in KINDS.into_iter().enumerate() {
        let monster = format!("beast{nth}");
        play.see(&format!("comes {monster} {kind} {ROOM}"));
        play.see(&format!("rounds {monster} foe 100"));
        let knows = learned(&mut play, &monster);
        for given in gives {
            let place = SKILLS.iter().position(|which| which == given).unwrap();
            assert!(knows[place] > 0, "{kind}: {given:?}");
        }
        for known in [0, 30] {
            for which in SKILLS {
                play.see(&format!("learns {OTHER} {} {known}", which.number()));
            }
            play.see(&format!("shape {OTHER} {kind}"));
            let read = play.see(&format!("rounds {OTHER} foe 100")) + &play.see("pulse");
            assert_eq!(learned(&mut play, OTHER), [known; SKILLS.len()], "{kind}");
            assert!(!read.contains("lack the training"), "{kind}: {read}");
            if !reads.is_empty() {
                assert_eq!(read.contains(reads), known > 0, "{kind}: {read}");
            }
            play.does(OTHER, "return");
            assert_eq!(learned(&mut play, OTHER), [known; SKILLS.len()], "{kind}");
        }
    }
    play.end();
}

/// Whoever has never learned to hide does not know it in a splintmail that hinders whoever hides. It
/// made them know it to 246 percent before patch 0251.
#[test]
fn a_splintmail_teaches_nobody_to_hide() {
    const SPLINTMAIL: u32 = 3619;
    let mut play = Play::new(0);
    play.see(&format!("set {OTHER} hide 0"));
    play.see(&format!("give {OTHER} {SPLINTMAIL}"));
    let read = play.does(OTHER, "wear all");
    assert!(read.contains("splint"), "{read:?}");
    let read = play.does(OTHER, "hide");
    assert!(read.contains("You lack the training"), "{read:?}");
    let read = play.does(OTHER, "equipment");
    assert!(read.contains("splint"), "{read:?}");
    play.end();
}

/// A shifter without a link is made to take another shape, and leaves the one that they had.
#[test]
fn a_shifter_without_a_link_has_one_shape() {
    let mut play = Play::new(0);
    play.see(&format!("shape {OTHER} {WOLF}"));
    play.loses_the_link(2);
    let read = play.does(OTHER, "melt");
    assert!(read.contains("melts into a formless pool"), "{read:?}");
    let read = play.does(GOD, "look");
    assert!(!read.to_lowercase().contains("wolf"), "{read:?}");
    assert_eq!(play.kind(WOLF), (0, 0));
    play.see(&format!("gone {OTHER}"));
    play.does(GOD, "purge");
    assert_eq!(play.body(OTHER), None);
    play.end();
}

/// A monster charms a player who is in another shape. It is the shape that follows it, so they are
/// free in their own body. The charm came along, and their master did not.
#[test]
fn a_charm_ends_with_the_shape() {
    let mut play = Play::new(0);
    play.see(&format!("shape {OTHER} {WOLF}"));
    play.see(&format!("comes sorcerer {HORSE} {ROOM}"));
    play.see(&format!("charmed {OTHER} sorcerer"));
    let read = play.does(OTHER, "melt");
    assert!(read.contains("You are CHARMED."), "{read:?}");
    let read = play.does(OTHER, "return");
    assert!(read.contains("You no longer follow"), "{read:?}");
    let read = play.does(OTHER, "melt");
    assert!(read.contains("melts into a formless pool"), "{read:?}");
    play.end();
}

/// A god who has lost the link is in a horse that another one purges. The horse goes, and not the god.
#[test]
fn a_borrowed_monster_ends_without_the_god() {
    let mut play = Play::new(5);
    let horses = play.kind(HORSE);
    play.does(GOD, &format!("load mob {HORSE}"));
    play.does(OTHER, "switch horse");
    play.loses_the_link(2);
    play.does(GOD, "purge horse");
    assert_eq!(play.kind(HORSE), horses);
    let body = play.body(OTHER).expect("still in the game");
    assert_eq!(body.room, i64::from(ROOM));
    play.end();
}

/// The save of somebody who has the shape of a wolf is the one that they would have in their own body,
/// byte for byte: when they type `save`, when they lose their link, and when the server crashes. So is
/// that of a god who is in a horse then.
#[test]
fn a_save_in_another_body_is_the_same() {
    /// A bottle, too.
    const THINGS: [u32; 2] = [3001, SWORD];
    for (is_shape, crashes) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut play = Play::new(if is_shape { 0 } else { 5 });
        play.see(&format!("set {OTHER} gold 777"));
        for thing in THINGS {
            play.see(&format!("give {OTHER} {thing}"));
        }
        // The first time costs mana, and all that they wore is in their hands then. They keep the rest.
        play.see(&format!("shape {OTHER} {WOLF}"));
        play.does(OTHER, "return");
        play.does(OTHER, "save");
        let file = play.save();
        let before = fs::read(&file).unwrap();
        fs::remove_file(&file).unwrap();
        if is_shape {
            play.see(&format!("shape {OTHER} {WOLF}"));
        } else {
            play.does(GOD, &format!("load mob {HORSE}"));
            play.does(OTHER, "switch horse");
        }
        if crashes {
            // The whole server makes the folder as it starts.
            let folder = play.0.lib().join("panic.d");
            fs::create_dir_all(&folder).unwrap();
            play.0.crash_by(libc::SIGSEGV);
            assert_same(&folder.join(OTHER), &before, "a crash");
        } else {
            play.does(OTHER, "save");
            assert_same(&file, &before, "a save");
            fs::remove_file(&file).unwrap();
            play.loses_the_link(2);
            assert_same(&file, &before, "a lost link");
        }
        play.end();
    }
}

fn assert_same(file: &Path, before: &[u8], what: &str) {
    let save = fs::read(file).unwrap_or_else(|e| panic!("{what}: {e}"));
    let read = |save| Save::decode(save).expect("a whole save");
    assert_eq!(read(&save), read(before), "{what}");
    assert!(save == before, "{what}: other bytes, and nobody reads them");
}

/// Whoever has made claws of their hands has them for as long as the form lasts, and no longer: in
/// another shape, after a save there, back in their own body, while they can pay for one of its two
/// effects, and not when they come back from the menu. Before patch 0230 they had hammers in the shape
/// that struck like bare hands, and after the menu bare hands that struck like claws.
#[test]
fn hands_are_claws_while_the_form_lasts() {
    /// How they strike, by `TYPE_` in spells.h, and what everybody sees of it.
    const CLAWS: (i64, Option<&str>) = (502, Some("claws"));
    const HANDS: (i64, Option<&str>) = (497, None);
    fn hands(play: &mut Play) -> (i64, Option<&'static str>) {
        let strikes = play.0.ask(&format!("strikes {OTHER}"))[0].parse();
        let worn = play.does(OTHER, "equipment");
        let forms = ["hammers", "lances", "blades", "claws"];
        let formed = |form: &&str| worn.contains(&format!("shapeshifter formed {form}"));
        (strikes.unwrap(), forms.into_iter().find(formed))
    }
    let new = || {
        let mut play = Play::new(0);
        play.see(&format!("set {OTHER} forming 101"));
        play.see(&format!("set {OTHER} mana 100"));
        assert_eq!(hands(&mut play), HANDS);
        // The effects are due whenever this pulse of an hour comes again.
        play.see("run 10");
        play.does(OTHER, "form claws");
        assert_eq!(hands(&mut play), CLAWS);
        play
    };

    let mut play = new();
    play.see(&format!("shape {OTHER} {WOLF}"));
    assert_eq!(hands(&mut play), CLAWS, "in another shape");
    play.does(OTHER, "save");
    assert_eq!(hands(&mut play), CLAWS, "after a save");
    play.does(OTHER, "return");
    assert_eq!(hands(&mut play), CLAWS, "in their own body");
    play.does(OTHER, "form");
    assert_eq!(hands(&mut play), HANDS, "after the form");
    play.end();

    // One effect costs 3 each hour and the other one 2, and one point has to be left. With 3 points it
    // is the first that ends, and with 4 the second, for the first has paid before.
    for few in [3, 4] {
        let mut play = new();
        let mut seen = Vec::new();
        for mana in [100, few, 0] {
            // What anybody does in this play sets the clock back to the first pulse of an hour.
            play.see(&format!("set {OTHER} mana {mana}"));
            play.see("run 25");
            let forms = play.0.ask(&format!("strikes {OTHER}"))[1].clone();
            seen.push((forms, hands(&mut play)));
        }
        let expected = [("2", CLAWS), ("1", CLAWS), ("0", HANDS)];
        assert_eq!(
            seen,
            expected.map(|(forms, is)| (forms.to_owned(), is)),
            "{few} points"
        );
        play.end();
    }

    let mut play = new();
    play.does(OTHER, "quit");
    // Whoever has taken a form waits for two rounds, at the menu too.
    play.see("run 30");
    play.0.types(2, "1");
    assert_eq!(hands(&mut play), HANDS, "after the menu");
    play.end();
}

/// Of the mage's cat a zone makes one, in this room. Whoever is too weak to shift into its corpse
/// leaves the zone as it was: the cat comes again. Each try counted as one more cat for good.
#[test]
fn a_shift_that_fails_counts_nobody() {
    const CAT: u32 = 3213;
    const HOME: u32 = 3244;
    let mut play = Play::new(0);
    for name in [GOD, OTHER] {
        play.see(&format!("place {name} {HOME}"));
    }
    play.does(GOD, "purge");
    play.does(GOD, "zreset");
    assert_eq!(play.kind(CAT), (1, 1));
    play.does(GOD, "kill cat");
    assert_eq!(play.kind(CAT), (0, 0));
    let read = play.does(OTHER, "shift corpse");
    assert!(read.contains("is not powerful enough"), "{read:?}");
    assert_eq!(play.kind(CAT), (0, 0));
    play.does(GOD, "zreset");
    assert_eq!(play.kind(CAT), (1, 1));
    play.end();
}

/// Whatever is upon somebody gives them in each shape what it gives in their own body, and takes that
/// back once. The shape had the numbers of the own body in place of what it gave, and lost as much
/// again in the end: whoever was strong by a spell was weaker in the pool, and weaker still after it.
#[test]
fn what_is_upon_somebody_counts_once_in_each_shape() {
    /// `APPLY_*` in structs.h, the field of `@set` that shows it, and what the effect gives.
    const GIVES: [(u32, &str, i64); 11] = [
        (1, "str", 2),
        (2, "dex", -1),
        (3, "int", 1),
        (4, "wis", -2),
        (5, "con", 1),
        (9, "age", 5),
        (12, "maxmana", 20),
        (13, "mhitpts", 9),
        (14, "maxmove", 30),
        (18, "tohit", 3),
        (19, "todam", -2),
    ];
    let types = |line: &str| format!("do {OTHER} {}", hex(line.as_bytes()));
    let ways = [
        (types("melt"), "into a formless pool"),
        (types("cocoon"), "into an opaque cocoon"),
        (types("shift corpse"), "shifting!"),
        (format!("shape {OTHER} {WOLF}"), "You polymorph into"),
        (format!("tree {OTHER}"), "You polymorph into"),
    ];
    let mut wrong = Vec::new();
    for (way, says) in ways {
        let [plain, under] = [false, true].map(|is_under| {
            let mut play = Play::new(0);
            play.see(&format!("set {OTHER} mana 200"));
            play.does(GOD, &format!("load mob {WOLF}"));
            play.does(GOD, "kill wolf");
            for (place, _, more) in GIVES.iter().filter(|_| is_under) {
                play.see(&format!(
                    "under {OTHER} {} {place} {more}",
                    Skill::Strength.number()
                ));
            }
            let numbers = |play: &mut Play| GIVES.map(|(_, name, _)| play.number(name));
            let own = numbers(&mut play);
            let read = play.see(&way) + &play.see("pulse");
            assert!(read.contains(says), "{way}: {read:?}");
            let shape = numbers(&mut play);
            play.see(&format!("free {OTHER}"));
            let after = numbers(&mut play);
            play.does(OTHER, "return");
            let back = numbers(&mut play);
            play.end();
            [own, shape, after, back]
        });
        let with = |plain: [i64; 11]| std::array::from_fn(|i| plain[i] + GIVES[i].2);
        let expected = [with(plain[0]), with(plain[1]), plain[2], plain[3]];
        for (when, (is, wants)) in ["before", "in it", "after it", "back"]
            .iter()
            .zip(under.iter().zip(&expected))
        {
            for (i, (_, name, _)) in GIVES.iter().enumerate() {
                // A tree has three quarters of what its druid can have as they cast, with all that is
                // upon them. No spell gives hit points or years, only what somebody wears.
                let is_of_the_druid = way.starts_with("tree") && *name == "mhitpts";
                if is[i] != wants[i] && !is_of_the_druid {
                    wrong.push(format!(
                        "{way}, {when}: {name} is {} and not {}",
                        is[i], wants[i]
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Whoever lies in a cocoon regenerates every thirty pulses, and nobody does in a pool. The program of
/// the cocoon was never run, since no shape has a turn.
#[test]
fn a_cocoon_heals_whoever_lies_in_it() {
    const TURNS: usize = 3;
    let heals = |way: &str, says: &str| {
        let mut play = Play::new(0);
        play.see(&format!("set {OTHER} mana 200"));
        play.see(&format!("set {OTHER} hit 9"));
        let read = play.does(OTHER, way);
        assert!(read.contains(says), "{read:?}");
        let before = play.number("hitpts");
        let read = play.see(&format!("run {}", TURNS * 30));
        let after = play.number("hitpts");
        play.end();
        (read.matches("You regenerate...").count(), after - before)
    };
    assert_eq!(heals("melt", "into a formless pool"), (0, 0));
    let (turns, more) = heals("cocoon", "into an opaque cocoon");
    assert_eq!(turns, TURNS);
    assert!(more >= 2 * TURNS as i64, "only {more} hit points");
}

/// Nor is a shape one of its kind, for the zones, as long as somebody has it and afterwards.
#[test]
fn a_shape_is_not_one_of_its_kind() {
    let mut play = Play::new(0);
    let mut world = World::new(definitions().clone());
    let new = somebody(&mut world);
    let own = world.enter_player(login("Somebody"), new, Player::default());
    let same = |play: &mut Play, world: &World| {
        let (counted, there) = play.kind(WOLF);
        assert_eq!((counted, there), (0, 0));
        assert_eq!(world.monster_count(MONSTER).unwrap().all(), counted);
        assert_eq!(world.check(), Vec::<String>::new());
    };
    for _ in 0..3 {
        let body = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        assert_eq!(world.monster_count(MONSTER).unwrap().all(), 1);
        play.see(&format!("shape {OTHER} {WOLF}"));
        let _ = world.take_shape(own, body, NOW).unwrap();
        same(&mut play, &world);
        play.does(OTHER, "return");
        let _ = world.come_back(body, NOW).unwrap();
        same(&mut play, &world);
    }
    assert!(play.0.see("see").clients[&2].state == Some(state::PLAYING));
    play.end();
}

/// Who follows whom belongs to the body that was seen. Nobody takes a shape before all of it has ended,
/// or gives it up, and nothing of it goes back with them: not whom they followed as a shape, nor what
/// had charmed them.
#[test]
fn nobody_comes_out_of_a_shape_in_company() {
    let mut world = World::new(definitions().clone());
    let new = somebody(&mut world);
    let own = world.enter_player(login("Somebody"), new, Player::default());
    let kind = |world: &mut World| world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    let [shape, leader, pet] = [(); 3].map(|()| kind(&mut world));

    world.follow(own, leader).unwrap();
    let refused = world.take_shape(own, shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::InCompany));
    world.stop_following(own);
    world.follow(pet, own).unwrap();
    let refused = world.take_shape(own, shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::InCompany));
    world.stop_following(pet);
    let _ = world.take_shape(own, shape, NOW).unwrap();

    world.follow(pet, shape).unwrap();
    world
        .charm(
            shape,
            leader,
            game::world::live::Charm::While(Effect {
                of: Skill::Hypnosis.number().cast_signed(),
                left: 9,
                change: Change {
                    flags: AffectFlags::CHARM.0.cast_signed(),
                    ..Change::default()
                },
                lasts: Lasts::Hours,
                bonus: 0,
                caster: Some(leader),
            }),
        )
        .unwrap();
    let is_charmed = |world: &World, who| {
        let flags = world.flags_of(who).unwrap();
        flags.affected.has(AffectFlags::CHARM)
    };
    assert!(is_charmed(&world, shape));
    let refused = world.come_back(shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::InCompany));
    assert!(is_charmed(&world, shape));
    world.stop_following(shape);
    world.stop_following(pet);
    let _ = world.come_back(shape, NOW).unwrap();
    assert!(!is_charmed(&world, own));
    assert_eq!([own, pet].map(|who| world.leader(who)), [None; 2]);
    assert_eq!(world.check(), Vec::<String>::new());
}

/// The store is in a zone as any other room is. If that sleeps, whoever takes a shape for them has to
/// wake it first, and nothing has changed before.
#[test]
fn no_body_waits_in_a_zone_that_sleeps() {
    let mut definitions = definitions().clone();
    definitions.zones[0].can_swap = true;
    for room in [RoomNumber::STORAGE, RoomNumber::VOID] {
        let mut world = World::new(definitions.clone());
        let waiting = world.find_room(RoomNumber::STORAGE).unwrap();
        let fallback = world.makes_a_room(RoomNumber::VOID).unwrap();
        let there = if room == RoomNumber::VOID {
            world.remove_room(waiting).unwrap();
            fallback
        } else {
            waiting
        };
        for (trust, sleeps) in [(1, None), (0, Some(CannotChange::Asleep(ZoneNumber(0))))] {
            let mut player = Player::default();
            player.rank.trust = trust;
            let new = somebody(&mut world);
            let own = world.enter_player(login("Somebody"), new, player);
            let shape = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
            let shaped = world.take_shape(own, shape, NOW);
            assert_eq!(shaped.err(), sleeps);
            let acts = if sleeps.is_some() { own } else { shape };
            assert_eq!(world.body_of(own), acts);
            assert_eq!(world.room_of(own), sleeps.is_none().then_some(there));
            assert_eq!(world.check(), Vec::<String>::new());
        }
    }

    // The monster can stand in a swept zone. Putting it on as a
    // shape is not another entry. Bringing the player back is.
    definitions.zones[0].can_swap = false;
    definitions.zones[1].can_swap = true;
    let mut world = World::new(definitions);
    let waiting = world.find_room(RoomNumber::STORAGE).unwrap();
    let there = world.find_room(RoomNumber(1000)).unwrap();
    let new = somebody(&mut world);
    let own = world.enter_player(login("Somebody"), new, Player::default());
    let shape = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
    let _ = world.enter(shape, there).unwrap();
    let _ = world.take_shape(own, shape, NOW).unwrap();
    let refused = world.come_back(shape, NOW);
    assert_eq!(refused.err(), Some(CannotChange::Asleep(ZoneNumber(1))));
    assert_eq!(world.body_of(own), shape);
    assert_eq!(world.room_of(own), Some(waiting));
    assert_eq!(world.room_of(shape), Some(there));
    assert_eq!(world.check(), Vec::<String>::new());
}

/// Both servers do what spec/bodies.spock says of four bodies: players log in, take a shape, borrow a
/// monster, come back, die, are purged, lose the link and come again.
#[test]
fn both_are_in_the_bodies_that_the_spec_says() {
    spock_test("spec/bodies.spock")
        .driver("bodies-driver", env!("CARGO_BIN_EXE_bodies-driver"))
        .env("SESSION", compile::driver("session", Build::Sanitize))
        .gives(&[
            agrees("bodies_cpp"),
            agrees("bodies_rust"),
            differs(
                "bodies_forgets_the_way_back",
                "Bodies::ends",
                &["there", "marked", "town"],
            ),
            differs("bodies_copies_the_team", "Bodies::takes_shape", &["marked"]),
            differs("bodies_copies_the_home", "Bodies::borrows", &["town"]),
        ]);
}
