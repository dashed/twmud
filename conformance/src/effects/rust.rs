//! The same character as in `drive/effects.c`, with `game::effects`, and the steps that both take.
//!
//! What a spell does when it is cast is not in `game::effects`: how long a stun or a charm lasts,
//! and what it costs, is taken from the C++ server. Nor is what a login makes of a save, except for
//! the effects.

use std::collections::BTreeSet;
use std::fmt;

use game::effects::change::{Change, Flags};
use game::effects::cuts::{Disguise, Dispelling};
use game::effects::lasting::{Effect, Form, Joining, Lasts};
use game::effects::numbers::{Numbers, skill};
use game::effects::{Besides, EffectId, Effects, saved};
use game::player::Adjustment;
use game::pulse::timers::Due;
use game::pulse::{Event, Heart, Phase};
use game::save::Effect as Saved;
use game::slot::Slot;
use game::world::code::Coded;
use game::world::flags::{AffectFlags, Immunities, MoreAffectFlags};
use game::world::live::due::Ended;
use game::world::live::player::Player;
use game::world::live::{
    Causes, Character, CharacterId, Charm, EffectsMut, Energy, Item, Lasting, Newcomer, OwnFlags,
    Place, Things, Timer, Unbound, World,
};
use game::world::number::{ItemNumber, RoomNumber};
use game::world::template::{self, Immunity};
use rules::abilities::CutAbilities;

use super::{Listed, State, numbers};
use crate::arrivals::login;
use crate::places::{Lowest, MONSTER, blank, definitions};
use crate::world::NOW;

/// What drive/effects.c calls them.
const NAME: &str = "Hero";

/// One in each of two zones, in the small world of [`definitions`].
const HERE: RoomNumber = RoomNumber(1);
const ELSEWHERE: RoomNumber = RoomNumber(1000);

/// The other one knows their spells, and is not much above this one, so that luck and the bonus say
/// whether somebody shakes off their charm.
const LEARNED: &str = "set learned 90\nset level 12";

/// Something that is put on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Worn {
    /// `ITEM_*` in structs.h.
    pub kind: i8,
    /// The first of its values. For armor, how good it is.
    pub value: i32,
    /// What it changes, and by how much.
    pub changes: Vec<(i8, i64)>,
}

/// An effect as somebody casts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cast {
    pub of: i16,
    pub left: i16,
    pub change: Change,
    /// What each hour costs the other one. 0 for one that lasts for its hours.
    pub mana: i32,
    pub bonus: i32,
    pub by_the_other: bool,
    /// One of the forms of a psionicist.
    pub form: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Start again, with a player of this race.
    Player(i16),
    /// Start again, with a monster whose record has these flags.
    Monster(Flags),
    /// Something else gives or takes `AFF_*` and `AFF2_*`: a skill, a program. Nothing gives
    /// `AFF_CHARM` alone. Whoever is charmed so, as an animal is, follows the other one from then
    /// on; and somebody is taken into the group of whom they follow, or into their own.
    On(u64, u64),
    Off(u64, u64),
    /// Of the other one.
    Mana(i16),
    /// The other one goes into another zone, or comes back.
    Away(bool),
    /// What is drawn from now on, from 0 to 99. The more, the better against spells, and the worse
    /// for shaking off a charm.
    Luck(u8),
    Wear(usize, Worn),
    Take(usize),
    Begin(Cast),
    Join(Joining, Cast),
    Stun(i16),
    Charm(i16),
    /// They follow the other one no more.
    Free,
    /// The one at this place of the list ends.
    End(usize),
    EndAllOf(i16),
    EndAll,
    Pulses(u32),
    /// They begin to fight the other one.
    Attack,
    Peace,
    Fog,
    /// By a caster of this level.
    Dispel(u8),
    /// Into another shape and back, with the same things on.
    Shape,
    Save,
    Login,
}

impl fmt::Display for Cast {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Change { on, by, flags } = self.change;
        write!(f, "{} {} {by} {on} {flags}", self.of, self.left)?;
        let (other, form) = (self.by_the_other as u8, self.form as u8);
        write!(f, " {} {} {other} {form}", self.mana, self.bonus)
    }
}

