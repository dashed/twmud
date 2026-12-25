//! Somebody casts a spell, in the C++ server (`drive/casting.c`) and with `game::spells`: who and
//! what there is, what they type, and all that comes of it, from both ends.
//!
//! What the spell itself does is left out: both ends only say which one it was, and on what.

mod using;

use std::collections::BTreeMap;
use std::fmt::Write;

use game::class::{Class, ClassSet, Classes, Levels};
use game::effects::numbers::{Numbers, Strength};
use game::random::{Chances, Random};
use game::sight::{Rank, View};
use game::skills::{Known, Learner, Learning, Skill, User, UserScene};
use game::spells::casting::{Art, Caster, Page, Silence, cast};
use game::spells::target::{Aim, Around, Target, Where};
use game::telling::{Attention, Connections, Noticed};
use game::world::code::Sex;
use game::world::flags::{MonsterFlags, RoomFlags};
use game::world::live::{
    CharacterId, Item, ItemId, Life, Place, Player, RoomId, Slot, Things, World,
};
use game::world::number::{ItemNumber, RoomNumber};
use rules::abilities::{CutAbilities, Limit};
use rules::position::Position;
use serde_json::Value;

use crate::drive::Program;
use crate::places::{Lowest, MONSTER, definitions};
use crate::session::login;
use crate::world::NOW;
use crate::world::Seeded;

/// The player, or the monster that somebody plays, who casts. Their name is Hero.
#[derive(Clone, Debug, PartialEq)]
pub struct Hero {
    pub is_god: bool,
    pub is_monster: bool,
    pub has_skills: bool,
    pub classes: Classes,
    pub abilities: [i8; 6],
    pub alignment: i32,
    pub race: i16,
    pub position: Position,
    pub mana: i32,
    /// How well they know each spell.
    pub known: Vec<(Skill, u8)>,
    /// The place of their master in the scene, if they are under a charm.
    pub master: Option<Option<usize>>,
    /// A player is in this monster, who is a god or not.
    pub played_by_a_god: Option<bool>,
    pub silenced: bool,
    pub fights: Option<usize>,
    pub wields: bool,
    pub holds: Holds,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    Nothing,
    ATorch,
    /// A book with up to four spells, and how often each page can be read.
    ABook(Vec<(Skill, i32)>),
}

/// Somebody else.
#[derive(Clone, Debug, PartialEq)]
pub struct Other {
    pub is_near: bool,
    pub name: &'static str,
    pub is_player: bool,
    pub classes: ClassSet,
    pub level: u8,
    pub trust: i32,
    /// `ACT_IMMORTAL`
    pub is_immortal: bool,
    pub is_liquid: bool,
    pub attackers: i32,
    pub is_dead: bool,
}

/// Where the hero is, and who and what is around. Things have a name and a place.
#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub is_peaceful: bool,
    pub is_magic_free: bool,
    pub is_silent: bool,
    pub hero: Hero,
    /// Who came last is found first.
    pub others: Vec<Other>,
    /// Carried, on the floor and on the head.
    pub things: [Option<&'static str>; 3],
    /// The spell takes the book from the hero's hand.
    pub loses_the_book: bool,
}

/// What came of it.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    /// What the hero read, and then each of the others.
    pub read: Vec<String>,
    pub spell: Option<Called>,
    /// The program of the monster for whom it was meant may run.
    pub program: Option<usize>,
    /// Of the spell that is asked about.
    pub known: u8,
    pub mana: i32,
    /// How long each of them waits, the hero first.
    pub waits: Vec<i32>,
    pub drawn: u32,
    /// Each page that is not blank, and how often it can still be read.
    pub pages: Vec<(u16, i32)>,
}

/// How the function of a spell was called.
#[derive(Clone, Debug, PartialEq)]
pub struct Called {
    pub number: u16,
    pub level: u8,
    /// 0 is the hero.
    pub who: Option<usize>,
    /// The place of a thing, from 1, or what the hero typed.
    pub what: Option<Result<usize, String>>,
    pub argument: String,
}

/// `RACE_DRAGON`: no hands, by `IsHumanoid`.
pub const DRAGON: i16 = 24;

/// Of the player, in all scenes.
const SEX: Sex = Sex::Female;

/// Strength, intelligence, wisdom, dexterity, constitution and charisma, as they count.
pub fn cut(abilities: [i8; 6], limit: Limit) -> CutAbilities {
    let [
        points,
        intelligence,
        wisdom,
        dexterity,
        constitution,
        charisma,
    ] = abilities;
    let numbers = Numbers {
        strength: Strength { points, percent: 0 },
        intelligence,
        wisdom,
        dexterity,
        constitution,
        charisma,
        ..Numbers::default()
    };
    CutAbilities::of(&numbers, limit)
}

