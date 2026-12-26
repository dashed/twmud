//! Who gets experience for a kill, in the C++ server (`drive/combat.c`) and in the `World` of `game`.

use game::calendar::{Clock, UnixTime};
use game::channels::log::LogLine;
use game::class::{Class, Levels};
use game::learning;
use game::player::ToWrite;
use game::player::saving::Saving;
use game::random::{Chances, Random};
use game::save::{InFile, Installed, LongText};
use game::sight::View;
use game::skills::{Known, Skill};
use game::telling::{Attention, Connections, Noticed, Stage, colored};
use game::world::flags::{AffectFlags, MonsterFlags, PlayerFlags};
use game::world::live::{CharacterId, Charm, Player, RoomId, World};
use game::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use rules::experience::Learned;

use crate::combat::number::{AFF_GROUP, TYPE_HIT};
use crate::combat::{Answer, Event, Server};
use crate::life::{of_sex, player, with_body, with_record};
use crate::mail::{unused_name, whose};
use crate::places::{Lowest, blank, set_flags};
use crate::session::login;
use crate::shapes::one_with_record_in;
use crate::waits::Waits;
use crate::world::{NOW, small};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Player,
    /// A player in the shape of a monster.
    Shape,
    Monster,
}

impl Body {
    fn flags(self) -> MonsterFlags {
        match self {
            Body::Player => MonsterFlags::default(),
            Body::Shape => MonsterFlags::ISNPC.with(MonsterFlags::POLYSELF),
            Body::Monster => MonsterFlags::ISNPC,
        }
    }

    pub fn plays(self) -> bool {
        self != Body::Monster
    }
}

/// Somebody who may have a part in a kill. The first of all leads whoever follows.
#[derive(Clone, Copy, Debug)]
pub struct Member {
    /// A monster and a shape have one here, of a warrior.
    pub levels: Levels,
    pub body: Body,
    pub is_god: bool,
    /// Whoever plays.
    pub is_paladin: bool,
    pub alignment: i32,
    pub is_grouped: bool,
    pub is_there: bool,
    pub follows: bool,
    /// Whoever follows can be under the charm of the first.
    pub is_charmed: bool,
}

impl Member {
    /// What binds them to others, if they are the one with this number: the first one leads, and
    /// follows nobody.
    fn bonds(&self, who: usize) -> AffectFlags {
        let bonds = [
            (self.is_grouped, AffectFlags::GROUP),
            (
                who > 0 && self.follows && self.is_charmed,
                AffectFlags::CHARM,
            ),
        ];
        let bonds = bonds.into_iter().filter(|(is, _)| *is);
        bonds.fold(AffectFlags::default(), |all, (_, flag)| all.with(flag))
    }

    fn classes(&self) -> u16 {
        u16::from(self.is_paladin) << Class::Paladin as u16
    }

    fn record(&self) -> Player {
        let mut player = Player::default();
        player.rank.trust = i8::from(self.is_god);
        player.learned.classes = self.classes();
        player
    }
}

/// What a monster with one hit point would be worth here. No monster is worth less.
pub const LEAST_WORTH: i64 = 20;

/// Somebody whom one of them kills.
#[derive(Clone, Copy, Debug)]
pub struct Victim {
    pub body: Body,
    pub experience: i64,
    pub alignment: i32,
}

/// A kill in the `World`.
pub struct Kill {
    /// The experience of each before it.
    pub before: Vec<i64>,
    /// Who has a part in it, in their order, and what they learn by it.
    pub parts: Vec<(usize, Option<Learned>)>,
    /// What came of it for each.
    pub after: Vec<After>,
    /// How good or evil each is after it.
    pub alignments: Vec<i32>,
}

/// What somebody has after they learned or forgot something, what they read of it, how often their file
/// was written, and for how many pulses they do nothing else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct After {
    pub experience: i64,
    pub read: String,
    pub saves: usize,
    pub waits: i64,
}

impl After {
    /// Of the server.
    pub fn of(answer: &Answer, who: usize) -> After {
        // Who has killed how many players is not about experience.
        let other = "You just gained $CW1$CN pkill point.";
        let told = answer.events.iter().filter_map(|event| match event {
            Event::Told(how, Some(one), text) if how == "tell_colored" && *one == who => Some(text),
            _ => None,
        });
        let told = told.filter(|text| !text.starts_with(other));
        let read = told.flat_map(|text| colored(text.as_bytes(), true));
        let saves = answer.parts("saved");
        After {
            experience: answer.seen.body(who).experience,
            read: String::from_utf8(read.collect()).unwrap(),
            saves: saves.iter().filter(|part| part[0] == who as i64).count(),
            waits: answer.seen.body(who).waits,
        }
    }
}

