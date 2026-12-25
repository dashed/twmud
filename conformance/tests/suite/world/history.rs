//! Monsters, players and items come and go, also while somebody goes through all of them, in the
//! C++ server and in `World`: who is met in what order, who is found by a number, and the counts.

use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use conformance::compile::Build;
use conformance::places::blank;
use conformance::session::login;
use conformance::world::NOW;
use ephyra::{GenExt, Source};
use game::world::live::player::Player;
use game::world::live::{CharacterId, Item, ItemId, Kind, Missing, Place, World};
use game::world::number::ItemNumber;

use super::live::{COIN, GUARD, Lowest, SWORD, WITH_ALL, WOLF, add, fits, lib, make, world};
use crate::{cover, reaches};

/// What `drive/world.c` calls a step of a history.
#[derive(Clone, Debug)]
enum Step {
    /// A wolf or else a guard.
    Monster(bool),
    /// A sword, or else a coin, which is the first item of the file.
    Item(bool),
    /// An item that no file describes.
    Coins,
    Player,
    /// So many are older, of those who are there.
    Gone(usize),
    Used(usize),
    /// The first goes into the second, if it is not the other way round.
    Into(usize, usize),
    Look,
    /// Finds an item by its name.
    Seek,
    /// The program of a wolf, which goes through all characters and breaks off at the first.
    Program,
    Walk {
        characters: bool,
        /// The steps at the first of those whom it comes to, at the second, and so on.
        turns: Vec<Vec<Step>>,
        /// Whether it breaks off behind these, or goes on alone.
        leaves: bool,
    },
}

fn step(g: &mut Source, depth: usize) -> Step {
    match g.int(0..if depth < 3 { 18 } else { 14 }) {
        0 | 1 => Step::Monster(g.bool()),
        2 | 3 => Step::Item(g.bool()),
        4 => match g.bool() {
            true => Step::Player,
            false => Step::Coins,
        },
        5 | 6 => Step::Gone(g.int(0..6)),
        7 | 8 => Step::Used(g.int(0..6)),
        9 => Step::Look,
        10 => Step::Seek,
        11 => Step::Program,
        12 | 13 => Step::Into(g.int(0..6), g.int(0..6)),
        _ => Step::Walk {
            characters: g.bool(),
            turns: (0..g.int(0..4)).map(|_| steps(g, depth + 1, 5)).collect(),
            leaves: g.int(0..4) == 0,
        },
    }
}

fn steps(g: &mut Source, depth: usize, most: usize) -> Vec<Step> {
    (0..g.int(0..=most)).map(|_| step(g, depth)).collect()
}

/// The same with one thing less: for a failure that can be read.
fn shorter(steps: &[Step]) -> Vec<Vec<Step>> {
    let mut all = Vec::new();
    for (at, step) in steps.iter().enumerate() {
        let mut with = |instead: Vec<Step>| {
            let mut steps = steps.to_vec();
            steps.splice(at..=at, instead);
            all.push(steps);
        };
        with(Vec::new());
        let Step::Walk {
            characters,
            turns,
            leaves,
        } = step
        else {
            continue;
        };
        with(turns.concat());
        let mut walk = |turns, leaves| {
            with(vec![Step::Walk {
                characters: *characters,
                turns,
                leaves,
            }]);
        };
        if *leaves {
            walk(turns.clone(), false);
        }
        for turn in 0..turns.len() {
            let mut less = turns.clone();
            less.remove(turn);
            walk(less, *leaves);
            for shorter in shorter(&turns[turn]) {
                let mut less = turns.clone();
                less[turn] = shorter;
                walk(less, *leaves);
            }
        }
    }
    all
}

