//! A lesson, the two payments and the next random number on both sides.
use crate::commands::hex;
use crate::shops::{Goods, Ware};
use crate::telling::{Event, Ours, Scene, Server};
use game::commands::CommandNumber;
use game::monsters::{Procedure, dungeon};
use game::random::Random;
use game::sight::View;
use game::world::flags::MonsterFlags;
use game::world::live::{Condition, Kind};
use game::world::number::ItemNumber;
use std::fmt::Write;
use std::path::Path;

pub struct School<'a> {
    server: Server,
    ours: Ours<'a>,
}

impl<'a> School<'a> {
    pub fn new(
        path: &Path,
        dir: &Path,
        scene: &'a Scene,
        teachers: &[usize],
        goods: &Goods,
        limits: &[(ItemNumber, i32)],
    ) -> Self {
        let mut server = Server::new(path);
        server.lay_out(scene);
        server.stocks(goods, dir);
        let mut request = format!("teachers {}", teachers.len());
        for teacher in teachers {
            write!(request, " {teacher}").unwrap();
        }
        write!(request, " {}", limits.len()).unwrap();
        for (number, limit) in limits {
            write!(request, " {} {limit}", number.0).unwrap();
        }
        server.0.tell(&request);
        let ours = Ours::with_limits(scene, goods, limits);
        let mut school = School { server, ours };
        school.chances(1);
        school
    }

    pub fn chances(&mut self, seed: u32) {
        self.ours.chances(seed);
        self.server.chances(seed);
    }

    pub fn bring(&mut self, who: usize, item: &Ware) {
        self.ours.carries(who, item);
        self.server.carries(who, item);
    }

    /// The items of this customer in order, even after a return.
    pub fn inventory(&self, who: usize) -> Vec<Ware> {
        let mut all = self.ours.wares();
        std::mem::take(&mut all[who].1)
    }

    /// A master can answer a gift addressed to a different master.
    pub fn check_request(&mut self, teacher: usize) {
        let request = self
            .server
            .0
            .ask(&format!("request {teacher}"))
            .parse::<i32>()
            .unwrap();
        let teacher = self.ours.land.characters[teacher];
        assert_eq!(
            game::monsters::procedures::action_number(self.ours.world(), teacher),
            Some(request),
            "the teacher's request"
        );
    }

    pub fn visit(
        &mut self,
        listener: usize,
        who: usize,
        command: u16,
        argument: &str,
    ) -> (Vec<Event>, bool) {
        let encoded = hex(argument.as_bytes());
        let request = format!("lesson {listener} {who} {command} {encoded}");
        let words = self.server.events(&request);
        let theirs = self.server.0.ask("served") == "1";
        let [teacher, who] = [listener, who].map(|i| self.ours.land.characters[i]);
        let ours = if command == 0 {
            let Kind::Monster(kind) = self.ours.world().character(teacher).unwrap().kind() else {
                panic!("no teacher")
            };
            matches!(
                dungeon::turn(&mut self.ours, teacher, kind),
                Ok(Procedure::Everything(_))
            )
        } else {
            dungeon::command(
                &mut self.ours,
                teacher,
                who,
                CommandNumber(command),
                argument.as_bytes(),
            )
        };
        assert_eq!(theirs, ours, "whether it was taken");
        self.check_request(listener);
        assert!(
            self.ours.happened() == words,
            "different replies from a dungeon master"
        );
        assert!(
            self.ours.wares() == self.server.wares(),
            "different gold or belongings"
        );
        assert!(
            self.ours.world().check().is_empty(),
            "after visiting a dungeon master"
        );
        (words, theirs)
    }

    /// Check every lasting statistic, the two costs and the number
    /// that will be drawn next. This draws once on each side.
    pub fn result(&mut self, who: usize) -> [i64; 14] {
        let request = format!("trained {who}");
        let their: [i64; 14] = serde_json::from_str(&self.server.0.ask(&request)).unwrap();
        let id = self.ours.land.characters[who];
        let world = self.ours.world();
        let pupil = world.character(id).unwrap();
        let n = world.numbers_of(id).unwrap();
        let c = pupil.conditions();
        let our = [
            pupil.life().experience(),
            world.money(id).unwrap().in_hand().into(),
            n.more_mana.into(),
            n.most_hit_points.into(),
            n.strength.points.into(),
            n.strength.percent.into(),
            n.intelligence.into(),
            n.wisdom.into(),
            n.dexterity.into(),
            n.constitution.into(),
            c.of(Condition::Drunk).into(),
            c.of(Condition::Full).into(),
            c.of(Condition::Quenched).into(),
            self.ours.random.number(1, 10_000_000).into(),
        ];
        assert_eq!(their, our, "after the lesson");
        our
    }
}