/// Everybody reads what they learn, in colors, and nothing else goes on.
struct Lesson {
    world: World,
    read: Vec<(CharacterId, String)>,
    saved: Vec<CharacterId>,
    waits: Waits,
}

impl Lesson {
    fn new(mut world: World) -> Lesson {
        let all: Vec<_> = world.characters().map(|(who, _)| who).collect();
        for who in all {
            assert!(world.choose(who, PlayerFlags::COLOR, true));
        }
        Lesson {
            world,
            read: Vec::new(),
            saved: Vec::new(),
            waits: Waits::default(),
        }
    }

    /// What came of it for somebody since the last time.
    fn after(&mut self, who: CharacterId) -> After {
        self.waits.take(&mut self.world);
        let read = self.read.extract_if(.., |(one, _)| *one == who);
        After {
            waits: self.waits.of(&self.world, who, true),
            experience: self.world.character(who).unwrap().life().experience(),
            read: read.map(|(_, text)| text).collect(),
            saves: self.saved.extract_if(.., |one| *one == who).count(),
        }
    }
}

impl View for Lesson {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Lesson {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Reads
    }

    fn playing(&self) -> Vec<CharacterId> {
        Vec::new()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        let text = String::from_utf8(text.to_vec()).unwrap();
        self.read.push((who, text));
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, what: Noticed) {
        panic!("nobody watches, and yet {what:?}");
    }

    fn keep(&mut self, line: LogLine<'_>) {
        panic!("{} is in the log", String::from_utf8_lossy(line.text()));
    }
}

impl Chances for Lesson {
    fn random(&mut self) -> &mut impl Random {
        fn none<'a>() -> &'a mut Lowest {
            panic!("whoever learns draws nothing")
        }
        none()
    }
}

impl Stage for Lesson {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Clock for Lesson {
    fn now(&self) -> UnixTime {
        NOW
    }
}

/// Nothing is written here, and nobody has to know.
impl Saving for Lesson {
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        let own = whose(&self.world, &save);
        self.saved.push(self.world.body_of(own));
        Err(InFile::Last)
    }
}

/// One of them kills somebody.
pub fn kill_in_rust(people: &[Member], killer: usize, victim: Victim) -> Kill {
    let worth = victim.experience;
    // The more hit points, the more it is worth: `balance_exp`.
    let none = MonsterFlags::default();
    let hit_points = 2 * (worth - LEAST_WORTH);
    let mut monsters = monster(1, none, victim.alignment, 1, hit_points);
    for (who, one) in people.iter().enumerate() {
        let level = one.levels.learner().highest();
        monsters += &monster(2 + who, one.body.flags(), one.alignment, level, 1);
    }
    let mut world = World::new(small(&monsters));
    let rooms = [1, 2].map(|number| world.find_room(RoomNumber(number)).expect("a room"));
    let mut enter = |who: usize, one: &Member| {
        let kind = MonsterNumber(i32::try_from(2 + who).unwrap());
        let id = match one.body {
            Body::Player => with_record(&mut world, kind, 0, one.levels, one.record()),
            Body::Shape | Body::Monster => {
                let made = world.new_monster(kind, NOW, &mut Lowest).unwrap();
                if one.body == Body::Shape {
                    one_with_record_in(&mut world, made, one.levels, one.record());
                }
                made
            }
        };
        let _ = world.enter(id, rooms[usize::from(!one.is_there)]).unwrap();
        assert_eq!(world.character(id).unwrap().life().levels(), one.levels);
        id
    };
    let ids = people.iter().enumerate().map(|(who, one)| enter(who, one));
    let ids: Vec<CharacterId> = ids.collect();
    for (who, one) in people.iter().enumerate() {
        if who > 0 && one.follows {
            world.follow(ids[who], ids[0]).unwrap();
        }
    }
    for (who, one) in people.iter().enumerate() {
        set_flags(&mut world, ids[who], one.bonds(who));
    }
    let experience = |world: &World, who| world.character(who).unwrap().life().experience();
    let before = ids.iter().map(|who| experience(&world, *who)).collect();
    let victim = match victim.body {
        Body::Player => player(&mut world, worth, Levels::one(Class::Warrior, 1)),
        Body::Monster => world
            .new_monster(MonsterNumber(1), NOW, &mut Lowest)
            .unwrap(),
        Body::Shape => unreachable!("whoever dies in a shape is themselves again first"),
    };
    let room = rooms[usize::from(!people[killer].is_there)];
    let _ = world.enter(victim, room).unwrap();
    assert_eq!(experience(&world, victim), worth);
    let place = |who| {
        let place = ids.iter().position(|other| *other == who);
        place.expect("one of them")
    };
    let death = world.kill(victim).expect("it lived");
    let (death, rewards) = world.reward(death, ids[killer]);
    world.revive(death);
    let parts = rewards.into_iter().map(|reward| {
        let learned = reward.learned;
        let now = experience(&world, reward.who);
        assert!(learned.is_none_or(|learned| learned.experience == now));
        (place(reward.who), learned)
    });
    let parts: Vec<(usize, Option<Learned>)> = parts.collect();
    let mut lesson = Lesson::new(world);
    for (who, learned) in &parts {
        learning::by_a_kill(&mut lesson, ids[*who], learned.as_ref());
    }
    let after = ids.iter().map(|who| lesson.after(*who)).collect();
    let stands = |who: &CharacterId| lesson.world.character(*who).unwrap().traits().alignment;
    Kill {
        before,
        parts,
        after,
        alignments: ids.iter().map(stands).collect(),
    }
}