/// As the driver reads it. Some take more than one request.
impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Step::Player(race) => write!(f, "player {race}\n{LEARNED}"),
            Step::Monster(Flags {
                affected,
                more,
                immunity,
            }) => write!(
                f,
                "monster {} {} {} {} {}\n{LEARNED}",
                affected.0 as i64,
                more.0 as i64,
                immunity.resistant.0,
                immunity.immune.0,
                immunity.susceptible.0
            ),
            Step::On(first, second) => {
                let first = AffectFlags(*first);
                if first.has(AffectFlags::CHARM) {
                    writeln!(f, "tame")?;
                }
                let rest = first.without(AffectFlags::CHARM);
                write!(f, "set on {}\nset on2 {}", rest.0 as i64, *second as i64)
            }
            Step::Off(first, second) => {
                write!(f, "set off {}\nset off2 {}", *first as i64, *second as i64)
            }
            Step::Mana(mana) => write!(f, "set mana {mana}"),
            Step::Away(away) => write!(f, "set zone 1\nset far {}", *away as u8),
            Step::Luck(drawn) => write!(f, "set luck {drawn}"),
            Step::Wear(place, worn) => {
                write!(f, "wear {place} {} {} 1", worn.kind, worn.value)?;
                worn.changes
                    .iter()
                    .try_for_each(|(on, by)| write!(f, " {on} {by}"))
            }
            Step::Take(place) => write!(f, "take {place}"),
            Step::Begin(cast) => write!(f, "effect {cast}"),
            Step::Join(joining, cast) => {
                let (time, strength) = (joining.half_the_time, joining.half_the_strength);
                write!(f, "join {} {} {cast}", time as u8, strength as u8)
            }
            Step::Stun(of) => write!(f, "stun {of}"),
            Step::Charm(of) => write!(f, "charm {of}"),
            Step::Free => write!(f, "free"),
            Step::End(place) => write!(f, "end {place}"),
            Step::EndAllOf(of) => write!(f, "end_type {of}"),
            Step::EndAll => write!(f, "end_all"),
            Step::Pulses(count) => write!(f, "pulses {count}"),
            Step::Attack => write!(f, "attack"),
            Step::Peace => write!(f, "peace"),
            Step::Fog => write!(f, "fog"),
            Step::Dispel(level) => write!(f, "dispel {level}"),
            // Whoever takes a shape follows nobody any more.
            Step::Shape => write!(f, "free\nshape"),
            Step::Save => write!(f, "save"),
            Step::Login => write!(f, "login"),
        }
    }
}

/// Takes the timer of an effect out of a heart, so that it goes off now. None if there is none.
pub fn timer_of(
    who: CharacterId,
    effect: EffectId,
    heart: &mut Heart<Timer>,
    world: &mut World,
) -> Option<Lasting> {
    heart.hears(world);
    let timer = heart
        .timers()
        .waiting()
        .find_map(|(timer, what)| match what {
            Timer::Effect(one) if (one.who(), one.effect()) == (who, effect) => Some(timer),
            _ => None,
        });
    match heart.cancel(timer?) {
        Some(Timer::Effect(one)) => Some(one),
        _ => None,
    }
}

/// The character in a world of its own, with what `game::effects` does not know.
#[derive(Debug)]
pub struct Rust {
    world: World,
    who: CharacterId,
    /// The loop of the game, which stands before the timers of a pulse.
    heart: Heart<Timer>,
    /// The other one.
    other: CharacterId,
    is_monster: bool,
    luck: u8,
    fights: bool,
    throws: Throws,
    text: String,
    log: Vec<String>,
    decided: BTreeSet<&'static str>,
}

/// What luck alone did not decide, once or more: see [`Rust::decided`].
pub const DECIDE: [&str; 4] = [
    "a bonus decides",
    "an effect counts against dispel magic",
    "what was dispelled counts no more",
    "too susceptible to shake off a charm",
];

/// What the C++ server has for the throws of this character.
#[derive(Clone, Debug)]
pub struct Throws {
    /// The best one against paralysis, and against spells.
    saving: [i32; 2],
    /// How many of 100 draws free them of a charm: for each of [`CHARMS`] twice, the second time
    /// for somebody immune, and for each bonus.
    freeing: Vec<Vec<u8>>,
}

/// The spells and skills that charm. When one is over, the server asks how well the caster knows it.
pub const CHARMS: [i16; 3] = [7, 130, 140];

impl Throws {
    /// `lines` are what the driver says to `throws`.
    pub fn read(lines: &[String]) -> Throws {
        let saving = numbers(&lines[0]);
        let row = |line: &String| numbers(line).iter().map(|n| *n as u8).collect();
        Throws {
            saving: [saving[0] as i32, saving[4] as i32],
            freeing: lines[1..].iter().map(row).collect(),
        }
    }

