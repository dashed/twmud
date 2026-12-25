//! A player's save in the C++ server (`drive/save.c`), and what `game::save` reads as the other
//! reader of the format ([`save`](crate::save)) has it.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use game::class::Class;
use game::decay::How;
use game::player::{ToWrite, away};
use game::save::{Holder, ItemIndex, Writable, record};
use game::session::Room;

use crate::compile::{Build, driver};
use crate::fileops::{self, Fault};
use crate::places::definitions;
use crate::save::{Affect, Object, Points, Save};
use crate::server::World;

/// This save, once a small world has counted it.
pub fn to_write(save: Writable) -> ToWrite {
    let mut world = game::world::live::World::new(definitions().clone());
    away::write(&mut world, save).expect("nobody plays")
}

/// The C++ server, as far as it reads and writes saves. It runs in the folder of a [`World`], and
/// finds them there. If a request ends it, a new one is there for the next.
pub struct Server {
    program: PathBuf,
    lib: PathBuf,
    process: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

/// Items that hold each other would have no end. The most that a save can have are fewer lines.
const LONGEST_ANSWER: usize = 2_000_000;

/// What it says of a request: a line for each value, with a tab after its name.
pub type Answer = Result<Vec<String>, Ended>;

/// The server was gone, after it had answered this much.
#[derive(Debug)]
pub struct Ended {
    pub status: String,
    pub after: Vec<String>,
}

impl Server {
    pub fn start(world: &World, build: Build) -> Server {
        Server::run(&driver("save", build), &world.lib())
    }

    /// The driver at `program`, in the folder `lib`.
    pub fn run(program: &Path, lib: &Path) -> Server {
        Server::started(program, lib, Command::new(program))
    }

    /// The same, with its operations on the files of `watched` (as `p/pat`) in `log`.
    pub fn recorded(program: &Path, lib: &Path, log: &Path, watched: &str, fault: Fault) -> Server {
        let mut command = Command::new(program);
        fileops::record(&mut command, log);
        command.env("FILEOPS_WATCH", watched);
        fault.give(&mut command);
        Server::started(program, lib, command)
    }

    fn started(program: &Path, lib: &Path, mut command: Command) -> Server {
        let mut process = command
            .current_dir(lib)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Server {
            program: program.to_owned(),
            lib: lib.to_owned(),
            input: process.stdin.take().unwrap(),
            output: BufReader::new(process.stdout.take().unwrap()),
            process,
        }
    }

    /// The character `name` logs in, up to where the game begins.
    pub fn login(&mut self, name: &str) -> Answer {
        self.ask(&format!("login {name}"))
    }

    /// The character who logged in last is saved, as somebody who leaves the game in `room` now.
    pub fn save(&mut self, room: i32, now: i32) -> Answer {
        self.ask(&format!("save {room} {now}"))
    }

    /// The same, and they are gone, with all that they had.
    pub fn leave(&mut self, room: i32, now: i32) -> Answer {
        self.ask(&format!("leave {room} {now}"))
    }

    /// A god gives the character this name, unless somebody has it.
    pub fn rename(&mut self, new: &str) -> Answer {
        self.ask(&format!("rename {new}"))
    }

    /// The character gets one level more in this class, by chance from this seed. The first line has
    /// the number that would be drawn next.
    pub fn rise(&mut self, class: Class, seed: u32) -> Answer {
        self.ask(&format!("rise {} {seed}", class as i32))
    }

    /// They come into the game now, were in this room until then, and pay for the time since they left.
    pub fn rent(&mut self, from: Room, now: i64) -> Answer {
        self.ask(&format!("rent {} {now}", from.0))
    }

    /// These flags of `affected_by` are taken away from the character, whatever gives them.
    pub fn clear(&mut self, flags: i32) -> Answer {
        self.ask(&format!("clear {flags}"))
    }

    /// From now on the item of theirs with this name is gone after so many hours.
    pub fn rots(&mut self, item: &str, how: How, hours: i32) -> Answer {
        self.ask(&format!("rots {item} {} {hours}", how as i32))
    }

    /// An hour passes for them, in a street.
    pub fn pass(&mut self, now: i32) -> Answer {
        self.ask(&format!("pass {now}"))
    }

    /// There is a guild with this number from now on. False if none can have it.
    pub fn found(&mut self, guild: i32) -> bool {
        self.ask(&format!("found {guild}")).unwrap() == ["done"]
    }

    /// How many items of this kind the server believes to exist, in the game and in saves.
    pub fn count(&mut self, kind: i32) -> i32 {
        let answer = self.ask(&format!("count {kind}")).unwrap();
        let (_, count) = answer[0].split_once('\t').unwrap();
        count.parse().unwrap()
    }

    /// Whether an inn counts an item of this kind.
    pub fn counts(&mut self, kind: i32) -> bool {
        self.ask(&format!("excluded {kind}")).unwrap()[0] == "excluded\t0"
    }