/// The steps as the driver reads them.
fn script(steps: &[Step], out: &mut String) {
    for step in steps {
        match step {
            Step::Monster(wolf) => {
                writeln!(out, "monster {}", if *wolf { WOLF } else { GUARD }).unwrap();
            }
            Step::Item(sword) => {
                let number = if *sword { SWORD } else { COIN };
                writeln!(out, "item {number}").unwrap();
            }
            Step::Coins => out.push_str("coins\n"),
            Step::Player => out.push_str("player\n"),
            Step::Gone(which) => writeln!(out, "gone {which}").unwrap(),
            Step::Used(which) => {
                writeln!(out, "used {which}").unwrap();
            }
            Step::Into(which, other) => writeln!(out, "into {which} {other}").unwrap(),
            Step::Look => out.push_str("look\n"),
            Step::Seek => out.push_str("seek\n"),
            Step::Program => out.push_str("program\n"),
            Step::Walk {
                characters,
                turns,
                leaves,
            } => {
                let whom = if *characters { "characters" } else { "items" };
                writeln!(out, "walk {whom}").unwrap();
                for (which, turn) in turns.iter().enumerate() {
                    out.push_str(if which > 0 { "turn\n" } else { "" });
                    script(turn, out);
                }
                out.push_str(if *leaves { "leave\n" } else { "end\n" });
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Who {
    Character(CharacterId),
    Item(ItemId),
}

/// The world in Rust, and what the driver would print of it.
struct Rust {
    world: World,
    /// All who came, with whether they are there.
    came: Vec<(Who, bool)>,
    /// How many walks through the characters and through the items are under way.
    walks: [u32; 2],
    said: String,
    /// Something ended with other things in it.
    ended_a_bag: bool,
}

impl Rust {
    fn say(&mut self, line: String) {
        self.said.push_str(&line);
        self.said.push('\n');
    }

    fn comes(&mut self, who: Who) {
        self.say(format!("comes {}", self.came.len()));
        self.came.push((who, true));
    }

    /// The number that somebody or something came with, of those who are there.
    fn pick(&self, which: usize, characters: bool) -> Option<usize> {
        let there =
            self.came.iter().enumerate().filter(|(_, (who, there))| {
                *there && matches!(who, Who::Character(_)) == characters
            });
        let there: Vec<usize> = there.map(|(which, _)| which).collect();
        there.get(which.checked_rem(there.len())?).copied()
    }

    fn goes(&mut self, which: usize, characters: bool) -> Option<Who> {
        let which = self.pick(which, characters)?;
        self.say(format!("goes {which}"));
        self.came[which].1 = false;
        Some(self.came[which].0)
    }

    fn name(&self, who: Who) -> String {
        match self.came.iter().position(|(other, _)| *other == who) {
            Some(which) if self.came[which].1 => which.to_string(),
            _ => "one who is gone".into(),
        }
    }

    fn look(&mut self) {
        let mut lines = Vec::new();
        let found = |found: Result<Who, Missing>| match found {
            Ok(who) => self.name(who),
            Err(Missing::NoneInGame) => "nobody".into(),
            Err(Missing::Unknown) => "no such kind".into(),
        };
        for kind in [WOLF, GUARD] {
            let count = self.world.monster_count(kind).unwrap().all();
            let who = found(self.world.newest_monster(kind).map(Who::Character));
            // The one thing that is not the same. A player has place 0 in the C++ server, which is
            // that of the first kind of monster (compat/README.md, "Known and left alone").
            let mut first = self.world.characters().filter(|(_, one)| {
                kind == WOLF && matches!(one.kind(), Kind::Player | Kind::Monster(WOLF))
            });
            lines.push(match first.next() {
                Some((id, one)) if one.kind() == Kind::Player => {
                    let who = self.name(Who::Character(id));
                    format!("monster {kind}: {count}, found a player, {who}")
                }
                _ => format!("monster {kind}: {count}, found {who}"),
            });
        }
        for kind in [COIN, SWORD] {
            let count = self.world.item_count(kind).unwrap().all();
            let who = found(self.world.newest_item(kind).map(Who::Item));
            lines.push(format!("item {kind}: {count}, found {who}"));
        }
        lines.push(format!("walks: {}, {}", self.walks[0], self.walks[1]));
        lines.into_iter().for_each(|line| self.say(line));
        fits(&self.world);
    }

    fn walk(&mut self, characters: bool, turns: &[Vec<Step>], leaves: bool) {
        let mut next = match characters {
            true => self
                .world
                .characters()
                .next()
                .map(|(id, _)| Who::Character(id)),
            false => self.world.items().next().map(|(id, _)| Who::Item(id)),
        };
        let under_way = usize::from(!characters);
        self.walks[under_way] += 1;
        let mut turn = 0;
        // Without a turn there is one without steps.
        let last = turns.len().max(1) - 1;
        while let Some(who) = next {
            let name = self.name(who);
            self.say(format!("comes to {name}"));
            self.do_steps(turns.get(turn).map_or(&[], Vec::as_slice));
            if turn == last && leaves {
                break;
            }
            turn += 1;
            next = match who {
                Who::Character(id) => self.world.character_before(id).map(Who::Character),
                Who::Item(id) => self.world.item_before(id).map(Who::Item),
            };
        }
        self.walks[under_way] -= 1;
        self.say("walked".into());
    }

    fn do_steps(&mut self, steps: &[Step]) {
        for step in steps {
            match step {
                Step::Monster(wolf) => {
                    let kind = if *wolf { WOLF } else { GUARD };
                    let id = self.world.new_monster(kind, NOW, &mut Lowest).unwrap();
                    self.comes(Who::Character(id));
                }
                Step::Item(sword) => {
                    let item = make(&self.world, if *sword { SWORD } else { COIN });
                    let id = add(&mut self.world, item);
                    self.comes(Who::Item(id));
                }
                Step::Coins => {
                    let coins = blank(ItemNumber::NONE);
                    let id = add(&mut self.world, coins);
                    self.comes(Who::Item(id));
                }
                Step::Player => {
                    // A wolf that becomes one.
                    let mut other = world();
                    let wolf = other.new_monster(WOLF, NOW, &mut Lowest).unwrap();
                    let (player, left) = other.extract_character(wolf, WITH_ALL).unwrap();
                    let player = player.with(left.money);
                    let id = self
                        .world
                        .enter_player(login("Zorbane"), player, Player::default());
                    self.comes(Who::Character(id));
                }
                Step::Gone(which) => {
                    if let Some(Who::Character(id)) = self.goes(*which, true) {
                        let _ = self.world.extract_character(id, WITH_ALL).unwrap();
                    }
                }
                Step::Used(which) => {
                    if let Some(Who::Item(id)) = self.goes(*which, false) {
                        let before = self.world.items().count();
                        self.world.remove_item(id).unwrap();
                        self.ended_a_bag |= before - self.world.items().count() > 1;
                        for (who, is_there) in &mut self.came {
                            if let Who::Item(id) = who {
                                *is_there = self.world.item(*id).is_some();
                            }
                        }
                    }
                }
                Step::Into(which, other) => {
                    let picked = [which, other].map(|which| self.pick(*which, false));
                    let [Some(which), Some(other)] = picked else {
                        continue;
                    };
                    let [Who::Item(item), Who::Item(bag)] = [which, other].map(|n| self.came[n].0)
                    else {
                        unreachable!("both are items");
                    };
                    if self.world.put(item, Place::Inside(bag)).is_ok() {
                        self.say(format!("{which} is in {other}"));
                    }
                }
                Step::Look => self.look(),
                Step::Seek => {
                    let is_sword = |(_, item): &(ItemId, &Item)| item.name.as_bytes() == b"sword";
                    let sword = self.world.items().find(is_sword).map(|(id, _)| id);
                    let name = sword.map(|id| self.name(Who::Item(id)));
                    self.say(format!("sword {}", name.unwrap_or("nobody".into())));
                }
                // It changes nothing, and its walk is over.
                Step::Program => {}
                Step::Walk {
                    characters,
                    turns,
                    leaves,
                } => self.walk(*characters, turns, *leaves),
            }
        }
    }
}

/// A directory with the world of these histories.
fn small_world() -> PathBuf {
    let mut lib = lib();
    let program = lib.0.iter_mut().find(|(name, _)| name.ends_with("new.prg"));
    program.unwrap().1 =
        b">rand_prog(100) {\n  ForEachMobInZone(\"mob\", 0) {\n    return\n  }\n}\n".to_vec();
    super::write(&lib)
}

/// Both do the same history, and must say the same.
fn compare(dir: &Path, mut steps: Vec<Step>) {
    steps.push(Step::Look);
    for characters in [true, false] {
        steps.push(Step::Walk {
            characters,
            turns: Vec::new(),
            leaves: false,
        });
    }
    let mut text = String::new();
    script(&steps, &mut text);
    fs::write(dir.join("history"), &text).unwrap();
    let args = ["history".into(), "history".into()];
    let cpp = super::run(Build::Sanitize, dir, &args, 20);
    let (_, said) = cpp.out.split_once("history\n").unwrap_or_default();
    let mut rust = Rust {
        world: world(),
        came: Vec::new(),
        walks: [0, 0],
        said: String::new(),
        ended_a_bag: false,
    };
    rust.do_steps(&steps);
    rust.say("done".into());
    assert!(
        said == rust.said && !cpp.log.contains("AddressSanitizer"),
        "{text}\nC++:\n{said}\nRust:\n{}\n{}",
        rust.said,
        cpp.log
    );
    cover(rust.said.contains("comes to"), "met");
    // Between two who are met, and not only in front of the walk.
    let within = |what: &str| {
        let mut met = rust.said.split("walked");
        met.any(|walk| {
            let mut turns = walk.split("comes to ").skip(1);
            turns.any(|turn| turn.contains(what))
        })
    };
    cover(within("goes "), "goes during a walk");
    cover(within("\ncomes "), "comes during a walk");
    cover(text.contains("leave\n"), "leaves");
    cover(rust.ended_a_bag, "a bag ends with what is in it");
}

#[test]
fn who_comes_and_goes_is_met_in_the_same_order() {
    let dir = small_world();
    let histories = |g: &mut Source| {
        let mut all = steps(g, 0, 12);
        // On its own, something with a thing in it seldom ends.
        if g.bool_with(0.1) {
            let two = [g.bool(), g.bool()].map(Step::Item);
            let bag = [Step::Into(0, 1), Step::Used(1)];
            all.splice(0..0, two.into_iter().chain(bag));
        }
        all
    };
    let histories = histories
        .with_shrink(|steps: &Vec<Step>, visitor| shorter(steps).into_iter().try_for_each(visitor));
    let outcomes = [
        "met",
        "goes during a walk",
        "comes during a walk",
        "leaves",
        "a bag ends with what is in it",
    ];
    reaches(&outcomes, 400, histories, |steps| compare(&dir, steps));
    super::delete(dir);
}

/// What went wrong in the C++ server before patches 0093 and 0095, as short as it can be.
#[test]
fn a_walk_ends_and_meets_who_was_there_and_still_is() {
    use Step::{Gone, Item, Look, Monster, Program, Seek, Used, Walk};
    let walk = |first| Walk {
        characters: true,
        turns: vec![first],
        leaves: false,
    };
    let histories = [
        // The first item of the file is counted when it goes.
        vec![Item(false), Used(0)],
        // Who is found by a name or a program is not walked to for good.
        vec![Item(true), Seek, Look],
        vec![Monster(true), Program, Look],
        // The oldest goes and then the newest. The next walk does not come to them.
        vec![Monster(true), Monster(false), walk(vec![Gone(0), Gone(0)])],
        // The two newest go, and somebody comes after another walk: the first does not meet them.
        vec![
            Monster(true),
            Monster(true),
            Monster(true),
            walk(vec![Gone(2), Gone(1), walk(Vec::new()), Monster(false)]),
        ],
    ];
    let dir = small_world();
    for history in histories {
        compare(&dir, history);
    }
    super::delete(dir);
}