    /// Those of somebody whom a spell always gets, and who shakes off every charm.
    pub fn of_no_use() -> Throws {
        Throws {
            saving: [20, 20],
            freeing: vec![vec![100; 100]; 2 * CHARMS.len()],
        }
    }
}

/// What decides a throw of theirs, as it is now.
struct Luck {
    own: Numbers,
    immunity: Immunity,
    luck: u8,
    throws: Throws,
}

impl Luck {
    /// Whether a saving throw against this kind of thing succeeds, with these changes:
    /// `ImpSaveSpell`.
    fn saves(&self, which: usize, bonus: i32, changes: &[Change]) -> bool {
        let seen = self.own.changed(changes).saving_throws[[0, 4][which]];
        let drawn = 1 + i32::from(self.luck) % 20;
        (i32::from(seen) - bonus + self.throws.saving[which]).max(1) < drawn
    }

    /// How often `NewSkillSave` draws for them against a charm: once, twice more for somebody immune,
    /// once more for whoever resists, and once less for the susceptible.
    fn draws(&self) -> i32 {
        let Immunity {
            resistant,
            immune,
            susceptible,
        } = self.immunity;
        let [resists, is_immune, is_open] =
            [resistant, immune, susceptible].map(|to| to.has(Immunities::CHARM));
        1 + if is_immune { 2 } else { i32::from(resists) } - i32::from(is_open)
    }

    /// Whether a draw frees them of a charm.
    fn draw_frees(&self, of: i16, bonus: i32) -> bool {
        let place = CHARMS.iter().position(|charm| *charm == of);
        let place = place.expect("nothing else charms in these tests");
        let is_immune = self.immunity.immune.has(Immunities::CHARM);
        let row = &self.throws.freeing[2 * place + usize::from(is_immune)];
        self.luck < row[usize::try_from(bonus).expect("only more")]
    }
}

/// Who is not in the game, with what is in their save.
#[derive(Debug)]
pub struct Left {
    who: Newcomer,
    worn: [Option<Item>; 19],
    own: Numbers,
    own_flags: OwnFlags,
    pub effects: Vec<Saved>,
}

/// The small world of these tests, with nobody in it.
pub fn world() -> World {
    World::new(definitions().clone())
}

/// Somebody to come into it.
pub fn somebody(world: &mut World) -> Newcomer {
    let body = world
        .new_monster(MONSTER, NOW, &mut Lowest)
        .expect("a kind");
    let gone = world.extract_character(body, Things::Go);
    let (body, left) = gone.expect("they have just come");
    body.with(left.money)
}

impl Rust {
    /// The `numbers` are those of a character without anything, as the C++ server begins with.
    pub fn new(numbers: Numbers, throws: Throws) -> Rust {
        let mut world = world();
        let new = Newcomer {
            causes: Causes::new(numbers, OwnFlags::OfRace, Effects::default()),
            energy: Energy::new(200, 100),
            ..somebody(&mut world)
        };
        let mut enter = |name, new| world.enter_player(login(name), new, Player::default());
        let (who, other) = (enter(NAME, new.clone()), enter("Melkorin", new));
        let mut new = Rust {
            world,
            who,
            heart: Heart::start(NOW),
            other,
            is_monster: false,
            luck: 0,
            fights: false,
            throws,
            text: String::new(),
            log: Vec::new(),
            decided: BTreeSet::new(),
        };
        new.goes_to(who, HERE);
        new.goes_to(other, HERE);
        new.until_timers();
        new
    }

    /// They are somebody else now, who has these flags and nothing else.
    fn begin_as(&mut self, race: i16, own_flags: OwnFlags) {
        assert_eq!(self.effects().list().len(), 0);
        self.is_monster = own_flags != OwnFlags::OfRace;
        let mut left = self.leave();
        left.who.traits.race = race;
        left.own_flags = own_flags;
        self.enter(left, 0);
    }

