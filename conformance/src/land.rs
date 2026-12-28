//! A small land that a test makes: rooms, and who and what is in them. It is laid out in the C++ server
//! (`drive/land.h`) and in the world of `game`, where the two are then asked the same.

use std::collections::BTreeSet;
use std::mem;

use game::calendar::SECONDS_IN_A_YEAR;
use game::class::{Class, ClassSet, Levels};
use game::commands::Group;
use game::effects::Effects;
use game::effects::change::{Change, Flags};
use game::effects::lasting::{Effect, Form, Hands, Lasts};
use game::effects::numbers::Numbers;
use game::random::Random;
use game::save::record::Skills;
use game::save::{LongText, Skill};
use game::sight::View;
use game::skills::Known;
use game::skills::Skill::{Meditate, Search};
use game::world::code::Coded;
use game::world::flags::{
    AffectFlags, DoorFlags, ItemFlags, MonsterFlags, MoreAffectFlags, PlayerFlags, RoomFlags,
    WearFlags,
};
use game::world::live::player::Player;
use game::world::live::{
    self, Causes, CharacterId, Condition, Conditions, Energy, ItemId, Life, Money, Newcomer,
    OwnFlags, Remains, RoomId, Slot, Things, Weight, World,
};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{self, Extra, Immunity, Sounds};
use game::world::text::Text;

use crate::arrivals::login;
use crate::commands::hex;
use crate::movement::flag::{ACT_ISNPC, ACT_POLYSELF};
use crate::places::{Place, blank, give, seat, set_flags, unbound};
use crate::shapes::in_shape;
use crate::shops::Goods;
use crate::world::{NOW, with_zones_asleep};

const ITEM_INVISIBLE: i64 = 1 << 5;

/// Behind the two that a driver may give something of its own.
const FIRST_KIND: usize = 2;
/// The number of an item that the scene does not have: it has come since.
pub const NEW: usize = usize::MAX;

const APPLY_INT: i8 = 3;
const APPLY_CON: i8 = 5;
const APPLY_AGE: i8 = 9;
const APPLY_MANA: i8 = 12;
const APPLY_HIT: i8 = 13;
const APPLY_MOVE: i8 = 14;

/// Rooms, characters and items count from 0. The words of flags are the server's own, and those of
/// the characters are in [`crate::movement::flag`].
#[derive(Clone, Debug, Default)]
pub struct Land {
    /// The numbers of the rooms follow each other. So many come before that of the first.
    pub rooms_before: i64,
    pub rooms: Vec<Room>,
    /// Each comes into its room after those before it.
    pub characters: Vec<Character>,
    /// Each comes to its place after those before it, and may be in one of them.
    pub items: Vec<Thing>,
}

#[derive(Clone, Debug, Default)]
pub struct Room {
    pub flags: i64,
    pub night: bool,
    pub name: Text,
    pub description: Text,
    pub sector: i64,
    pub exits: Vec<(Direction, Exit)>,
    pub extras: Vec<Extra>,
    pub zone: u16,
    /// It has a zone of its own, whatever [`Room::zone`] says, and that was swept. It does not sleep if
    /// a mortal player is there.
    pub is_swept: bool,
}