impl Hero {
    fn limit(&self) -> Limit {
        match self.is_god || self.is_monster {
            true => Limit::GodOrMonster,
            false => Limit::Mortal { race: self.race },
        }
    }

    pub fn learner(&self) -> Learner {
        Learner {
            classes: self.classes,
            abilities: cut(self.abilities, self.limit()),
            is_woman: SEX == Sex::Female,
            alignment: self.alignment,
            race: self.race,
        }
    }

    fn pages(&self) -> &[(Skill, i32)] {
        match &self.holds {
            Holds::ABook(pages) => pages,
            _ => &[],
        }
    }
}

impl Other {
    fn is_god(&self) -> bool {
        match self.is_player {
            true => self.trust != 0,
            false => self.is_immortal,
        }
    }
}

impl Scene {
    /// Puts all this in front of the C++ server.
    fn enter(&self, server: &mut Program, seed: u64) {
        let hero = &self.hero;
        let words = |numbers: &[i64]| numbers.iter().map(|n| format!(" {n}")).collect::<String>();
        server.ask(&format!(
            "who {} {}{}{} {} {} {}",
            u8::from(hero.is_god && !hero.is_monster),
            hero.classes.set.0,
            words(&hero.classes.levels.0.map(i64::from)),
            words(&hero.abilities.map(i64::from)),
            hero.alignment,
            SEX as i32,
            hero.race,
        ));
        let flags = [
            (self.is_peaceful, RoomFlags::PEACEFUL),
            (self.is_magic_free, RoomFlags::NO_MAGIC),
            (self.is_silent, RoomFlags::SILENCE),
        ];
        let flags = flags.into_iter().filter(|(is, _)| *is);
        let flags = flags.fold(RoomFlags::default(), |all, (_, flag)| all.with(flag));
        let mut all = vec![format!("scene {}", flags.0)];
        for other in &self.others {
            let mut act = MonsterFlags::default();
            if other.is_immortal {
                act = act.with(MonsterFlags::IMMORTAL);
            }
            if other.is_liquid {
                act = act.with(MonsterFlags::LIQUID);
            }
            let mut facts = String::new();
            if other.is_player {
                facts += " player 1";
            }
            let position = match other.is_dead {
                true => Position::Dead,
                false => Position::Standing,
            };
            for (name, value) in [
                ("classes", i64::from(other.classes.0)),
                ("level", other.level.into()),
                ("trust", other.trust.into()),
                ("act", act.0.cast_signed()),
                ("attackers", other.attackers.into()),
                ("position", position as i64),
            ] {
                write!(facts, " {name} {value}").unwrap();
            }
            let far = u8::from(!other.is_near);
            all.push(format!("other {far} {}{facts}", other.name));
        }
        for (place, name) in (1..).zip(self.things) {
            if let Some(name) = name {
                all.push(format!("thing {place} {name}"));
            }
        }
        for (skill, known) in &hero.known {
            all.push(format!("knows {} {known}", skill.number()));
        }
        for (skill, uses) in hero.pages() {
            all.push(format!("page {} {uses}", skill.number()));
        }
        let number = |place: usize| i64::try_from(place).unwrap();
        let mut facts = vec![
            ("position", hero.position as i64),
            ("mana", hero.mana.into()),
            ("silenced", hero.silenced.into()),
            ("wielding", hero.wields.into()),
        ];
        if hero.is_monster {
            facts.push(("monster", if hero.is_god { 2 } else { 1 }));
        }
        if hero.holds != Holds::Nothing && hero.pages().is_empty() {
            facts.push(("holding", 1));
        }
        if let Some(master) = hero.master {
            facts.push(("charmed", master.map_or(-1, number)));
        }
        if let Some(is_god) = hero.played_by_a_god {
            facts.push(("gods", is_god.into()));
        }
        if let Some(enemy) = hero.fights {
            facts.push(("fighting", number(enemy)));
        }
        if !hero.has_skills {
            facts.push(("unskilled", 1));
        }
        for (what, value) in facts {
            all.push(format!("be {what} {value}"));
        }
        if self.loses_the_book {
            all.push("then book".to_owned());
        }
        all.push(format!("seed {seed}"));
        server.tell_all(&all);
    }