    /// They take the shape of a monster and come back at once, and put on again what they wore.
    fn is_another_for_a_while(&mut self) {
        let new = self.world.new_monster(MONSTER, NOW, &mut Lowest);
        let shape = new.expect("a kind");
        let room = self.world.room_of(self.who).expect("they are somewhere");
        // What is read is not of here.
        let _ = self.world.enter(shape, room).expect("both are there");
        self.world.stop_following(self.who);
        let worn = Slot::ALL.map(|slot| self.world.worn(self.who, slot));
        let into = self.world.take_shape(self.who, shape, NOW);
        let _ = into.expect("both are free");
        let back = self.world.come_back(shape, NOW).expect("they are in it");
        let _ = back.from.expect("the shape has gone");
        for (slot, item) in Slot::ALL.into_iter().zip(worn) {
            if let Some(item) = item {
                let put = self.world.put(item, Place::Worn(self.who, slot));
                put.expect("it is free");
            }
        }
        assert_eq!(self.world.check(), Vec::<String>::new());
    }

    /// They leave the game, and this is saved.
    pub fn leave(&mut self) -> Left {
        let worn = Slot::ALL.map(|slot| {
            let item = self.world.worn(self.who, slot)?;
            self.world.remove_item(item)
        });
        let things = Things::Go;
        let gone = self.world.extract_unsaved(self.who, things);
        let (who, left) = gone.expect("they are there");
        let causes = who.causes();
        Left {
            worn,
            own: *causes.own(),
            own_flags: match self.is_monster {
                true => OwnFlags::OfRecord(who.own_flags()),
                false => OwnFlags::OfRace,
            },
            effects: saved::in_save(causes.effects()),
            who: who.with(left.money),
        }
    }

    /// The same one as a new character, after so many seconds: a login, or the 1 of the menu.
    pub fn enter(&mut self, left: Left, away: i64) {
        let (mut effects, lost) = saved::of_save(&left.effects);
        for effect in lost {
            for line in Adjustment::Effect(effect).lines(NAME.as_bytes()) {
                self.log
                    .push(String::from_utf8(line).expect("ASCII effect notice"));
            }
        }
        effects.was_away(away);
        let new = Newcomer {
            causes: Causes::new(left.own, left.own_flags, effects),
            ..left.who
        };
        // A monster comes from its record only, which has not these numbers. The abilities of a god
        // are cut in the same way.
        let mut player = Player::default();
        player.rank.trust = self.is_monster.into();
        self.who = self.world.enter_player(login(NAME), new, player);
        for (slot, item) in Slot::ALL.into_iter().zip(left.worn) {
            if let Some(item) = item {
                let place = Place::Worn(self.who, slot);
                let item = self.world.add_item(item, place);
                item.expect("it is free");
            }
        }
        self.goes_to(self.who, HERE);
        self.heart.hears(&mut self.world);
    }

    pub fn who(&self) -> CharacterId {
        self.who
    }

    /// The timer of an effect goes off, whether there still is one or not.
    pub fn late(&mut self, who: CharacterId, id: EffectId) {
        if let Some(timer) = timer_of(who, id, &mut self.heart, &mut self.world) {
            self.world.effect_is_due(timer, true);
            self.heart.hears(&mut self.world);
        }
    }

    fn goes_to(&mut self, who: CharacterId, room: RoomNumber) {
        let room = self.world.find_room(room).expect("one of the two rooms");
        // What is read then is compared with telling.rs.
        let _ = self.world.enter(who, room).expect("both are there");
    }

    /// Whether the other one is in the zone of this one.
    fn is_near(&self) -> bool {
        self.world.room_of(self.who) == self.world.room_of(self.other)
    }