impl Room {
    /// The zone of this one, which is at this place among the rooms.
    pub fn zone(&self, place: usize) -> usize {
        if self.is_swept {
            1 + place
        } else {
            self.zone.into()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Exit {
    /// The number of a room: 1 for the first, if [`Land::rooms_before`] says nothing else.
    pub to: i64,
    pub flags: i64,
    pub keyword: Text,
    pub description: Text,
}

#[derive(Clone, Debug, Default)]
pub struct Character {
    pub room: Option<usize>,
    /// The words that mean them.
    pub words: Text,
    /// What others read.
    pub name: Text,
    pub body: i64,
    pub flags: i64,
    pub affected: i64,
    pub trust: i64,
    pub all_seeing: bool,
    /// `GCMD_*`: the groups of commands that a god has. Whoever is all-seeing has one of them.
    pub groups: u32,
    pub invisible: i64,
    pub sees: i64,
    pub classes: i64,
    pub level: i64,
    pub position: i64,
    pub sex: i64,
    /// This is a monster, and one of the players before is in it. If it is [`ACT_POLYSELF`] it is the
    /// shape of theirs, and has what goes along with them. Their own body is under nothing then, and in
    /// a room in which nobody else is but others who wait, or in none. Otherwise they have borrowed it.
    pub shape_of: Option<usize>,
    /// This is a monster of the same kind as an earlier one, and has the same level, body, sex,
    /// alignment, hit points and positions. All others are of a kind of their own.
    pub like: Option<usize>,
    /// A particular number for a monster of its own kind, for a procedure that asks about it.
    /// Keep these in ascending order like the file.
    pub kind_number: Option<MonsterNumber>,
    /// What others hear of a monster in its room, and next door.
    pub sounds: Option<[Text; 2]>,
    /// The race of a monster that has no [`Vitals`], which say it for all others.
    pub race: i16,
    /// That of a monster. None is as its kind has it.
    pub intelligence: Option<i8>,
    /// How a monster is described where it stands. A player is not.
    pub long: Text,
    pub description: Text,
    pub title: Text,
    /// With which others a monster has its turns.
    pub beat: u8,
    /// The position in which a monster is as it is described.
    pub at_rest: i64,
    pub alignment: i64,
    /// Without a pair, start with 100 of 100 as in `new_character` in `drive/land.h`.
    pub hit_points: Option<i32>,
    pub most_hit_points: i64,
    /// The second word of what they are affected by.
    pub more: i64,
    /// Skills and spells that last, by their numbers.
    pub under: Vec<i16>,
    /// More of them, for which one of the characters pays so much mana each hour.
    pub paid: Vec<(i16, usize, i32)>,
    /// How well they know other skills and spells than these two here, in percent.
    pub knows: Vec<(game::skills::Skill, u8)>,
    /// What a form makes of their hands, if they are under one. Hammers, if this says nothing.
    pub hands: Option<Hands>,
    /// How well they search, in percent.
    pub search: u8,
    /// The number of the guild that they are in, or 0, and whether other players may attack them.
    pub guild: i32,
    /// What they are in it: `GUILD_GM` and the others. Only `guilds` tells the server.
    pub role: i32,
    pub has_agreed: bool,
    /// The number of a guild for which boards take them, whatever guild they are in: `in_guild`.
    pub seems_of_guild: i32,
    /// Those whom they ride, and fight.
    pub mount: Option<usize>,
    pub opponent: Option<usize>,
    /// Who has none is healthy, with [`Character::hit_points`]: for a test in which it does not matter.
    pub vitals: Option<Vitals>,
    /// The same for what somebody may ask about themselves. Nobody has both.
    pub own: Option<Own>,
}

impl Character {
    fn number_of_kind(&self, n: usize) -> MonsterNumber {
        self.kind_number.unwrap_or(MonsterNumber(n as i32 + 1))
    }

    fn hit_points(&self) -> i32 {
        let some = self.hit_points.unwrap_or(100);
        self.vitals.map_or(some, |vitals| vitals.hit_points)
    }

    /// All that a driver has to be asked for after `character` or `returns`, for number `n`.
    fn requests(&self, n: usize) -> Vec<String> {
        let mut requests = Vec::new();
        for (what, value) in [
            ("body", self.body),
            ("flags", self.flags),
            ("affected", self.affected),
            ("trust", self.trust),
            ("all_seeing", self.all_seeing.into()),
            ("groups", self.groups.into()),
            ("invisible", self.invisible),
            ("sees", self.sees),
            ("classes", self.classes),
            ("sex", self.sex),
            ("alignment", self.alignment),
            ("more", self.more),
            ("searching", self.search.into()),
            ("beat", self.beat.into()),
            ("guild", self.guild.into()),
            ("seems_of_guild", self.seems_of_guild.into()),
            ("agreed", self.has_agreed.into()),
        ] {
            if value != 0 {
                requests.push(format!("be {n} {what} {value}"));
            }
        }
        if let Some(hit_points) = self.hit_points {
            requests.push(format!("be {n} hit_points {hit_points}"));
            requests.push(format!("be {n} most_hit_points {}", self.most_hit_points));
        }
        requests.push(format!("be {n} level {}", self.level));
        requests.push(format!("be {n} position {}", self.position));
        requests.push(format!("be {n} default {}", self.at_rest));
        if self.is_monster() {
            let kind = FIRST_KIND + self.like.unwrap_or(n);
            requests.push(format!("be {n} kind {kind}"));
            if let Some(MonsterNumber(number)) = self.kind_number {
                requests.push(format!("be {n} kind_number {number}"));
            }
        }
        requests.extend(self.vitals.map(|vitals| vitals.request(n)));
        if let Some(own) = &self.own {
            requests.push(own.request(n));
            let [kills, killed] = own.kills;
            for (what, value) in [("kills", kills), ("killed", killed), ("idle", own.idle)] {
                if value != 0 {
                    requests.push(format!("be {n} {what} {value}"));
                }
            }
        }
        if let Some(behind) = self.shape_of {
            requests.push(format!("be {n} shape_of {behind}"));
        }
        requests.extend(self.under.iter().map(|of| format!("be {n} under {of}")));
        let knows = self.knows.iter();
        requests.extend(knows.map(|(of, well)| format!("be {n} knows {} {well}", of.number())));
        requests.extend(self.intelligence.map(|is| format!("be {n} int {is}")));
        for (which, text) in ["heard", "far"].iter().zip(self.sounds.iter().flatten()) {
            requests.push(format!("called {n} {which} {}", hex(text.as_bytes())));
        }
        requests.push(format!("be {n} hands {}", strike(self.hands())));
        for (which, text) in [
            ("description", &self.description),
            ("long", &self.long),
            ("title", &self.title),
        ] {
            // A monster has all three, and be they empty. A save always has a title.
            if which == "title" || self.described_by(text).is_some() {
                requests.push(format!("called {n} {which} {}", hex(text.as_bytes())));
            }
        }
        requests
    }

    fn described_by<'a>(&self, text: &'a Text) -> Option<&'a Text> {
        (self.is_monster() || !text.is_empty()).then_some(text)
    }

    fn hands(&self) -> Hands {
        self.hands.unwrap_or(Hands::Hammers)
    }

    pub fn is_monster(&self) -> bool {
        self.body & ACT_ISNPC != 0
    }

    /// The room, the words and the name, as `character` and `returns` want them.
    fn introduction(&self) -> String {
        let (words, name) = (hex(self.words.as_bytes()), hex(self.name.as_bytes()));
        format!("{} {words} {name}", or_none(self.room))
    }

    /// What a driver has to be asked for when number `n`, who left, is there again.
    pub fn returns(&self, n: usize) -> Vec<String> {
        let mut requests = vec![format!("returns {n} {}", self.introduction())];
        requests.extend(self.requests(n));
        requests
    }

    fn levels(&self) -> Levels {
        levels(self.classes, self.level)
    }

    /// Without what only a player has, if this is a monster. The classes and the settings of whoever is
    /// in a shape go along into it: a scene says that afterwards.
    pub fn possible(self) -> Character {
        match self.is_monster() {
            true => Character {
                trust: 0,
                groups: 0,
                all_seeing: false,
                classes: 0,
                guild: 0,
                ..self
            },
            false => self,
        }
    }

    fn player(&self) -> Player {
        let title = LongText::new(self.title.as_bytes()).expect("no longer than one of a save");
        let mut player = Player {
            title: Some(title),
            ..Player::default()
        };
        player.rank.trust = self.trust as i8;
        player.settings.flags = PlayerFlags(self.flags.cast_unsigned());
        player.rank.god.commands = self.groups;
        if self.all_seeing {
            player.rank.god.commands |= 1 << Group::High as u32;
        }
        player.kills.flags = self.has_agreed.into();
        (player.guild.papers.number, player.guild.papers.flags) = (self.guild, self.role);
        player.learned.classes = self.classes as u16;
        let mut skills = vec![Skill::default(); Skills::MOST];
        skills[usize::from(Search.number())].learned = self.search;
        if let Some(vitals) = &self.vitals {
            skills[usize::from(Meditate.number())].learned = vitals.meditation;
        }
        for (skill, well) in &self.knows {
            skills[usize::from(skill.number())].learned = *well;
        }
        player.learned.skills = skills.into_iter().collect();
        if let Some(own) = &self.own {
            (player.account.played, player.account.logon) = (own.played, own.since);
            player.account.dropped = own.dropped;
            player.learned.hero = own.hero;
            (player.settings.wimpy, player.rank.god.position) = (own.wimpy, own.office);
            [player.kills.count, player.kills.killed] = own.kills;
            player.rank.poofs.set = own.poofs;
            player.learned.hit_point_rule = own.rule;
            player.learned.practices = own.practices;
            player.account.deletion = own.deletion;
        }
        player
    }
}

/// What somebody may ask about themselves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    /// Their sex is that of the [`Character`], and they seem to be in no guild.
    pub numbers: Numbers,
    pub race: i16,
    pub immunity: Immunity,
    /// In hand, and in the bank.
    pub gold: [i32; 2],
    pub hero: i32,
    /// In seconds.
    pub played: i32,
    /// Since when they play, in seconds since 1970.
    pub since: i64,
    /// How often they have lost their link, one time after the other.
    pub dropped: i32,
    pub mana: i16,
    pub movement: i16,
    /// How drunk, full and quenched they are.
    pub feels: [i8; 3],
    pub experience: i64,
    /// The hit points at which they flee.
    pub wimpy: i16,
    /// What a god is, a bit for each.
    pub office: i32,
    /// How many players they have killed, and how often a player has killed them.
    pub kills: [i32; 2],
    /// For how many hours of the game they have typed nothing.
    pub idle: i32,
    /// Whether a god has chosen what others read when they come, 1, and when they go, 2.
    pub poofs: i8,
    /// By which rule their hit points grow, how often they can practice, and whether their save may go. These
    /// three only [`stat`](crate::stat) shows, and only it says them to a driver.
    pub rule: i32,
    pub practices: i8,
    pub deletion: i16,
}