    /// The hero types `line` behind the command, in the C++ server. What is told of a spell in the
    /// answer is about `spell`.
    pub fn server(
        &self,
        server: &mut Program,
        art: Art,
        line: &str,
        spell: Skill,
        seed: u64,
    ) -> Seen {
        self.enter(server, seed);
        let command = match art {
            Art::Magic => "cast",
            Art::Song => "sing",
        };
        Seen::new(&server.ask(&format!("{command} {} {line}", spell.number())))
    }

    /// The same with `game::spells`.
    pub fn ours(&self, art: Art, line: &str, spell: Skill, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        cast(&mut ours, art, line.as_bytes());
        ours.seen(spell)
    }
}

impl Ours<'_> {
    fn seen(self, spell: Skill) -> Seen {
        let ours = self;
        let hero = &ours.scene.hero;
        let known = match hero.has_skills {
            true => ours.known.get(&spell.number()).copied().unwrap_or_default(),
            false => 0,
        };
        Seen {
            read: ours.read,
            spell: ours.spell,
            program: ours.program,
            known,
            mana: ours.mana,
            waits: ours.waits,
            drawn: ours.random.drawn,
            pages: ours
                .pages
                .iter()
                .map(|(s, uses)| (s.number(), uses.0))
                .collect(),
        }
    }
}

impl Seen {
    /// From the answer to `cast`, `sing`, `asks` or `able`.
    pub fn new(line: &str) -> Seen {
        let all: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {line}"));
        let number = |value: &Value| value.as_i64().unwrap();
        let text = |value: &Value| {
            let hex = value.as_str().unwrap().as_bytes().chunks(2);
            let byte = |two: &[u8]| u8::from_str_radix(std::str::from_utf8(two).unwrap(), 16);
            String::from_utf8(hex.map(|two| byte(two).unwrap()).collect()).unwrap()
        };
        let list = |value: &Value| value.as_array().unwrap().clone();
        let spell = &all["spell"];
        let called = Called {
            number: number(&spell[0]) as u16,
            level: number(&spell[1]) as u8,
            who: usize::try_from(number(&spell[3])).ok(),
            what: match (number(&spell[4]), text(&spell[5])) {
                (-1, name) if name.is_empty() => None,
                (-1, name) => Some(Err(name)),
                (place, _) => Some(Ok(place as usize)),
            },
            argument: text(&spell[6]),
        };
        if called.number != 0 {
            assert_eq!(number(&spell[2]), 0, "SPELL_TYPE_SPELL");
        }
        Seen {
            read: list(&all["read"]).iter().map(text).collect(),
            spell: (called.number != 0).then_some(called),
            program: usize::try_from(number(&all["program"])).ok(),
            known: number(&all["known"]) as u8,
            mana: number(&all["mana"]) as i32,
            waits: list(&all["waits"])
                .iter()
                .map(|n| number(n) as i32)
                .collect(),
            drawn: number(&all["drawn"]) as u32,
            pages: list(&all["pages"])
                .iter()
                .map(|page| (number(&page[0]) as u16, number(&page[1]) as i32))
                .filter(|(skill, _)| *skill != 0)
                .collect(),
        }
    }
}

/// The scene as `game::spells` sees it, and what is told and done.
///
/// `game::spells` only decides. What stands here in place of the rest of the game does what it
/// says, in the order of the server.
struct Ours<'a> {
    scene: &'a Scene,
    world: World,
    hero: CharacterId,
    others: Vec<CharacterId>,
    things: [Option<ItemId>; 3],
    random: Seeded,
    read: Vec<String>,
    spell: Option<Called>,
    program: Option<usize>,
    known: BTreeMap<u16, u8>,
    mana: i32,
    waits: Vec<i32>,
    pages: Vec<(Skill, Page)>,
    /// The book is still in the hand.
    has_book: bool,
}