/// The server's answer to the same kill, when they have so much experience before it.
pub fn kill_in_cpp(
    server: &mut Server,
    people: &[Member],
    before: &[i64],
    killer: usize,
    victim: Victim,
) -> Answer {
    let room = |one: &Member| u8::from(!one.is_there);
    for request in ["new", "room 0 0", "room 0 0"] {
        server.set(request);
    }
    for (who, one) in people.iter().enumerate() {
        server.set(format_args!("character {}", room(one)));
        for (class, level) in one.levels.0.into_iter().enumerate() {
            server.set(format_args!("be {who} level_{class} {level}"));
        }
        server.set(format_args!("be {who} experience {}", before[who]));
        server.set(format_args!("be {who} trust {}", u8::from(one.is_god)));
        server.set(format_args!("be {who} class {}", one.classes()));
        server.set(format_args!("be {who} alignment {}", one.alignment));
        server.set(format_args!("be {who} body {}", one.body.flags().0));
        if who > 0 && one.follows {
            server.set(format_args!("follow {who} 0"));
        }
    }
    // Whoever begins to follow leaves the group that they were in.
    for (who, one) in people.iter().enumerate() {
        server.set(format_args!("be {who} affected {}", one.bonds(who).0));
        server.set(format_args!("be {who} connected 1"));
    }
    let dead = people.len();
    server.set(format_args!("character {}", room(&people[killer])));
    server.set(format_args!(
        "be {dead} level_{} 1",
        Class::Warrior as usize
    ));
    server.set(format_args!("be {dead} body {}", victim.body.flags().0));
    server.set(format_args!("be {dead} experience {}", victim.experience));
    server.set(format_args!("be {dead} alignment {}", victim.alignment));
    server.set(format_args!("be {dead} hit 1"));
    server.set(format_args!("choices{}", " 0".repeat(200)));
    server.does(format_args!("damage {killer} {dead} 100 {TYPE_HIT}"))
}

/// Cat, Ben, Ann, a pet that obeys Ben, and whom they kill.
pub const HANDED_OVER: usize = 5;
const CAT: usize = 0;
const BEN: usize = 1;
const ANN: usize = 2;
const PET: usize = 3;
const PREY: usize = 4;