const FEELS: [Condition; 3] = [Condition::Drunk, Condition::Full, Condition::Quenched];

impl Own {
    /// What a monster has from its kind.
    fn of_a_monster(world: &World, id: CharacterId) -> Option<Own> {
        let is = world.character(id)?;
        let money = world.money(id)?;
        let flags = is.own_flags();
        let numbers = *is.causes().own();
        Some(Own {
            numbers,
            race: is.traits().race,
            immunity: flags.immunity,
            gold: [money.in_hand(), money.in_bank()].map(u32::cast_signed),
            since: is.plays().since.0,
            mana: is.energy().mana(),
            movement: is.energy().movement(),
            feels: FEELS.map(|which| is.conditions().of(which)),
            experience: is.life().experience(),
            ..Own::default()
        })
    }

    fn request(&self, who: usize) -> String {
        let is = &self.numbers;
        let small = [
            is.strength.points,
            is.dexterity,
            is.intelligence,
            is.wisdom,
            is.constitution,
            is.charisma,
        ];
        let kinds = [
            self.immunity.immune,
            self.immunity.resistant,
            self.immunity.susceptible,
        ];
        let numbers = small.map(i64::from).into_iter();
        let numbers = numbers
            .chain([is.strength.percent.into(), is.born, self.since])
            .chain([is.weight, is.height, self.played, self.hero].map(i64::from))
            .chain(self.gold.map(i64::from))
            .chain(is.saving_throws.map(i64::from))
            .chain(kinds.map(|kinds| i64::from(kinds.0)))
            .chain([self.race.into(), is.most_hit_points.into()])
            .chain([self.mana, is.more_mana, self.movement, is.more_movement].map(i64::from))
            .chain([is.armor, is.hit_bonus, is.damage_bonus].map(i64::from))
            .chain([is.dice, is.sides].map(i64::from))
            .chain(self.feels.map(i64::from))
            .chain([self.experience, self.wimpy.into(), self.office.into()])
            .chain([self.poofs.into(), self.dropped.into()]);
        let numbers: Vec<_> = numbers.map(|number| number.to_string()).collect();
        format!("own {who} {}", numbers.join(" "))
    }