impl Around for Ours<'_> {
    fn find(&self, name: &[u8], place: Where) -> Option<Target<'static>> {
        let near = |near: bool| {
            let mut others = self.scene.others.iter().zip(&self.others).rev();
            let found = others.find(|(is, _)| is.is_near == near && is.name.as_bytes() == name);
            found.map(|(_, id)| Target::Character(*id))
        };
        let here = || match name {
            b"self" | b"me" => Some(Target::Character(self.hero)),
            _ => near(true).or((name == b"hero").then_some(Target::Character(self.hero))),
        };
        let thing = |place: usize| {
            let found = self.scene.things[place].is_some_and(|thing| thing.as_bytes() == name);
            self.things[place].filter(|_| found).map(Target::Item)
        };
        match place {
            Where::Here => here(),
            Where::Anywhere => here().or_else(|| near(false)),
            Where::Carried => thing(0),
            Where::OnTheFloor => thing(1),
            Where::Worn => thing(2),
        }
    }

    fn myself(&self) -> CharacterId {
        self.hero
    }

    fn enemy(&self) -> Option<CharacterId> {
        self.scene.hero.fights.map(|enemy| self.others[enemy])
    }

    fn aim(&self, at: CharacterId) -> Aim {
        let hero = &self.scene.hero;
        let trust = i32::from(hero.is_god && !hero.is_monster);
        let Some(other) = self.others.iter().position(|id| *id == at) else {
            return Aim {
                attackers: 0,
                // Nobody of level 5 or more may fight a player who has no guild.
                is_fair_game: hero.is_monster || hero.is_god,
                is_a_greater_god: hero.is_god,
                is_liquid: false,
                is_the_master: false,
            };
        };
        let other = &self.scene.others[other];
        let master = hero.master.flatten();
        let is_a_players = master.is_some_and(|master| self.scene.others[master].is_player);
        let others_trust = if other.is_player { other.trust } else { 0 };
        Aim {
            attackers: other.attackers,
            // Two players of a low level, one of them perhaps by a monster that they have under a
            // charm.
            is_fair_game: !other.is_player || trust != 0 || (hero.is_monster && !is_a_players),
            is_a_greater_god: other.is_god() && (others_trust >= trust || !hero.is_god),
            is_liquid: other.is_liquid,
            is_the_master: hero.master.flatten().map(|master| self.others[master]) == Some(at),
        }
    }
}

impl<'a> Ours<'a> {
    fn new(scene: &'a Scene, seed: u64) -> Ours<'a> {
        let mut world = World::new(definitions().clone());
        let pattern = world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
        let things = Things::Go;
        let (pattern, left) = world.extract_character(pattern, things).unwrap();
        let mut body = |name: &str, room: i64, position: Position| {
            let mut one = pattern.clone().with(left.money);
            one.about.short_description = name.into();
            one.life = Life::new(1, position.into(), 0, Levels::one(Class::Warrior, 1));
            let one = world.enter_player(login(name), one, Player::default());
            let room = world.find_room(RoomNumber(room)).unwrap();
            let _ = world.enter(one, room).unwrap();
            one
        };
        let hero = body("Hero", 1, scene.hero.position);
        let others: Vec<CharacterId> = (scene.others.iter())
            .map(|other| {
                let room = if other.is_near { 1 } else { 2 };
                let position = match other.is_dead {
                    true => Position::Dead,
                    false => Position::Standing,
                };
                body(other.name, room, position)
            })
            .collect();
        let is = &scene.hero;
        let floor = world.find_room(RoomNumber(1)).unwrap();
        let mut thing = |name: Option<&str>, place| {
            let item = name.map(|_| Item::new(ItemNumber::NONE))?;
            Some(world.add_item(item, place).unwrap())
        };
        let [carried, lies, worn] = scene.things;
        let things = [
            thing(carried, Place::Carried(hero)),
            thing(lies, Place::Room(floor)),
            thing(worn, Place::Worn(hero, Slot::Head)),
        ];
        Ours {
            scene,
            world,
            hero,
            things,
            random: Seeded::new(seed),
            read: vec![String::new(); others.len() + 1],
            others,
            spell: None,
            program: None,
            known: is
                .known
                .iter()
                .map(|(s, known)| (s.number(), *known))
                .collect(),
            mana: is.mana,
            waits: vec![0; scene.others.len() + 1],
            pages: is
                .pages()
                .iter()
                .map(|(s, uses)| (*s, Page(*uses)))
                .collect(),
            has_book: true,
        }
    }

    /// `WAIT_STATE`: a monster itself, and for a player whoever is their master, so that a player
    /// under a charm waits for nothing. Neither if that is a god.
    fn who_waits(&self) -> Option<usize> {
        let hero = &self.scene.hero;
        let master = hero.master.flatten();
        let is_a_gods = match master {
            Some(master) => self.scene.others[master].is_god(),
            None => hero.is_god,
        };
        match master.filter(|_| !hero.is_monster) {
            _ if is_a_gods => None,
            Some(master) => Some(master + 1),
            None => Some(0),
        }
    }

    /// 0 is the hero.
    fn number(&self, who: CharacterId) -> usize {
        let other = self.others.iter().position(|id| *id == who);
        other.map_or(0, |other| other + 1)
    }
}

/// It is day, and nobody is a god whom others do not see.
impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn rank(&self, _: CharacterId) -> Rank {
        Rank::default()
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

/// All of them read.
impl Connections for Ours<'_> {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Reads
    }