/// Ben leads a group with Ann and the pet. Then Ben follows Cat, who takes Ben in. Who has a part in
/// what one of them kills after it.
pub fn handed_over_in_rust(killer: usize) -> Vec<usize> {
    let kinds = (1..=2).map(|number| monster(number, MonsterFlags::default(), 0, 1, 1));
    let mut world = World::new(small(&kinds.collect::<String>()));
    let room = world.find_room(RoomNumber(1)).expect("a room");
    let people: [CharacterId; HANDED_OVER] = std::array::from_fn(|who| match who {
        CAT | BEN | ANN => player(&mut world, 0, Levels::one(Class::Warrior, 10)),
        _ => {
            let made = world.new_monster(MonsterNumber(1), NOW, &mut Lowest);
            made.unwrap()
        }
    });
    for who in people {
        let _ = world.enter(who, room).unwrap();
    }
    world.follow(people[ANN], people[BEN]).unwrap();
    let charm = Charm::ForGood;
    world.charm(people[PET], people[BEN], charm).unwrap();
    for who in [BEN, ANN, PET] {
        world.take_in(people[BEN], people[who]).unwrap();
    }
    world.follow(people[BEN], people[CAT]).unwrap();
    for who in [CAT, BEN] {
        world.take_in(people[CAT], people[who]).unwrap();
    }
    let death = world.kill(people[PREY]).expect("it lived");
    let (death, rewards) = world.reward(death, people[killer]);
    world.revive(death);
    let place = |who| people.iter().position(|other| *other == who).unwrap();
    rewards.iter().map(|reward| place(reward.who)).collect()
}

/// The same in the server.
pub fn handed_over_in_cpp(server: &mut Server, killer: usize) -> Vec<usize> {
    for request in ["new", "room 0 0"] {
        server.set(request);
    }
    for who in 0..HANDED_OVER {
        server.set("character 0");
        server.set(format_args!(
            "be {who} level_{} 10",
            Class::Warrior as usize
        ));
        if who >= PET {
            server.set(format_args!("be {who} body {}", MonsterFlags::ISNPC.0));
        }
    }
    server.set(format_args!("be {PREY} hit 1"));
    server.set(format_args!("follow {ANN} {BEN}"));
    server.set(format_args!("follow {PET} {BEN}"));
    for who in [BEN, ANN] {
        server.set(format_args!("be {who} affected {AFF_GROUP}"));
    }
    let pet = AffectFlags::CHARM.with(AffectFlags::GROUP);
    server.set(format_args!("be {PET} affected {}", pet.0));
    server.set(format_args!("follow {BEN} {CAT}"));
    for who in [CAT, BEN] {
        server.set(format_args!("be {who} affected {AFF_GROUP}"));
    }
    server.set(format_args!("choices{}", " 0".repeat(200)));
    let killed = server.does(format_args!("damage {killer} {PREY} 100 {TYPE_HIT}"));
    let parts = killed.parts("experience").into_iter();
    parts
        .map(|part| usize::try_from(part[0]).unwrap())
        .collect()
}

/// A kind of monster, as its file has it. The letter N is for those with a number of hit points.
fn monster(
    number: usize,
    flags: MonsterFlags,
    alignment: i32,
    level: u8,
    hit_points: i64,
) -> String {
    let flags = flags.0;
    format!(
        "#{number}\nbody~\na body~\nA body.\n~\n~\n{flags} 0 {alignment} N\n{level} 20 10 {hit_points} 1d2+0\n\
         10 50\n8 8 0\n"
    )
}

/// What comes of a gain, of the same by healing, and of losing it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lives {
    pub learned: After,
    pub healed: After,
    pub lost: After,
}

/// Somebody who plays has so much experience, and then each of these happens to one like them.
pub fn lives_in_rust(levels: Levels, sex: i8, before: i64, by: i32) -> (Learned, Lives) {
    let mut world = World::new(small(&monster(1, MonsterFlags::default(), 0, 1, 1)));
    let [learns, heals] = [(); 2].map(|()| {
        let body = with_body(&mut world, MonsterNumber(1), before, levels);
        let name = unused_name(&world);
        world.enter_player(login(name), of_sex(body, sex), Player::default())
    });
    let learned = world.learn(learns, by).expect("they play");
    let mut lesson = Lesson::new(world);
    learning::by_a_kill(&mut lesson, learns, Some(&learned));
    let lives = Lives {
        learned: lesson.after(learns),
        healed: {
            learning::by_healing(&mut lesson, heals, by);
            lesson.after(heals)
        },
        lost: {
            // Not the wait for what they learned.
            lesson.waits = Waits::default();
            learning::lose(&mut lesson, learns, by);
            lesson.after(learns)
        },
    };
    (learned, lives)
}