    fn give(&self, to: &mut Newcomer) {
        let own_flags = OwnFlags::OfRecord(Flags {
            immunity: self.immunity,
            ..Flags::default()
        });
        let numbers = Numbers {
            sex: to.causes.own().sex,
            ..self.numbers
        };
        to.causes = Causes::new(numbers, own_flags, Effects::default());
        to.money = Money::new(self.gold[0], self.gold[1]);
        to.traits.race = self.race;
        to.energy = Energy::new(self.mana, self.movement);
        let [drunk, full, quenched] = self.feels;
        to.conditions = Conditions::new(drunk, full, quenched);
    }
}

/// How somebody is, and what it depends on.
#[derive(Clone, Copy, Debug)]
pub struct Vitals {
    /// Above -11: nobody here is dead. With less than one, their position follows from it.
    pub hit_points: i32,
    pub most_hit_points: i32,
    pub mana: i16,
    pub more_mana: i16,
    pub movement: i16,
    pub more_movement: i16,
    pub drunk: i8,
    pub full: i8,
    pub quenched: i8,
    /// In seconds since 1970; whole years of the game for a monster.
    pub birth: i64,
    pub constitution: i8,
    pub race: i16,
    /// How well they can meditate, in percent. Not for a monster, who has not learned anything.
    pub meditation: u8,
}

impl Vitals {
    fn request(&self, who: usize) -> String {
        let numbers = [
            self.hit_points.into(),
            self.most_hit_points.into(),
            self.mana.into(),
            self.more_mana.into(),
            self.movement.into(),
            self.more_movement.into(),
            self.drunk.into(),
            self.full.into(),
            self.quenched.into(),
            self.birth,
            self.constitution.into(),
            self.race.into(),
            self.meditation.into(),
        ];
        let numbers = numbers.map(|number: i64| number.to_string());
        format!("vitals {who} {}", numbers.join(" "))
    }

    fn give(&self, to: &mut Newcomer, position: i8, level: Levels) {
        let own = Numbers {
            most_hit_points: self.most_hit_points,
            more_mana: self.more_mana,
            more_movement: self.more_movement,
            born: self.birth,
            constitution: self.constitution,
            ..*to.causes.own()
        };
        // The driver gives them a race, and nothing that comes with it.
        let own_flags = OwnFlags::OfRecord(Flags::default());
        to.causes = Causes::new(own, own_flags, Effects::default());
        to.life = Life::new(
            self.hit_points.max(1),
            Coded::from_number(position),
            0,
            level,
        );
        to.energy = Energy::new(self.mana, self.movement);
        to.conditions = Conditions::new(self.drunk, self.full, self.quenched);
        to.traits.race = self.race;
    }

    /// A monster has its race and hit points from its kind, and the rest like any other in the
    /// game: from effects, and from what it did.
    fn give_monster(&self, world: &mut World, who: CharacterId) {
        let is = world.character(who).expect("it has just come");
        let feels = FEELS.map(|which| is.conditions().of(which));
        // No monster is ever hungry, thirsty or drunk, but for a shape.
        assert_eq!(feels, [self.drunk, self.full, self.quenched]);
        let has = *is.causes().own();
        let (mana, movement) = (is.energy().mana(), is.energy().movement());
        let years = (has.born - self.birth) / SECONDS_IN_A_YEAR;
        let mana_by = i64::from(self.more_mana) - i64::from(has.more_mana);
        let hit_points_by = i64::from(self.most_hit_points) - i64::from(has.most_hit_points);
        let movement_by = i64::from(self.more_movement) - i64::from(has.more_movement);
        let constitution_by = i64::from(self.constitution) - i64::from(has.constitution);
        for (on, by) in [
            (APPLY_AGE, years),
            (APPLY_MANA, mana_by),
            (APPLY_HIT, hit_points_by),
            (APPLY_MOVE, movement_by),
            (APPLY_CON, constitution_by),
        ] {
            let mut effects = world.effects_mut(who).expect("it has just come");
            effects.begin(changes(on, by));
        }
        let born = world.numbers_of(who).expect("it has just come").born;
        assert_eq!(born, self.birth, "a monster ages by whole years");
        world.pay_mana(who, i32::from(mana) - i32::from(self.mana));
        world.pay_movement(who, i32::from(movement) - i32::from(self.movement));
    }
}

#[derive(Clone, Debug)]
pub struct Thing {
    pub place: Place,
    pub invisible: bool,
    /// The words that mean it.
    pub words: Text,
    pub name: Text,
    /// What it gives to who wears it, up to five times: which `APPLY_`, and how much or which flags.
    pub effects: Vec<(i64, i64)>,
    /// It is of the only kind there is, which has the number 1. All others are of none.
    pub of_a_kind: bool,
    /// One of the boards or clan items with a real entry in the driver.
    pub board: Option<i32>,
    /// It is of the kind with this number, one of the goods: see [`hero`](crate::hero).
    pub of: Option<i32>,
    /// Besides [`Thing::invisible`].
    pub flags: i64,
    pub kind: i64,
    pub level: i64,
    pub values: [i32; 4],
    /// Whoever is no higher god can take it, too.
    pub can_be_taken: bool,
    pub weight: i32,
    pub cost: i32,
    /// It is of a kind of its own, of containers for drinks that weigh this much without what is in them.
    pub empty: Option<i32>,
    /// The name of a player whose corpse it is.
    pub remains: Option<Text>,
    /// What it costs a day in an inn, which keeps none below 0.
    pub rent: i32,
    /// Where it lies.
    pub description: Text,
    /// What is written on it.
    pub action: Text,
    pub extras: Vec<Extra>,
}