    pub fn effects_mut(&mut self) -> EffectsMut<'_> {
        self.world.effects_mut(self.who).expect("they are there")
    }

    /// Everything that changes something now.
    pub fn changes(&self) -> Vec<Change> {
        let worn = self.world.worn_changes(self.who);
        self.effects().changes(&worn)
    }

    pub fn flags(&self) -> Flags {
        self.world.flags_of(self.who).expect("they are there")
    }

    /// The flags that a skill or a program has set.
    pub fn by_hand(&self) -> Flags {
        let mut effects = self.effects().clone();
        effects.end_all();
        effects.flags(Besides {
            own: Flags::default(),
            worn: &[],
        })
    }

    pub fn effects(&self) -> &Effects {
        self.character().causes().effects()
    }

    fn character(&self) -> &Character {
        self.world.character(self.who).expect("they are there")
    }

    pub fn is_worn(&self, place: usize) -> bool {
        self.world.worn(self.who, slot(place)).is_some()
    }

    /// The flags that something gives which goes away at some time, or that are their own.
    pub fn given(&self) -> Flags {
        let own = self.character().own_flags();
        own.with_all(&self.changes())
    }

    /// Which of [`DECIDE`] a saving throw has hung on so far. A test in which none ever does would
    /// not notice that one is forgotten.
    pub fn decided(&self) -> &BTreeSet<&'static str> {
        &self.decided
    }

    fn says(&mut self, line: &str) {
        self.text.push_str(line);
        self.text.push_str("\n\r");
    }

    fn begin(&mut self, effect: Effect) {
        self.effects_mut().begin_raw_for_conformance(effect);
    }

    /// They follow the other one and obey them.
    fn charm(&mut self, charm: Charm) {
        let charmed = self.world.charm(self.who, self.other, charm);
        charmed.expect("the other one follows nobody");
    }

    fn effect(&self, cast: Cast) -> Effect {
        Effect {
            of: cast.of,
            left: cast.left,
            change: cast.change,
            lasts: match (cast.mana, cast.form) {
                (0, _) => Lasts::Hours,
                (cost, form) => Lasts::Mana {
                    cost,
                    form: if form { Form::Body } else { Form::Unchanged },
                },
            },
            bonus: cast.bonus,
            caster: cast.by_the_other.then_some(self.other),
        }
    }

    /// Ends those, and each only once.
    fn end(&mut self, ends: impl Fn(EffectId, &Effect) -> bool) {
        let ids = self.effects().list().iter();
        let ids = ids.filter(|(id, effect)| ends(*id, effect));
        let ids: Vec<_> = ids.map(|(id, _)| *id).collect();
        let mut effects = self.effects_mut();
        for id in ids {
            assert!(effects.end(id));
            assert!(!effects.end(id), "it cannot end twice");
        }
    }

    fn luck(&self) -> Luck {
        Luck {
            own: *self.character().causes().own(),
            immunity: self.flags().immunity,
            luck: self.luck,
            throws: self.throws.clone(),
        }
    }

    fn goes_off(&mut self, timer: Lasting) {
        let (luck, changes) = (self.luck(), self.changes());
        let mut decided = None;
        let asked = self.world.luck_decides(&timer);
        let saves = asked.is_some_and(|(effect, _)| {
            let saves = |bonus| match effect.lasts {
                Lasts::Rounds => luck.saves(0, bonus, &changes),
                Lasts::Hours | Lasts::Mana { .. } => luck.draw_frees(effect.of, bonus),
            };
            let is_asked = effect.lasts == Lasts::Rounds || luck.draws() > 0;
            decided = match (is_asked, saves(effect.bonus), saves(0)) {
                (true, with, without) if with != without => Some(DECIDE[0]),
                (false, true, _) => Some(DECIDE[3]),
                _ => None,
            };
            is_asked && saves(effect.bonus)
        });
        self.decided.extend(decided);
        let Some(ended) = self.world.effect_is_due(timer, saves) else {
            return;
        };
        let Ended {
            effect,
            first,
            text,
            ..
        } = ended;
        self.text.push_str(first.unwrap_or_default());
        match text {
            Some(Ok(text)) => self.says(text),
            Some(Err(no_text)) => self.log.push(no_text.to_string()),
            None => {}
        }
        if effect.lasts == Lasts::Rounds && self.fights {
            self.fight();
        }
    }

    /// They begin to fight the other one, or fight on.
    fn fight(&mut self) {
        for disguise in Disguise::ALL {
            if self.effects_mut().throw_off(disguise) {
                self.text.push_str(disguise.texts().0);
            }
        }
        if !self.fights {
            self.fights = true;
            self.effects_mut().wake_up();
        }
    }

    fn pulse(&mut self) {
        while let Some(event) = self.heart.next(&mut self.world) {
            match event {
                Event::Timer {
                    what: Timer::Effect(timer),
                    ..
                } => self.goes_off(timer),
                Event::Timer { what, .. } => unreachable!("nothing else begins here: {what:?}"),
                Event::Phase(_) => {}
            }
        }
        self.until_timers();
    }

    /// A pulse begins, up to what comes just before the timers.
    fn until_timers(&mut self) {
        self.heart.begin(NOW);
        let last = Some(Event::Phase(Phase::MonstersRecover));
        while self.heart.next(&mut self.world) != last {}
    }

    /// Does it. `theirs` is what the C++ server has afterwards: only how long a new stun or charm
    /// lasts, and what it costs, is taken from there. Then each effect has one timer.
    pub fn take(&mut self, step: &Step, theirs: &State) {
        self.does(step, theirs);
        assert_eq!(self.heart.check(&mut self.world), Vec::<String>::new());
    }

    fn does(&mut self, step: &Step, theirs: &State) {
        self.text.clear();
        self.log.clear();
        match step {
            Step::Player(race) => self.begin_as(*race, OwnFlags::OfRace),
            Step::Monster(own) => self.begin_as(0, OwnFlags::OfRecord(*own)),
            Step::On(first, second) => {
                let flags = Flags::affected(AffectFlags(*first))
                    .with(Flags::more(MoreAffectFlags(*second)));
                let (flags, bonds) = Unbound::split(flags);
                if bonds.has(AffectFlags::CHARM) {
                    self.charm(Charm::ForGood);
                }
                if bonds.has(AffectFlags::GROUP) {
                    let leader = self.world.leader(self.who).unwrap_or(self.who);
                    let taken = self.world.take_in(leader, self.who);
                    taken.expect("they follow nobody, or the other one, who leads");
                }
                self.effects_mut().set(flags);
            }
            Step::Off(first, second) => {
                let flags = Flags::affected(AffectFlags(*first))
                    .with(Flags::more(MoreAffectFlags(*second)));
                self.effects_mut().clear(flags);
            }
            Step::Mana(mana) => {
                let cost = self.mana_of_the_other() - *mana;
                self.world.pay_mana(self.other, cost.into());
            }
            Step::Away(away) => self.goes_to(self.other, if *away { ELSEWHERE } else { HERE }),
            Step::Luck(drawn) => self.luck = *drawn,
            Step::Wear(place, new) => {
                let mut item = blank(ItemNumber(0));
                item.kind = Coded::from_number(new.kind);
                item.values[0] = new.value;
                for (effect, (on, by)) in item.effects.iter_mut().zip(&new.changes) {
                    *effect = template::Effect {
                        on: i16::from(*on),
                        by: *by,
                    };
                }
                let place = Place::Worn(self.who, slot(*place));
                let item = self.world.add_item(item, place);
                item.expect("nothing is worn there");
            }
            Step::Take(place) => {
                let item = self.world.worn(self.who, slot(*place));
                let item = item.expect("something is worn there");
                self.world.remove_item(item);
            }
            Step::Begin(cast) => self.begin(self.effect(*cast)),
            Step::Join(joining, cast) => {
                let effect = self.effect(*cast);
                self.effects_mut()
                    .join_raw_for_conformance(effect, *joining);
            }
            Step::Stun(of) => {
                if self.flags().affected.has(AffectFlags::PARALYSIS) {
                    self.effects_mut().slap();
                } else {
                    self.begin(Effect {
                        of: *of,
                        left: theirs.effects[0].hours,
                        change: Change {
                            flags: AffectFlags::PARALYSIS.0 as i64,
                            ..Change::default()
                        },
                        lasts: Lasts::Rounds,
                        bonus: 4,
                        caster: Some(self.other),
                    });
                }
            }
            Step::Charm(of) => {
                let new = &theirs.effects[0];
                self.charm(Charm::While(Effect {
                    of: *of,
                    left: new.hours,
                    change: Change {
                        flags: AffectFlags::CHARM.0 as i64,
                        ..Change::default()
                    },
                    lasts: Lasts::Mana {
                        cost: new.mana,
                        form: Form::Unchanged,
                    },
                    bonus: 0,
                    caster: Some(self.other),
                }));
            }
            Step::Free => {
                self.world.stop_following(self.who);
            }
            Step::End(place) => {
                let (id, _) = self.effects().list()[*place];
                self.end(|other, _| other == id);
            }
            Step::EndAllOf(of) => {
                let mut ours = self.effects().clone();
                ours.end_all_of(*of);
                self.end(|_, effect| effect.of == *of);
                // As text, which has all that is in them. They cannot be compared.
                assert_eq!(format!("{ours:?}"), format!("{:?}", self.effects()));
            }
            Step::EndAll => {
                self.end(|_, _| true);
                self.effects_mut().end_all();
            }
            Step::Pulses(count) => (0..*count).for_each(|_| self.pulse()),
            Step::Attack => {
                self.fight();
                if self.flags().affected.has(AffectFlags::INVISIBLE) {
                    self.effects_mut().appear();
                }
            }
            Step::Peace => {
                self.fights = false;
                if self.effects_mut().calm_down() {
                    self.says("You come to your senses.");
                }
            }
            // It fills the room of the one who casts it.
            Step::Fog if !self.is_near() => {}
            Step::Fog => {
                if self.effects_mut().reveal() {
                    self.says("You are revealed!");
                }
            }
            Step::Dispel(level) => {
                // Their level is 10, and `dispellSpellMod` is -2. What has ended on the way counts no
                // more for the next throw.
                let (luck, before) = (self.luck(), self.changes());
                let effects = self.effects().clone();
                let worn = self.world.worn_changes(self.who);
                let saves = |with: &[Change]| *level < 10 && luck.saves(1, -2, with);
                let mut provokes = false;
                let mut dispelling = Dispelling::new(&effects);
                while let Some(one) = self.effects_mut().next_dispelled(&mut dispelling) {
                    provokes |= one.provokes();
                    let saved = saves(&self.effects().changes(&worn));
                    self.decided
                        .extend((saved != saves(&worn)).then_some(DECIDE[1]));
                    let with_all = saves(&before);
                    self.decided
                        .extend((saved != with_all).then_some(DECIDE[2]));
                    let Some(fades) = one.fades().filter(|_| !saved) else {
                        continue;
                    };
                    self.says(fades.own.unwrap());
                    self.effects_mut().dispel(one);
                }
                if provokes && self.is_monster && !self.fights {
                    self.fight();
                }
            }
            Step::Shape => self.is_another_for_a_while(),
            Step::Save => {
                self.effects_mut().saved();
            }
            Step::Login => {
                let mut left = self.leave();
                // What `reset_char` sets, for a dexterity of 10.
                left.own = Numbers {
                    armor: 200,
                    hit_bonus: 0,
                    damage_bonus: 0,
                    saving_throws: [0; 5],
                    dice: 1,
                    sides: 2,
                    ..left.own
                };
                self.enter(left, 0);
                self.fights = false;
            }
        }
    }

    /// The same as [`State`] has of the C++ server, but for the numbers and flags, which are
    /// [`Rust::numbers`] and [`Rust::flags`].
    pub fn listing(&self) -> (&str, i64, Vec<Listed>) {
        let effects = self
            .effects()
            .list()
            .iter()
            .map(|(id, e)| self.listed(*id, e));
        let mana = self.mana_of_the_other();
        (&self.text, mana.into(), effects.collect())
    }

    /// What the last step gave the log.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    fn mana_of_the_other(&self) -> i16 {
        let other = self.world.character(self.other).expect("they stay");
        other.energy().mana()
    }

    /// What is seen, and of each skill what is not 0.
    pub fn numbers(&self) -> (Numbers, Vec<(usize, u8)>) {
        let changes = self.changes();
        let skills = (0..490)
            .map(|number| (number, skill(number, 0, &changes)))
            .filter(|(_, learned)| *learned != 0);
        let skills = skills.collect();
        (
            self.world.numbers_of(self.who).expect("they are there"),
            skills,
        )
    }

    /// As they count.
    pub fn abilities(&self) -> CutAbilities {
        self.world.abilities_of(self.who).expect("they are there")
    }

    fn listed(&self, id: EffectId, effect: &Effect) -> Listed {
        let mut timers = self.heart.timers().waiting();
        let timer = timers.find(|(_, what)| {
            matches!(what, Timer::Effect(one) if (one.who(), one.effect()) == (self.who, id))
        });
        let Some(Due::Pulse(due)) = timer.map(|(timer, _)| timer.due()) else {
            panic!("each has a timer")
        };
        let (mana, form) = match effect.lasts {
            Lasts::Mana { cost, form } => (cost, form != Form::Unchanged),
            Lasts::Hours | Lasts::Rounds => (0, false),
        };
        Listed {
            of: effect.of,
            hours: effect.left,
            by: effect.change.by,
            on: effect.change.on,
            flags: effect.change.flags,
            mana,
            bonus: effect.bonus,
            caster: effect.caster.is_some(),
            until_ended: form,
            due: (due.0 - self.heart.tick().0) as u32,
        }
    }
}

fn slot(place: usize) -> Slot {
    Slot::from_number(place).expect("a place on the body")
}

/// An effect of five hours, which nobody pays for.
pub fn lasting(of: i16, change: Change) -> Effect {
    Effect {
        of,
        left: 5,
        change,
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    }
}