    fn sees_colors(&self, _: CharacterId) -> bool {
        false
    }

    fn playing(&self) -> Vec<CharacterId> {
        std::iter::once(self.hero)
            .chain(self.others.iter().copied())
            .collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let who = self.number(who);
        self.read[who] += std::str::from_utf8(text).unwrap();
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody has a program, and yet {what:?}");
    }

    fn log(&mut self, text: &[u8]) {
        panic!("{} is in the log", String::from_utf8_lossy(text));
    }
}

impl Chances for Ours<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

/// `game` only decides. This does what it says, as the rest of the server would.
impl UserScene for Ours<'_> {
    fn user(&self) -> User {
        let is = &self.scene.hero;
        User {
            is_charmed: is.master.is_some(),
            is_a_gods: is.played_by_a_god == Some(true),
            is_a_monsters: is.is_monster,
            classes: is.classes,
            mana: self.mana,
            in_peace: self.scene.is_peaceful,
        }
    }

    fn known(&self, spell: Skill) -> Known {
        let known = self.known.get(&spell.number()).copied();
        Known(known.filter(|_| self.scene.hero.has_skills).unwrap_or(0))
    }

    fn waits(&mut self, pulses: u32) {
        if let Some(who) = self.who_waits() {
            self.waits[who] = pulses.cast_signed();
        }
    }

    fn takes_mana(&mut self, mana: i32) {
        self.mana -= mana;
    }
}

impl game::spells::casting::Scene for Ours<'_> {
    fn caster(&self) -> Caster {
        let is = &self.scene.hero;
        let silence = match (is.silenced, self.scene.is_silent && !is.is_god) {
            (true, _) => Some(Silence::Theirs),
            (false, true) => Some(Silence::Around),
            (false, false) => None,
        };
        let pages = self.pages.iter().filter(|_| self.has_book);
        Caster {
            is_god: is.is_god,
            learner: is.learner(),
            has_skills: is.has_skills,
            position: is.position,
            mana: self.mana,
            is_charmed: is.is_monster && is.master.is_some(),
            is_a_gods: is.played_by_a_god == Some(true),
            is_humanoid: !is.is_monster || is.race != DRAGON,
            hands_are_full: is.wields && is.holds != Holds::Nothing,
            pages: pages.map(|(spell, _)| *spell).collect(),
            silence,
            in_peace: self.scene.is_peaceful,
        }
    }

    fn is_dead(&self, who: CharacterId) -> bool {
        let other = self.others.iter().position(|id| *id == who);
        other.is_some_and(|other| self.scene.others[other].is_dead)
    }

    fn is_magic_free(&self) -> bool {
        self.scene.is_magic_free
    }

    fn classes_of(&self, who: CharacterId) -> ClassSet {
        match self.number(who) {
            0 => self.scene.hero.classes.set,
            other => self.scene.others[other - 1].classes,
        }
    }

    fn works(&mut self, art: Art, spell: Skill, on: Target, argument: &[u8]) {
        assert_eq!(self.spell, None, "a second spell");
        let who = match on {
            Target::Character(who) => Some(self.number(who)),
            _ => None,
        };
        let what = match on {
            Target::Item(what) => {
                let place = self.things.iter().position(|thing| *thing == Some(what));
                Some(Ok(place.unwrap() + 1))
            }
            Target::Word(word) => Some(Err(String::from_utf8_lossy(word).into_owned())),
            _ => None,
        };
        let classes = &self.scene.hero.classes;
        self.spell = Some(Called {
            number: spell.number(),
            level: classes.levels.of(classes.best_for_magic()),
            who,
            what,
            argument: String::from_utf8_lossy(argument).into_owned(),
        });
        if art == Art::Magic {
            self.program = who;
        }
        if self.scene.loses_the_book {
            self.has_book = false;
        }
    }

    fn reads_page(&mut self, spell: Skill) {
        let at = self.pages.iter().position(|(page, _)| *page == spell);
        let at = at.expect("the page that was read");
        match self.pages[at].1.read() {
            Some(left) => self.pages[at].1 = left,
            None => {
                self.pages.remove(at);
                self.read[0] += "The page goes blank.\n\r";
            }
        }
    }

    fn has_used(&mut self, spell: Skill) {
        if !self.scene.hero.has_skills {
            return;
        }
        let known = self.known.entry(spell.number()).or_default();
        let learner = self.scene.hero.learner();
        if let Learning::Improved(more) = spell.learn(Known(*known), &learner, &mut self.random) {
            *known = more.0;
            self.read[0] += &format!("You have improved in {}!\n\r", spell.terms().name);
        }
    }
}