impl Default for Thing {
    fn default() -> Thing {
        Thing {
            place: Place::Room(0),
            invisible: false,
            of_a_kind: false,
            board: None,
            of: None,
            words: Text::default(),
            name: Text::default(),
            flags: 0,
            kind: 0,
            level: 0,
            values: [0; 4],
            can_be_taken: false,
            weight: 0,
            cost: 0,
            empty: None,
            remains: None,
            rent: 0,
            description: Text::default(),
            action: Text::default(),
            extras: Vec::new(),
            effects: Vec::new(),
        }
    }
}

/// As a driver has it.
pub(crate) fn or_none(number: Option<usize>) -> i64 {
    number.map_or(-1, |number| number as i64)
}

impl Character {
    /// `IS_PC` and not `IS_IMMORTAL`
    fn is_mortal_player(&self) -> bool {
        (self.body & ACT_ISNPC == 0 || self.body & ACT_POLYSELF != 0) && self.trust == 0
    }
}

impl Land {
    /// drive/telling.c assigns each of these numbers an entry.
    /// is_board covers both boards and the goods of a clan keep.
    pub(crate) fn goods(&self) -> Goods {
        let mut goods = Goods::default();
        let numbers = self.items.iter().filter_map(|thing| thing.board);
        for number in numbers.collect::<BTreeSet<_>>() {
            goods.items.push_str(&format!(
                "#{number}\nboard~\na board~\nA board.~\n~\n24 0 1\n0 0 0 0\n1 1 0\n0 0 0\n"
            ));
        }
        goods
    }

    /// Gives each monster what it has from its kind, so that the server has the same. A weapon makes a
    /// monster stronger, and does so in both servers when it gets it: that is not from its kind.
    pub fn ask_monsters(&mut self) {
        let items = mem::take(&mut self.items);
        let ours = Ours::new(self);
        let own = |id: &CharacterId| Own::of_a_monster(&ours.world, *id);
        let all: Vec<_> = ours.characters.iter().map(own).collect();
        self.items = items;
        for (who, own) in self.characters.iter_mut().zip(all) {
            if who.body & ACT_ISNPC != 0 {
                who.own = own;
            }
        }
    }

    /// The number that a room has in the world.
    pub fn number_of(&self, room: usize) -> i64 {
        self.rooms_before + 1 + room as i64
    }

    /// The rooms whose zone sleeps. The store in which bodies wait never does, as in the game.
    pub fn asleep(&self) -> impl Iterator<Item = usize> {
        let swept = self
            .rooms
            .iter()
            .enumerate()
            .filter(|(_, room)| room.is_swept);
        swept.map(|(n, _)| n).filter(|n| {
            let mut mortals = self.characters.iter().filter(|who| who.is_mortal_player());
            let is_store = self.number_of(*n) == RoomNumber::STORAGE.0;
            !is_store && !mortals.any(|who| who.room == Some(*n))
        })
    }

    /// What a driver is asked for to have it.
    pub fn requests(&self) -> Vec<String> {
        let mut requests = vec![format!("new {}", self.number_of(0))];
        let mut ask = |request: String| requests.push(request);
        let extra = |kind: &str, n: usize, is: &Extra| {
            let [words, text] = [&is.keywords, &is.description].map(|text| hex(text.as_bytes()));
            format!("extra {kind} {n} {words} {text}")
        };
        for (n, room) in self.rooms.iter().enumerate() {
            ask(format!("room {} {}", room.flags, i64::from(room.night)));
            let [name, text] = [&room.name, &room.description].map(|text| hex(text.as_bytes()));
            ask(format!("shown {n} {} {name} {text}", room.sector));
            // Also one that was swept and is awake.
            if room.zone(n) != 0 {
                ask(format!("zone {n} {}", room.zone(n)));
            }
            for (direction, exit) in &room.exits {
                let texts = [&exit.keyword, &exit.description];
                let [door, text] = texts.map(|text| hex(text.as_bytes()));
                let (to, flags) = (exit.to, exit.flags);
                ask(format!(
                    "exit {n} {} {to} {flags} {door} {text}",
                    direction.number()
                ));
            }
            for is in &room.extras {
                ask(extra("room", n, is));
            }
        }
        for (n, who) in self.characters.iter().enumerate() {
            ask(format!("character {}", who.introduction()));
            who.requests(n).into_iter().for_each(&mut ask);
        }
        for (n, who) in self.characters.iter().enumerate() {
            for (what, other) in [("riding", who.mount), ("fighting", who.opponent)] {
                if let Some(other) = other {
                    ask(format!("be {n} {what} {other}"));
                }
            }
            for (of, by, cost) in &who.paid {
                ask(format!("be {n} paid {of} {by} {cost}"));
            }
        }
        for (n, item) in self.items.iter().enumerate() {
            let (words, name) = (hex(item.words.as_bytes()), hex(item.name.as_bytes()));
            let flags = item.flags | (i64::from(item.invisible) * ITEM_INVISIBLE);
            ask(format!("item {flags} {words} {name}"));
            for (on, by) in &item.effects {
                ask(format!("gives {n} {on} {by}"));
            }
            let texts = [&item.description, &item.action].map(|text| hex(text.as_bytes()));
            let ([a, b, c, d], [text, action]) = (item.values, texts);
            let (kind, level) = (item.kind, item.level);
            ask(format!(
                "like {n} {kind} {level} {a} {b} {c} {d} {text} {action}"
            ));
            if item.rent != 0 {
                ask(format!("costs {n} {}", item.rent));
            }
            for is in &item.extras {
                ask(extra("item", n, is));
            }
            if item.of_a_kind {
                ask(format!("of_a_kind {n}"));
            }
            if item.can_be_taken || (item.weight, item.cost) != (0, 0) {
                let taken = i32::from(item.can_be_taken);
                let (weight, cost) = (item.weight, item.cost);
                ask(format!("handle {n} {taken} {weight} {cost}"));
            }
            if let Some(weight) = item.empty {
                ask(format!("cup {n} {weight}"));
            }
            if let Some(name) = &item.remains {
                ask(format!("remains {n} {}", hex(name.as_bytes())));
            }
            ask(format!("put {n} {}", item.place));
        }
        // Whoever is there already has not woken it.
        for n in self.asleep() {
            ask(format!("swept {n}"));
        }
        requests
    }
}