/// How likely somebody of this sex, whatever number it is, is to make friends in a world.
pub fn makes_friends(sex: i8) -> i32 {
    let mut world = World::new(small(&monster(1, MonsterFlags::default(), 0, 1, 1)));
    let body = with_body(
        &mut world,
        MonsterNumber(1),
        0,
        Levels::one(Class::Bard, 20),
    );
    let who = world.enter_player(login("Somebody"), of_sex(body, sex), Player::default());
    world.teach(who, Skill::Friends, Known(50));
    world.chance_of(who, Skill::Friends)
}

/// The same in the server.
pub fn lives_in_cpp(server: &mut Server, levels: Levels, sex: i8, before: i64, by: i32) -> Lives {
    let mut somebody = |experience: i64, happens: String| {
        for request in ["new", "room 0 0", "character 0"] {
            server.set(request);
        }
        for (class, level) in levels.0.into_iter().enumerate() {
            server.set(format_args!("be 0 level_{class} {level}"));
        }
        server.set(format_args!("be 0 sex {sex}"));
        server.set("be 0 connected 1");
        server.set(format_args!("be 0 experience {experience}"));
        server.does(happens)
    };
    let learned = After::of(&somebody(before, format!("gain 0 {by}")), 0);
    let lost = somebody(learned.experience, format!("gain 0 {}", -by));
    Lives {
        lost: After::of(&lost, 0),
        healed: After::of(&somebody(before, format!("heals 0 {by}")), 0),
        learned,
    }
}

/// Somebody who dies.
#[derive(Clone, Copy, Debug)]
pub struct Mortal {
    pub levels: Levels,
    pub experience: i64,
    pub race: i16,
    pub sex: i8,
}

/// What is left of them after a death: their experience, the class, the level and the experience that
/// a resurrection gives back, and their title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remains {
    pub experience: i64,
    pub death: Option<[i64; 3]>,
    pub title: String,
}

const TITLE: &str = "the only one";

pub fn dies_in_rust(who: &Mortal) -> Remains {
    let race = who.race;
    let flags = MonsterFlags::default().0;
    let body = format!(
        "#1\nbody~\na body~\nA body.\n~\n~\n{flags} 0 0 N\n1 20 10 1 1d2+0\n\
         -1 10 50 {race}\n8 8 0\n"
    );
    let mut world = World::new(small(&body));
    let record = Player {
        title: LongText::new(TITLE).unwrap(),
        ..Player::default()
    };
    let body = with_body(&mut world, MonsterNumber(1), who.experience, who.levels);
    let one = world.enter_player(login("Somebody"), of_sex(body, who.sex), record);
    let is = world.character(one).unwrap();
    assert_eq!(is.traits().race, race);
    assert_eq!(world.numbers_of(one).unwrap().sex, who.sex);
    let death = world.kill(one).expect("they lived").unrewarded();
    let buried = world.bury(death, blank(ItemNumber::NONE), &mut Lowest);
    let dead = buried.expect("they were there").character;
    let player = dead.player().expect("they play");
    let title = String::from_utf8(player.title.as_bytes().to_vec());
    Remains {
        experience: dead.life().experience(),
        death: player.learned.death.as_ref().map(|death| {
            [
                i64::from(death.class),
                i64::from(death.level),
                i64::from(death.experience),
            ]
        }),
        title: title.unwrap(),
    }
}

pub fn dies_in_cpp(server: &mut Server, who: &Mortal) -> Remains {
    for request in ["new", "room 0 0", "character 0"] {
        server.set(request);
    }
    for (class, level) in who.levels.0.into_iter().enumerate() {
        server.set(format_args!("be 0 level_{class} {level}"));
    }
    server.set(format_args!("be 0 experience {}", who.experience));
    server.set(format_args!("be 0 race {}", who.race));
    server.set(format_args!("be 0 sex {}", who.sex));
    server.set(format_args!("called 0 {TITLE}"));
    let dead = server.does("die 0");
    let [[0, experience]] = dead.parts("dead")[..] else {
        panic!("{:?}", dead.events)
    };
    let [[0, valid, class, level, before]] = dead.parts("raised_with")[..] else {
        panic!("{:?}", dead.events)
    };
    let title = dead.events.iter().find_map(|event| match event {
        Event::Told(how, Some(0), title) if how == "called" => Some(title.clone()),
        _ => None,
    });
    Remains {
        experience: *experience,
        death: (*valid != 0).then_some([*class, *level, *before]),
        title: title.expect("they are called something"),
    }
}