use crate::land::{Character, Land, Own, Room};
use crate::movement::flag::ACT_ISNPC;
use game::effects::numbers::{Numbers, Strength};

pub const MENTAT: usize = 20;
pub const BLUE: i32 = 200;
pub const RED: i32 = 300;
pub const BLACK: i32 = 400;

pub fn ring(number: i32, cost: i32) -> Ware {
    Ware {
        number,
        cost,
        weight: 1,
        kind: 12,
        level: 0,
        flags: 0,
        values: [0; 4],
    }
}

pub struct Classroom {
    pub scene: Scene,
    goods: Goods,
    limits: Vec<(ItemNumber, i32)>,
}

impl Classroom {
    pub fn new(experience: i64, gold: i32) -> Self {
        let person = |word: &str, body| Character {
            room: Some(0),
            name: word.into(),
            words: word.into(),
            body,
            level: 50,
            position: 8,
            hit_points: Some(100),
            most_hit_points: 100,
            ..Character::default()
        };
        let numbers = Numbers {
            strength: Strength {
                points: 17,
                percent: 0,
            },
            intelligence: 17,
            wisdom: 17,
            dexterity: 17,
            constitution: 17,
            more_mana: 50,
            most_hit_points: 100,
            ..Numbers::default()
        };
        let mut ann = person("Ann", 0);
        ann.own = Some(Own {
            numbers,
            feels: [0, 12, 16],
            experience,
            gold: [gold, 0],
            ..Own::default()
        });
        ann.classes = 1 | 8;
        let mut ben = person("Ben", 0);
        ben.trust = 8;
        ben.own = Some(Own {
            numbers,
            ..Own::default()
        });
        let mut characters = vec![ann, ben];
        // The small land numbers its monsters from 1. Only the last
        // nine are teachers, and only they are here with Ann and Ben.
        for n in 3..=28 {
            let mut teacher = person(&format!("teacher{n}"), ACT_ISNPC);
            if n < 20 {
                teacher.room = None;
            } else {
                teacher.body |= MonsterFlags::SPEC.0.cast_signed();
            }
            characters.push(teacher);
        }
        let mut land = Land {
            rooms: vec![Room::default()],
            characters,
            ..Land::default()
        };
        land.ask_monsters();
        let scene = Scene {
            land,
            connections: vec![Some(0), Some(1)],
            ..Scene::default()
        };
        let mut here = Self {
            scene,
            goods: Goods {
                items: String::new(),
                shops: String::new(),
            },
            limits: Vec::new(),
        };
        here.add(100, "coal", 12, 0, "", 11);
        here.add(BLUE, "blue", 12, 0, "A\n12 20\n", 11);
        here.add(RED, "red", 12, 0, "A\n12 20\nA\n12 40\n", 20);
        here.add(BLACK, "black", 12, 0, "A\n12 100\n", 10);
        here
    }

    pub fn add(
        &mut self,
        number: i32,
        word: &str,
        kind: i8,
        spell: i32,
        effects: &str,
        limit: i32,
    ) {
        write!(self.goods.items,"#{number}\n{word}~\na {word}~\nA {word}.~\n~\n{kind} 0 1\n0 0 0 {spell}\n1 1 0\n0 0 0\n{effects}").unwrap();
        self.limits.push((ItemNumber(number), limit));
    }

    pub fn school<'a>(&'a self, path: &Path, dir: &Path) -> School<'a> {
        let special = MonsterFlags::SPEC.0.cast_signed();
        let teachers: Vec<_> = (19..=27)
            .filter(|&i| self.scene.land.characters[i].body & special != 0)
            .collect();
        School::new(path, dir, &self.scene, &teachers, &self.goods, &self.limits)
    }
}

/// The words read by Ann.
pub fn hears(events: &[Event], part: &str) -> bool {
    events.iter().any(|e|matches!(e,Event::Read(0,text) if String::from_utf8_lossy(text.as_bytes()).contains(part)))
}