/// Always the lowest number, but a new monster gets this beat.
struct Beat(u8);

impl Random for Beat {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        match (from, to) {
            (0, 199) => self.0.into(),
            _ => from,
        }
    }

    fn number_range(&mut self, from: i32, _: i32) -> i32 {
        from
    }
}

/// Something that changes one number of somebody, for longer than any test lasts.
pub(crate) fn changes(on: i8, by: i64) -> Effect {
    Effect {
        of: 0,
        left: 100,
        change: Change { on, by, flags: 0 },
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    }
}

/// How somebody strikes with such hands: `TYPE_` in spells.h.
pub fn strike(hands: Hands) -> i64 {
    match hands {
        Hands::Hammers => 505,
        Hands::Blades => 500,
        Hands::Lances => 499,
        Hands::Claws => 502,
    }
}

/// As good in each class that they have. Who has none is a warrior, as every monster.
pub(crate) fn levels(classes: i64, level: i64) -> Levels {
    let (set, level) = (ClassSet(classes as u16), level as u8);
    match classes {
        0 => Levels::one(Class::Warrior, level),
        _ => Levels(Class::ALL.map(|class| if set.has(class) { level } else { 0 })),
    }
}

/// These are set for whoever acts in a monster, and no others.
pub(crate) fn choose(world: &mut World, monster: CharacterId, flags: PlayerFlags) {
    for flag in (0..64).map(|bit| PlayerFlags(1 << bit)) {
        if world.has_chosen(monster, flag) != flags.has(flag) {
            assert!(world.choose(monster, flag, flags.has(flag)));
        }
    }
}

/// A spell or a skill that does nothing but last.
fn lasting(of: i16) -> Effect {
    Effect {
        of,
        left: 1,
        change: Change::default(),
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    }
}

/// The same land in the world of `game`.
pub struct Ours<'a> {
    pub land: &'a Land,
    pub world: World,
    pub rooms: Vec<RoomId>,
    pub characters: Vec<CharacterId>,
    pub items: Vec<ItemId>,
}