    pub(crate) fn ask(&mut self, request: &str) -> Answer {
        let asked = writeln!(self.input, "{request}").and_then(|()| self.input.flush());
        let mut after = Vec::new();
        loop {
            let mut line = String::new();
            if asked.is_err() || self.output.read_line(&mut line).unwrap() == 0 {
                let status = self.process.wait().unwrap().to_string();
                *self = Server::run(&self.program, &self.lib);
                return Err(Ended { status, after });
            }
            assert!(
                after.len() < LONGEST_ANSWER,
                "the server does not end its answer"
            );
            match line.trim_end_matches('\n') {
                "" => return Ok(after),
                line => after.push(line.to_owned()),
            }
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// What `game::save` has read, as the other reader of the format has it. The items get the numbers
/// that the server gives them.
pub fn plain(save: &game::save::Save) -> Save {
    let c = &save.character;
    let (points, abilities) = (&c.points, &c.abilities);
    let skills = (0..record::Skills::MOST).map(|n| c.skills.get(n));
    let mut skills: Vec<(u8, u8)> = skills.map(|s| (s.learned, s.recognised.into())).collect();
    let last = skills.iter().rposition(|skill| *skill != (0, 0));
    skills.truncate(last.map_or(0, |last| last + 1));
    Save {
        talks: [&c.tongues.0[..], &[0]].concat(),
        rent_cost: c.rent,
        name: c.names.name.as_bytes().to_vec(),
        short_descr: c.names.short_description.as_bytes().to_vec(),
        description: c.names.description.as_bytes().to_vec(),
        title: c.names.title.as_bytes().to_vec(),
        password: c.password.0.as_bytes().to_vec(),
        birth: c.times.birth,
        played: c.times.played,
        logon: c.times.logon,
        home: c.home,
        in_room: c.room,
        weight: c.body.weight,
        height: c.body.height,
        sex: c.body.sex as u8,
        class: c.classes as i16,
        level: c.levels.now,
        max_level: c.levels.highest,
        race: c.race,
        abilities: [
            abilities.strength,
            abilities.more_strength,
            abilities.intelligence,
            abilities.wisdom,
            abilities.dexterity,
            abilities.constitution,
            abilities.charisma,
        ]
        .map(|ability| ability as u8),
        points: Points {
            mana: points.mana,
            max_mana: points.more_mana,
            hit: points.hit,
            max_hit: points.most_hit,
            moves: points.movement,
            max_move: points.more_movement,
            armor: points.armor,
            gold: points.gold,
            bank: points.bank,
            exp: points.experience as i32,
            hitroll: points.hit_bonus,
            damroll: points.damage_bonus,
            bhsize: points.hand_sides,
            bhnum: points.hand_dice,
            hero: points.hero,
        },
        alignment: c.alignment,
        practices: c.practices as u8,
        flags: c.flags as i32,
        invis_level: c.invisible as u8,
        trust: c.trust as u8,
        skills,
        saving_throws: c.saving_throws,
        conditions: [c.conditions.drunk, c.conditions.full, c.conditions.thirst].map(|c| c as u8),
        affects: (c.effects.0.iter())
            .map(|effect| Affect {
                kind: effect.spell,
                duration: effect.duration,
                modifier: effect.modifier,
                location: effect.applies_to as u8,
                bitvector: effect.flags,
            })
            .collect(),
        pmask: c.poofs.set as u8,
        poofin: c.poofs.arrival.as_bytes().to_vec(),
        poofout: c.poofs.departure.as_bytes().to_vec(),
        delete_flag: c.deletion,
        prompt: c.prompt.as_bytes().to_vec(),
        guild: c.guild.number,
        guild_level: c.guild.level as u8,
        channels: c.channels,
        hostname: c.host.0.as_bytes().to_vec(),
        reserve: (c.death.as_ref())
            .map(|death| (death.class as u8, death.level, death.experience as i32)),
        wimpy: c.wimpy,
        mother: c.youth.mother as u8,
        father: c.youth.father as u8,
        upbringing: c.youth.upbringing,
        ages: [c.youth.age_12, c.youth.age_13, c.youth.age_14].map(|age| age as u8),
        guild_info: [
            c.guild_papers.number,
            c.guild_papers.flags,
            c.guild_papers.spare,
        ],
        god_info: [c.god.position, c.god.commands as i32],
        log_flags: c.log,
        pkill: [c.kills.flags, c.kills.count, c.kills.killed],
        hpsystem: c.hit_point_rule,
        drop_count: c.dropped as i16,
        objects: objects(&save.items),
        aliases: (save.aliases.iter())
            .map(|alias| {
                (
                    alias.word().as_bytes().to_vec(),
                    alias.line().as_bytes().to_vec(),
                )
            })
            .collect(),
    }
}

fn objects(items: &game::save::Items) -> Vec<Object> {
    let numbers: BTreeMap<ItemIndex, i16> =
        items.iter().map(|(index, ..)| index).zip(1..).collect();
    let all = items.iter().zip(1..);
    all.map(|((_, holder, item), ident)| Object {
        vnum: item.number as i16,
        type_flag: item.kind as u8,
        wear_flags: item.wear,
        value: item.values,
        extra_flags: item.flags as i32,
        weight: item.weight,
        timer: item.timer,
        cost_per_day: item.rent,
        level: item.level,
        durability: item.durability,
        encumbrance: item.encumbrance,
        no_loot: item.no_loot,
        name: item.name.as_bytes().to_vec(),
        short: item.short_description.as_bytes().to_vec(),
        description: item.description.as_bytes().to_vec(),
        action: item.action_description.as_bytes().to_vec(),
        position: match holder {
            Holder::Worn(slot) => slot.number() as i16,
            _ => -1,
        },
        owner: match holder {
            Holder::In(bag) => numbers[&bag],
            _ => 0,
        },
        ident,
        affects: item
            .effects
            .clone()
            .map(|effect| (effect.applies_to, effect.modifier)),
    })
    .collect()
}