impl<'a> Ours<'a> {
    pub fn new(land: &'a Land) -> Ours<'a> {
        Ours::with_goods(land, &land.goods())
    }

    pub fn with_goods(land: &'a Land, goods: &Goods) -> Ours<'a> {
        Self::with_limits(land, goods, &[])
    }

    pub(crate) fn with_limits(
        land: &'a Land,
        goods: &Goods,
        limits: &[(ItemNumber, i32)],
    ) -> Ours<'a> {
        // Each is of a kind of their own, for what nothing changes: the number, what it is like, and
        // the position, twice, before the sex. A player has theirs from a save, where it can be any
        // number.
        let kind = |(n, is): (usize, &Character)| {
            let (flags, level) = (is.body & !ACT_ISNPC, is.level);
            let (position, at_rest) = (is.position, is.at_rest);
            let sex = if is.is_monster() { is.sex } else { 0 };
            let (hit_points, alignment) = (is.hit_points().max(1), is.alignment);
            let race = is.vitals.map_or(is.race, |vitals| vitals.race);
            format!(
                "#{}\nbody~\na body~\nA body.\n~\n~\n{flags} 0 {alignment} N\n\
                 {level} 20 10 {hit_points} 1d2+0\n-1 10 50 {race}\n{position} {at_rest} {sex}\n",
                is.number_of_kind(n).0
            )
        };
        let kinds: String = land.characters.iter().enumerate().map(kind).collect();
        let asleep = land.asleep().map(|room| land.rooms[room].zone(room));
        let asleep: Vec<_> = asleep.collect();
        let number = |room| land.number_of(room) as usize;
        let rooms = number(0)..=number(land.rooms.len());
        let mut definitions = with_zones_asleep(rooms, &kinds, &asleep, goods);
        definitions.zones[0]
            .commands
            .extend(limits.iter().map(|&(item, limit)| template::Command {
                only_after: 0,
                action: template::Action::Limit { item, limit },
            }));
        let world = World::new(definitions);
        let id = |room| world.find_room(RoomNumber(land.number_of(room)));
        let ids = (0..land.rooms.len()).map(|room| id(room).expect("too many rooms"));
        let ids: Vec<_> = ids.collect();
        let mut ours = Ours {
            land,
            world,
            rooms: ids,
            characters: Vec::new(),
            items: Vec::new(),
        };
        for (n, (id, is)) in ours.rooms.iter().zip(&land.rooms).enumerate() {
            let room = ours.world.room_mut(*id).unwrap();
            room.zone = ZoneNumber(is.zone(n) as u16);
            room.flags = RoomFlags(is.flags);
            room.name = is.name.clone();
            room.description = is.description.clone().into();
            room.sector = Coded::from_number(is.sector as i8);
            room.extras = is.extras.clone();
            for (direction, exit) in &is.exits {
                room.exits[*direction] = Some(template::Exit {
                    description: exit.description.clone().into(),
                    keyword: exit.keyword.clone().into(),
                    flags: DoorFlags(exit.flags as i16),
                    key: ItemNumber::NONE,
                    to: RoomNumber(exit.to),
                });
            }
        }
        for (n, is) in land.characters.iter().enumerate() {
            let id = ours.enter_character(n, is);
            ours.characters.push(id);
        }
        for (n, is) in land.characters.iter().enumerate() {
            if let Some(mount) = is.mount {
                let [rider, mount] = [n, mount].map(|n| ours.characters[n]);
                seat(&mut ours.world, rider, mount);
            }
            if let Some(opponent) = is.opponent {
                let [who, whom] = [n, opponent].map(|n| ours.characters[n]);
                ours.world.start_fight(who, whom).unwrap();
            }
            for (of, by, cost) in &is.paid {
                let form = Form::Unchanged;
                let effect = Effect {
                    lasts: Lasts::Mana { cost: *cost, form },
                    caster: Some(ours.characters[*by]),
                    ..lasting(*of)
                };
                let mut effects = ours.world.effects_mut(ours.characters[n]).unwrap();
                effects.begin(effect);
            }
        }
        for thing in &land.items {
            ours.enter_item(thing);
        }
        assert_eq!(ours.world.check(), Vec::<String>::new());
        ours
    }

    /// A player who left comes back as they were in the beginning.
    pub fn returns(&mut self, n: usize) {
        let land = self.land;
        self.characters[n] = self.enter_character(n, &land.characters[n]);
    }

    fn enter_character(&mut self, n: usize, is: &Character) -> CharacterId {
        let world = &mut self.world;
        let owner = is.like.unwrap_or(n);
        let kind = self.land.characters[owner].number_of_kind(owner);
        let mut id = world.new_monster(kind, NOW, &mut Beat(is.beat)).unwrap();
        if !is.is_monster() {
            let things = Things::Go;
            let (body, left) = world.extract_character(id, things).unwrap();
            let mut player = body.with(left.money);
            player.traits.flags = MonsterFlags(is.body.cast_unsigned());
            let own = Numbers {
                sex: is.sex as i8,
                ..*player.causes.own()
            };
            let own_flags = OwnFlags::OfRecord(Flags::default());
            player.causes = Causes::new(own, own_flags, Effects::default());
            if let Some(vitals) = &is.vitals {
                vitals.give(&mut player, is.position as i8, is.levels());
            }
            if let Some(own) = &is.own {
                own.give(&mut player);
                let (alive, position) = (is.hit_points().max(1), is.position as i8);
                let position = Coded::from_number(position);
                player.life = Life::new(alive, position, own.experience, is.levels());
            }
            if is.vitals.is_none() && is.own.is_none() {
                // Older than anybody in the game, as in the server.
                let own = Numbers {
                    born: 0,
                    most_hit_points: match is.hit_points {
                        Some(_) => is.most_hit_points as i32,
                        None => is.hit_points(),
                    },
                    ..*player.causes.own()
                };
                let own_flags = OwnFlags::OfRecord(Flags::default());
                player.causes = Causes::new(own, own_flags, Effects::default());
                let (alive, position) = (is.hit_points().max(1), is.position as i8);
                player.life = Life::new(alive, Coded::from_number(position), 0, is.levels());
            }
            if is.seems_of_guild != 0 {
                let own = Numbers {
                    guild: is.seems_of_guild,
                    ..*player.causes.own()
                };
                let own_flags = OwnFlags::OfRecord(Flags::default());
                player.causes = Causes::new(own, own_flags, Effects::default());
            }
            id = world.enter_player(login(is.words.as_bytes()), player, is.player());
        } else {
            if let Some(own) = is.shape_of.map(|own| self.characters[own]) {
                match is.body & ACT_POLYSELF {
                    0 => world.borrow(own, id).expect("both are free"),
                    _ => {
                        in_shape(world, own, id);
                        let waits = is.shape_of.and_then(|own| self.land.characters[own].room);
                        if let Some(room) = waits {
                            let _ = world.enter(own, self.rooms[room]).unwrap();
                        }
                    }
                }
            }
            assert!(world.name_monster(id, is.words.clone()));
            let of_a_god = (is.trust, is.groups, is.all_seeing);
            assert_eq!(of_a_god, (0, 0, false), "no monster is a god: {is:?}");
            let is_shape = is.body & ACT_POLYSELF != 0;
            let has_none = (is.classes, is.guild) == (0, 0);
            assert!(is_shape || has_none, "no monster has these: {is:?}");
            choose(world, id, PlayerFlags(is.flags.cast_unsigned()));
            if is.hit_points.is_some() && is.vitals.is_none() && is.own.is_none() {
                let has = world.numbers_of(id).unwrap().most_hit_points;
                let by = is.most_hit_points - i64::from(has);
                world.effects_mut(id).unwrap().begin(changes(APPLY_HIT, by));
            }
            if let Some(intelligence) = is.intelligence {
                let has = world.numbers_of(id).unwrap().intelligence;
                let by = i64::from(intelligence) - i64::from(has);
                world.effects_mut(id).unwrap().begin(changes(APPLY_INT, by));
            }
            if is.body & ACT_POLYSELF == 0 && is.search > 0 {
                world.teach(id, Search, Known(is.search));
            }
            if let Some(vitals) = &is.vitals {
                vitals.give_monster(world, id);
            }
            if let Some(own) = &is.own {
                let theirs = Own::of_a_monster(world, id);
                assert_eq!(Some(own), theirs.as_ref(), "see Land::ask_monsters");
            }
        }
        world.lets_see(id, is.sees as i32);
        world.hides_below(id, is.invisible as i8);
        let about = world.about_mut(id).unwrap();
        about.short_description = is.name.clone();
        about.long_description = is.described_by(&is.long).cloned();
        about.description = is.described_by(&is.description).cloned();
        about.sounds = is.sounds.clone().map(|[in_the_room, next_door]| Sounds {
            in_the_room,
            next_door,
        });
        set_flags(world, id, AffectFlags::default());
        if let Some(room) = is.room {
            // Nobody has a flag yet, so nothing comes of it.
            let _ = world.enter(id, self.rooms[room]).unwrap();
        }
        set_flags(world, id, AffectFlags(is.affected.cast_unsigned()));
        let mut effects = world.effects_mut(id).unwrap();
        effects.set(unbound(Flags::more(MoreAffectFlags(
            is.more.cast_unsigned(),
        ))));
        for of in &is.under {
            let mut effect = lasting(*of);
            if *of == game::skills::Skill::Form.number() as i16 {
                let form = Form::Hands(is.hands());
                effect.lasts = Lasts::Mana { cost: 1, form };
            }
            effects.begin(effect);
        }
        let wounds = 1 - is.hit_points();
        if wounds > 0 {
            // Nobody comes like that, and here nobody buries them.
            let _ = world.hurt(id, wounds);
        }
        let life = world.character(id).unwrap().life();
        assert_eq!(life.hit_points(), is.hit_points(), "{is:?}");
        // With their vitals, whoever is wounded like that lies there as it makes them.
        let lies = is.vitals.is_some() && wounds > 0;
        let position = i64::from(life.position().number());
        assert!(lies || position == is.position, "{is:?}");
        id
    }

    fn enter_item(&mut self, thing: &Thing) {
        let mut item = if let Some(number) = thing.board {
            // The driver gives the item a real entry and all its own fields.
            let table = self.world.item_kinds();
            let kind = table.find(ItemNumber(number)).expect("an is_board entry");
            let mut item = game::world::making::exact_item(kind, &mut Beat(0));
            *item = Default::default();
            item
        } else {
            blank(match (thing.of, thing.of_a_kind) {
                (Some(number), _) => ItemNumber(number),
                (None, true) => ItemNumber(1),
                (None, false) => ItemNumber::NONE,
            })
        };
        item.name = thing.words.clone();
        item.short_description = thing.name.clone();
        item.description = Some(thing.description.clone());
        item.action_description = thing.action.clone();
        item.extras = thing.extras.clone();
        item.kind = Coded::from_number(thing.kind as i8);
        (item.level, item.values) = (thing.level, thing.values);
        item.weight = match thing.empty {
            Some(weight) => Weight::Empty(weight.into()),
            None => Weight::Always(thing.weight),
        };
        item.cost = thing.cost;
        if thing.can_be_taken {
            item.wear = WearFlags::TAKE;
        }
        item.rent = thing.rent.into();
        item.flags = ItemFlags(thing.flags.cast_unsigned());
        if thing.invisible {
            item.flags = item.flags.with(ItemFlags::INVISIBLE);
        }
        item.remains = thing.remains.as_ref().map(|name| Remains {
            name: Some(name.clone()),
            kind: None,
            level: 1,
        });
        give(&mut item, &thing.effects);
        let place = self.place(thing.place);
        let id = self.world.add_item(item, place);
        self.items.push(id.unwrap());
    }

    pub fn place(&self, place: Place) -> live::Place {
        match place {
            Place::Room(room) => live::Place::Room(self.rooms[room]),
            Place::Carried(who) => live::Place::Carried(self.characters[who]),
            Place::Worn(who, slot) => {
                live::Place::Worn(self.characters[who], Slot::from_number(slot).unwrap())
            }
            Place::Inside(item) => live::Place::Inside(self.items[item]),
        }
    }

    /// Which of the land it is.
    pub fn number(&self, who: CharacterId) -> usize {
        self.characters.iter().position(|id| *id == who).unwrap()
    }

    /// What was asked of them.
    pub fn about(&self, who: CharacterId) -> &Character {
        &self.land.characters[self.number(who)]
    }

    /// The number of a room of the land.
    pub fn room_number(&self, room: RoomId) -> usize {
        self.rooms.iter().position(|id| *id == room).unwrap()
    }

    /// [`NEW`] for one that the scene does not have.
    pub fn item_number(&self, item: ItemId) -> usize {
        let number = self.items.iter().position(|id| *id == item);
        number.unwrap_or(NEW)
    }
}

impl View for Ours<'_> {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, room: RoomId) -> bool {
        let room = self.rooms.iter().position(|id| *id == room);
        room.is_some_and(|room| self.land.rooms[room].night)
    }
}
