//! What starts a program of the newer language: the triggers in `mobprog2.c`.
//!
//! Whatever a program does can make somebody leave, also those whom the trigger is about. So
//! each of them is looked at again before the next program, and when one is gone the others do
//! not run: nobody greets somebody who has left.

use std::collections::BTreeMap;

use crate::commands::{Argument, MOST_WORDS, starts_at};

use super::old::{self, OldPrograms, OldTrees};
use super::run::{Given, Parents, call, is_somewhere};
use super::running::Running;
use super::script::{Function, Literal, Parameter, Script};
use super::text::{find, is_named};
use super::value::{Kind, Value};
use super::world::{
    Being, CharacterNumber, Entry, From, ItemNumber, ItemText, Owner, PLACES_TO_WEAR, ValueIn,
    World,
};
use super::wrong::{Problem, Wrong};
use crate::world::number::{self as world, MonsterNumber, RoomNumber, ZoneNumber};
use crate::world::template;

/// How many rounds there are from one turn of a room or an item to the next, unless its program
/// says it.
const USUAL_PERIOD: i64 = 3;

macro_rules! triggers {
    ($($trigger:ident $name:literal,)*) => {
        /// What starts a function.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Trigger { $($trigger),* }

        impl Trigger {
            pub const ALL: &[Trigger] = &[$(Trigger::$trigger),*];

            /// The name of its functions.
            pub fn name(self) -> &'static str {
                match self { $(Trigger::$trigger => $name),* }
            }
        }
    };
}
triggers! {
    Rand "rand_prog",
    AllGreet "all_greet_prog",
    Greet "greet_prog",
    Give "give_prog",
    Weather "weather_prog",
    Speech "speech_prog",
    Death "death_prog",
    Fight "fight_prog",
    Entry "entry_prog",
    Kill "kill_prog",
    Command "command_prog",
    Wear "wear_prog",
    Remove "remove_prog",
    Get "get_prog",
    Drop "drop_prog",
    Arena "arena_prog",
    Track "track_prog",
}

impl Trigger {
    /// Capital letters make no difference.
    pub fn named(name: &[u8]) -> Option<Trigger> {
        let mut all = Trigger::ALL.iter();
        let same = |trigger: &&Trigger| trigger.name().as_bytes().eq_ignore_ascii_case(name);
        all.find(same).copied()
    }

    /// Whether the name is only for functions that the trigger starts. A script can have more
    /// than one with such a name, and no line begins with it. The server's list of these names
    /// lacks `track_prog`.
    pub fn is_reserved(self) -> bool {
        self != Trigger::Track
    }

    pub(super) fn reserved(name: &[u8]) -> Option<Trigger> {
        Trigger::named(name).filter(|trigger| trigger.is_reserved())
    }
}

/// All programs of the game.
#[derive(Debug, Default)]
pub struct Programs {
    old: OldTrees,
    running: Running,
    pub monsters: BTreeMap<MonsterNumber, Script>,
    pub items: BTreeMap<world::ItemNumber, Script>,
    pub rooms: BTreeMap<RoomNumber, Script>,
    pub zones: BTreeMap<ZoneNumber, Script>,
}

/// What is wrong in the files, in either language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub old: Vec<old::Problem>,
    pub new: Vec<Problem>,
}

impl Programs {
    /// Reads all programs. What is wrong with one is no reason to leave it out: it does what it
    /// did in the C++ server.
    pub fn read(texts: &template::Programs) -> (Programs, Problems) {
        let mut problems = Problems::default();
        let old = old::read_all(&texts.old, &mut problems.old);
        let new = &mut problems.new;
        let programs = Programs {
            running: Running::default(),
            old,
            monsters: read_all(&texts.monsters, new),
            items: read_all(&texts.items, new),
            rooms: read_all(&texts.rooms, new),
            zones: read_all(&texts.zones, new),
        };
        (programs, problems)
    }

    /// Those in the older language.
    pub fn old(&self) -> OldPrograms<'_> {
        OldPrograms {
            all: &self.old,
            running: &self.running,
        }
    }

    /// Every script, with a word for what it belongs to and the number of that.
    pub fn scripts(&self) -> impl Iterator<Item = (&'static str, i64, &Script)> {
        let monsters = self
            .monsters
            .iter()
            .map(|(n, script)| ("monster", n.0.into(), script));
        let items = self
            .items
            .iter()
            .map(|(n, script)| ("item", n.0.into(), script));
        let rooms = self.rooms.iter().map(|(n, script)| ("room", n.0, script));
        let zones = self
            .zones
            .iter()
            .map(|(n, script)| ("zone", n.0.into(), script));
        monsters.chain(items).chain(rooms).chain(zones)
    }
}

fn read_all<N: Copy + Ord>(
    texts: &BTreeMap<N, template::Script>,
    problems: &mut Vec<Problem>,
) -> BTreeMap<N, Script> {
    let read = |(number, text): (&N, &template::Script)| {
        let (script, wrong) = Script::read(text);
        problems.extend(wrong);
        (*number, script)
    };
    texts.iter().map(read).collect()
}

/// The functions of a script that a trigger starts, with their places.
fn started_by<'a>(
    script: Option<&'a Script>,
    triggers: &'static [Trigger],
) -> impl Iterator<Item = (usize, &'a Function)> {
    let functions = script.map_or(&[][..], Script::functions).iter();
    let functions = functions.enumerate();
    functions.filter(|(_, f)| f.trigger.is_some_and(|trigger| triggers.contains(&trigger)))
}

fn literal(parameters: &[Parameter], place: usize) -> &Literal {
    parameters
        .get(place)
        .map_or(&Literal::Nothing, |parameter| &parameter.value)
}

fn kind_of(literal: &Literal) -> Kind {
    match literal {
        Literal::Nothing => Kind::None,
        Literal::Number(_) => Kind::Number,
        Literal::Text(_) => Kind::Text,
    }
}

/// What is wrong with the arguments of a function that a trigger starts, if anything is.
pub(super) fn wrong_head(trigger: Trigger, parameters: &[Parameter]) -> Option<Wrong> {
    let text = |place| match literal(parameters, place) {
        Literal::Text(text) => Some(text.bytes()),
        _ => None,
    };
    let words = |first: usize, count: i64| {
        let count = usize::try_from(count).unwrap_or(0);
        (first..first.saturating_add(count)).all(|place| text(place).is_some())
    };
    let fits = match trigger {
        Trigger::Death if parameters.first().is_some_and(|first| !first.fixed) => true,
        Trigger::Arena | Trigger::Track => true,
        Trigger::Weather => match literal(parameters, 0) {
            Literal::Number(_) => true,
            Literal::Text(text) => hour_named(text.bytes()).is_some(),
            Literal::Nothing => false,
        },
        Trigger::Speech | Trigger::Command | Trigger::Give => match literal(parameters, 0) {
            Literal::Number(count) => words(1, *count),
            Literal::Text(all) if is(all.bytes(), "all") && trigger != Trigger::Give => {
                matches!(literal(parameters, 1), Literal::Number(count) if words(2, *count))
            }
            Literal::Text(_) => parameters[0].fixed,
            Literal::Nothing => false,
        },
        _ => matches!(literal(parameters, 0), Literal::Number(_)),
    };
    (!fits).then_some(Wrong::Head)
}

fn is(text: &[u8], word: &str) -> bool {
    text.eq_ignore_ascii_case(word.as_bytes())
}

/// The hour that a word means for the weather, or 0 for all of them.
fn hour_named(word: &[u8]) -> Option<i64> {
    let hours = [
        ("all", 0),
        ("morning", 8),
        ("noon", 12),
        ("night", 20),
        ("midnight", 24),
    ];
    let found = hours.iter().find(|(name, _)| is(word, name));
    found.map(|(_, hour)| *hour)
}

/// A trigger at work: whose programs it starts, and what they get.
struct Start<'a, W: World + ?Sized> {
    world: &'a mut W,
    running: &'a Running,
    script: &'a Script,
    parents: Parents<W>,
}

impl<W: World + ?Sized> Start<'_, W> {
    fn complain(&mut self, function: &Function, wrong: Wrong) {
        let from = From {
            owner: self.parents.owner,
            actor: None,
            function: Some(function),
            line: function.line,
        };
        self.world.log(&from, Entry::Wrong(&wrong));
    }

    /// Whether the first argument, a number of percent, lets the program run this time.
    fn chance(&mut self, function: &Function) -> bool {
        match literal(&function.parameters, 0) {
            Literal::Number(percent) => self.falls(*percent),
            other => {
                self.complain(function, Wrong::HeadKind(0, kind_of(other)));
                false
            }
        }
    }

    fn falls(&mut self, percent: i64) -> bool {
        i64::from(self.world.number(0, 100)) <= percent
    }

    /// The words of a head from `first` on, with their places. What is no text is said and
    /// passed over.
    fn words<'f>(
        &mut self,
        function: &'f Function,
        first: usize,
        count: i64,
        mut wanted: impl FnMut(&[u8]) -> bool,
    ) -> Option<(usize, &'f [u8])> {
        let count = usize::try_from(count).unwrap_or(0);
        let end = first.saturating_add(count).min(MOST_WORDS);
        for place in first..end {
            match literal(&function.parameters, place) {
                Literal::Text(text) if wanted(text.bytes()) => {
                    return Some((place, text.bytes()));
                }
                Literal::Text(_) => {}
                other => self.complain(function, Wrong::HeadKind(place, kind_of(other))),
            }
        }
        None
    }

    /// Which word of the head somebody has said, if the program is for that. `any` hears
    /// everything, `all, 2` what has both words that follow, and `2` what has one of them.
    fn heard<'f>(&mut self, function: &'f Function, said: &[u8]) -> Option<&'f [u8]> {
        match literal(&function.parameters, 0) {
            Literal::Number(count) => {
                let word = self.words(function, 1, *count, |word| find(said, word, 0).is_some());
                word.map(|(_, word)| word)
            }
            Literal::Text(text) => {
                let text = text.bytes();
                if is(text, "any") {
                    return Some(text);
                }
                if !is(text, "all") {
                    return find(said, text, 0).map(|_| text);
                }
                match literal(&function.parameters, 1) {
                    Literal::Number(count) => {
                        let missing =
                            self.words(function, 2, *count, |word| find(said, word, 0).is_none());
                        missing.is_none().then_some(text)
                    }
                    other => {
                        self.complain(function, Wrong::HeadKind(1, kind_of(other)));
                        None
                    }
                }
            }
            Literal::Nothing => {
                self.complain(function, Wrong::HeadKind(0, Kind::None));
                None
            }
        }
    }

    /// Whether a program is for an item with these names.
    fn given(&mut self, function: &Function, item: W::Item) -> bool {
        let names = self.world.text_of_item(item, ItemText::Name).to_vec();
        match literal(&function.parameters, 0) {
            Literal::Number(count) => {
                let word = self.words(function, 1, *count, |word| is_named(word, &names));
                word.is_some()
            }
            Literal::Text(word) => is_named(word.bytes(), &names) || is(word.bytes(), "all"),
            Literal::Nothing => {
                self.complain(function, Wrong::HeadKind(0, Kind::None));
                false
            }
        }
    }

    fn run<const N: usize>(
        &mut self,
        place: usize,
        given: [(&'static str, ValueIn<W>); N],
    ) -> Option<ValueIn<W>> {
        let given = given.map(|(name, value)| Given {
            name: name.as_bytes(),
            value,
        });
        call(
            self.world,
            self.running,
            self.script,
            place,
            &given,
            self.parents,
        )
    }
}

/// A word and what follows it, as somebody has typed it.
#[derive(Clone, Copy, Debug)]
pub struct Line<'a> {
    pub word: &'a [u8],
    pub argument: &'a [u8],
}

fn somebody<W: World + ?Sized>(who: W::Character) -> ValueIn<W> {
    Value::Character(Some(who))
}

fn text<W: World + ?Sized>(text: &[u8]) -> ValueIn<W> {
    Value::text(text)
}

fn all_here<W: World + ?Sized>(world: &W, who: &[W::Character]) -> bool {
    who.iter().all(|who| world.has_character(*who))
}

/// One of these, each as likely as the others. The first one is drawn without a number.
fn anybody<W: World + ?Sized>(
    world: &mut W,
    people: impl IntoIterator<Item = W::Character>,
) -> Option<W::Character> {
    let mut chosen = None;
    for (count, who) in people.into_iter().enumerate() {
        if chosen.is_none() || world.number(0, count as i32) == 0 {
            chosen = Some(who);
        }
    }
    chosen
}

/// Everybody in the room of `who`, as it is now.
pub(super) fn people_around<W: World + ?Sized>(world: &W, who: W::Character) -> Vec<W::Character> {
    let room = world.room(world.place_of(who));
    room.map(|room| world.people_in(room)).unwrap_or_default()
}

/// Whether somebody of such a list still has a turn.
pub(super) fn is_still_at<W: World + ?Sized>(world: &W, who: W::Character, place: i64) -> bool {
    world.has_character(who) && world.place_of(who) == place
}

impl Programs {
    fn of_monster<W: World + ?Sized>(&self, world: &W, who: W::Character) -> Option<&Script> {
        let number = world.number_of(who, CharacterNumber::Number);
        self.monsters.get(&MonsterNumber(number as i32))
    }

    fn of_item<W: World + ?Sized>(&self, world: &W, item: W::Item) -> Option<&Script> {
        world.kind_of(item)?;
        let number = world.number_of_item(item, ItemNumber::Number);
        self.items.get(&world::ItemNumber(number as i32))
    }

    /// Runs those programs of a monster that `triggers` start and `wanted` lets through, as long
    /// as the monster and all of `others` are there.
    fn monster<W: World + ?Sized, const N: usize>(
        &self,
        world: &mut W,
        who: W::Character,
        others: &[W::Character],
        triggers: &'static [Trigger],
        mut wanted: impl FnMut(&mut Start<W>, &Function) -> Option<[(&'static str, ValueIn<W>); N]>,
    ) {
        let Some(script) = self.of_monster(world, who) else {
            return;
        };
        let parents = Parents {
            owner: Some(Owner::Character(who)),
            actor: Some(who),
        };
        let mut start = Start {
            world,
            running: &self.running,
            script,
            parents,
        };
        for (place, function) in started_by(Some(script), triggers) {
            if !start.world.has_character(who) || !all_here(start.world, others) {
                return;
            }
            if let Some(given) = wanted(&mut start, function) {
                start.run(place, given);
            }
        }
    }

    /// An hour of the day begins. The hours go from 1 to 24.
    pub fn weather<W: World + ?Sized>(&self, world: &mut W, who: W::Character, hour: i64) {
        self.monster(world, who, &[], &[Trigger::Weather], |_, function| {
            let wanted = match literal(&function.parameters, 0) {
                Literal::Number(number) => *number == hour,
                Literal::Text(word) => {
                    hour_named(word.bytes()).is_some_and(|named| named == 0 || named == hour)
                }
                Literal::Nothing => false,
            };
            wanted.then(|| [("$t", somebody::<W>(who))])
        });
    }

    /// Somebody comes into the room.
    pub fn greet<W: World + ?Sized>(&self, world: &mut W, who: W::Character) {
        const BOTH: &[Trigger] = &[Trigger::AllGreet, Trigger::Greet];
        let place = world.place_of(who);
        for monster in people_around(world, who) {
            if !world.has_character(who) {
                return;
            }
            let greets = is_still_at(world, monster, place)
                && monster != who
                && world.is(monster, Being::Monster)
                && world.is(monster, Being::Awake)
                && world.enemy_of(monster).is_none();
            if !greets {
                continue;
            }
            self.monster(world, monster, &[who], BOTH, |start, function| {
                let hidden =
                    function.trigger == Some(Trigger::Greet) && !start.world.can_see(monster, who);
                let runs = !hidden && start.chance(function);
                runs.then(|| [("$t", somebody::<W>(monster)), ("$n", somebody::<W>(who))])
            });
        }
    }

    /// The turn of a monster, every few seconds.
    pub fn random<W: World + ?Sized>(&self, world: &mut W, who: W::Character) {
        if !world.is(who, Being::Monster) {
            return;
        }
        self.monster(world, who, &[], &[Trigger::Rand], |start, function| {
            if !is_somewhere(start.world, who) || !start.chance(function) {
                return None;
            }
            let people = people_around(start.world, who).into_iter();
            let other = anybody(start.world, people.filter(|other| *other != who));
            Some([("$t", somebody::<W>(who)), ("$r", Value::Character(other))])
        });
    }

    /// Somebody has given an item to a monster.
    pub fn give<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        from: W::Character,
        item: W::Item,
    ) {
        if !world.is(monster, Being::Monster) {
            return;
        }
        self.monster(
            world,
            monster,
            &[from],
            &[Trigger::Give],
            |start, function| {
                let runs = start.world.has_item(item) && start.given(function, item);
                runs.then(|| {
                    [
                        ("$t", somebody::<W>(monster)),
                        ("$n", somebody::<W>(from)),
                        ("$o", Value::Item(Some(item))),
                    ]
                })
            },
        );
    }

    /// Somebody says something in a room. Monsters of their own kind do not listen.
    pub fn speech<W: World + ?Sized>(&self, world: &mut W, who: W::Character, said: &[u8]) {
        let place = world.place_of(who);
        for monster in people_around(world, who) {
            if !world.has_character(who) {
                return;
            }
            if !is_still_at(world, monster, place) || !world.is(monster, Being::Monster) {
                continue;
            }
            let kind = |who| world.number_of(who, CharacterNumber::Number);
            if monster == who || kind(monster) == kind(who) {
                continue;
            }
            self.monster(
                world,
                monster,
                &[who],
                &[Trigger::Speech],
                |start, function| {
                    let word = start.heard(function, said)?;
                    Some([
                        ("$t", somebody::<W>(monster)),
                        ("$n", somebody::<W>(who)),
                        ("$m", text::<W>(word)),
                        ("$s", text::<W>(said)),
                    ])
                },
            );
        }
    }

    /// A monster dies. It stands up to do what its programs say.
    pub fn death<W: World + ?Sized>(
        &self,
        world: &mut W,
        who: W::Character,
        killer: Option<W::Character>,
    ) {
        self.of_two(world, who, killer, &[], &[Trigger::Death], true);
    }

    /// A round of a fight.
    pub fn fight<W: World + ?Sized>(
        &self,
        world: &mut W,
        who: W::Character,
        enemy: Option<W::Character>,
    ) {
        self.of_two(world, who, enemy, &[], &[Trigger::Fight], false);
    }

    /// A monster has killed somebody.
    pub fn kill<W: World + ?Sized>(&self, world: &mut W, who: W::Character, victim: W::Character) {
        self.of_two(world, who, Some(victim), &[victim], &[Trigger::Kill], true);
    }

    fn of_two<W: World + ?Sized>(
        &self,
        world: &mut W,
        who: W::Character,
        other: Option<W::Character>,
        needs: &[W::Character],
        triggers: &'static [Trigger],
        stands_up: bool,
    ) {
        if !world.is(who, Being::Monster) {
            return;
        }
        self.monster(world, who, needs, triggers, |start, function| {
            if !start.chance(function) {
                return None;
            }
            if stands_up {
                start.world.stand_up(who);
            }
            let other = other.filter(|other| start.world.has_character(*other));
            Some([("$t", somebody::<W>(who)), ("$n", Value::Character(other))])
        });
    }

    /// A monster comes into a room.
    pub fn entry<W: World + ?Sized>(&self, world: &mut W, who: W::Character) {
        if !world.is(who, Being::Monster) {
            return;
        }
        self.monster(world, who, &[], &[Trigger::Entry], |start, function| {
            start.chance(function).then(|| [("$t", somebody::<W>(who))])
        });
    }

    /// Runs the programs of an item for a trigger that is about one character.
    fn item<W: World + ?Sized, const N: usize>(
        &self,
        world: &mut W,
        item: W::Item,
        others: &[W::Character],
        trigger: &'static [Trigger],
        mut wanted: impl FnMut(&mut Start<W>, &Function) -> Option<[(&'static str, ValueIn<W>); N]>,
    ) {
        let Some(script) = self.of_item(world, item) else {
            return;
        };
        let parents = Parents {
            owner: Some(Owner::Item(item)),
            actor: None,
        };
        let mut start = Start {
            world,
            running: &self.running,
            script,
            parents,
        };
        for (place, function) in started_by(Some(script), trigger) {
            if !start.world.has_item(item) || !all_here(start.world, others) {
                return;
            }
            if let Some(given) = wanted(&mut start, function) {
                start.run(place, given);
            }
        }
    }

    /// Somebody wears an item, takes it off, picks it up or drops it.
    pub fn handled<W: World + ?Sized>(
        &self,
        world: &mut W,
        how: Handled,
        item: W::Item,
        who: W::Character,
    ) {
        self.item(world, item, &[who], how.triggers(), |start, function| {
            let runs = start.chance(function);
            runs.then(|| [("$o", Value::Item(Some(item))), ("$n", somebody::<W>(who))])
        });
    }

    /// A round of a fight, for all that somebody wears.
    pub fn fight_of_items<W: World + ?Sized>(
        &self,
        world: &mut W,
        who: W::Character,
        enemy: W::Character,
    ) {
        for place in 0..PLACES_TO_WEAR {
            if !all_here(world, &[who, enemy]) {
                return;
            }
            let Some(item) = world.worn_by(who, place) else {
                continue;
            };
            self.item(
                world,
                item,
                &[who, enemy],
                &[Trigger::Fight],
                |start, function| {
                    start.chance(function).then(|| {
                        [
                            ("$o", Value::Item(Some(item))),
                            ("$n", somebody::<W>(who)),
                            ("$t", somebody::<W>(enemy)),
                        ]
                    })
                },
            );
        }
    }

    /// A round for an item. The rounds are counted by the caller, and each item has its own.
    pub fn random_of_item<W: World + ?Sized>(&self, world: &mut W, item: W::Item, round: i64) {
        self.item(world, item, &[], &[Trigger::Rand], |start, function| {
            let tick = start.world.number_of_item(item, ItemNumber::Tick);
            if !start.has_turn(function, tick, round) {
                return None;
            }
            let world = &mut *start.world;
            let holder = world.holder_of(item);
            let place = holder.map_or_else(|| world.place_of_item(item), |who| world.place_of(who));
            // Not in room 0 either.
            let room = world.room(place).filter(|_| place > 0)?;
            let people = world.people_in(room);
            Some([
                ("$o", Value::Item(Some(item))),
                ("$r", Value::Character(anybody(world, people))),
            ])
        });
    }

    /// Runs those `command` programs of a monster, an item or a room that a line starts, up to
    /// the first that returns a number: see [`crate::commands::Scene::program`]. A program with
    /// which `who` leaves the game has taken the line, whatever it returns.
    pub fn command<W: World + ?Sized>(
        &self,
        world: &mut W,
        owner: Owner<W>,
        who: W::Character,
        line: Line,
    ) -> Option<i64> {
        let (script, name, it, actor) = match owner {
            Owner::Character(monster) => {
                let script = self.of_monster(world, monster);
                (script, "$t", somebody::<W>(monster), Some(monster))
            }
            Owner::Item(item) => (
                self.of_item(world, item),
                "$o",
                Value::Item(Some(item)),
                None,
            ),
            Owner::Room(room) => {
                let script = self.rooms.get(&RoomNumber(world.number_of_room(room)));
                (script, "$rm", Value::Room(Some(room)), None)
            }
        };
        let script = script?;
        let mut start = Start {
            world,
            running: &self.running,
            script,
            parents: Parents {
                owner: Some(owner),
                actor,
            },
        };
        for (place, function) in started_by(Some(script), &[Trigger::Command]) {
            let there = match owner {
                Owner::Character(monster) => start.world.has_character(monster),
                Owner::Item(item) => start.world.has_item(item),
                Owner::Room(_) => true,
            };
            if !there || !start.world.has_character(who) {
                return None;
            }
            let arguments = arguments(&function.parameters);
            let word = starts_at(&arguments, line.word, |place| {
                let kind = kind_of(literal(&function.parameters, place));
                start.complain(function, Wrong::HeadKind(place, kind));
            });
            let Some(word) = word else { continue };
            let word = match arguments[word] {
                Argument::Text(word) => word,
                _ => b"",
            };
            let result = start.run(
                place,
                [
                    (name, it.clone()),
                    ("$n", somebody::<W>(who)),
                    ("$m", text::<W>(word)),
                    ("$s", text::<W>(line.word)),
                    ("$a", text::<W>(line.argument)),
                ],
            );
            if !start.world.has_character(who) {
                return Some(1);
            }
            if let Some(Value::Number(number)) = result {
                return Some((number as i32).into());
            }
        }
        None
    }

    fn room<W: World + ?Sized, const N: usize>(
        &self,
        world: &mut W,
        room: W::Room,
        others: &[W::Character],
        trigger: &'static [Trigger],
        mut wanted: impl FnMut(&mut Start<W>, &Function) -> Option<[(&'static str, ValueIn<W>); N]>,
    ) {
        let Some(script) = self.rooms.get(&RoomNumber(world.number_of_room(room))) else {
            return;
        };
        let parents = Parents {
            owner: Some(Owner::Room(room)),
            actor: None,
        };
        let mut start = Start {
            world,
            running: &self.running,
            script,
            parents,
        };
        for (place, function) in started_by(Some(script), trigger) {
            if !all_here(start.world, others) {
                return;
            }
            if let Some(given) = wanted(&mut start, function) {
                start.run(place, given);
            }
        }
    }

    /// Somebody says something in a room, for the room itself.
    pub fn speech_in_room<W: World + ?Sized>(&self, world: &mut W, who: W::Character, said: &[u8]) {
        let Some(room) = world.room(world.place_of(who)) else {
            return;
        };
        self.room(
            world,
            room,
            &[who],
            &[Trigger::Speech],
            |start, function| {
                let word = start.heard(function, said)?;
                Some([
                    ("$rm", Value::Room(Some(room))),
                    ("$n", somebody::<W>(who)),
                    ("$m", text::<W>(word)),
                    ("$s", text::<W>(said)),
                ])
            },
        );
    }

    /// A round for a room.
    pub fn random_of_room<W: World + ?Sized>(&self, world: &mut W, room: W::Room, round: i64) {
        self.room(world, room, &[], &[Trigger::Rand], |start, function| {
            let tick = tick_of_room(start.world.number_of_room(room));
            if !start.has_turn(function, tick, round) {
                return None;
            }
            let people = start.world.people_in(room);
            Some([
                ("$rm", Value::Room(Some(room))),
                ("$r", Value::Character(anybody(start.world, people))),
            ])
        });
    }

    /// A zone hears that a player dies in it, leaves its arena, or that somebody is tracked. The
    /// first number that a program returns is the answer.
    pub fn zone<W: World + ?Sized>(
        &self,
        world: &mut W,
        what: OfZone,
        who: W::Character,
    ) -> Option<i64> {
        if what != OfZone::Track && !world.is(who, Being::Player) {
            return None;
        }
        let script = world.zone_of_programs(world.place_of(who));
        let script = script.and_then(|zone| self.zones.get(&zone))?;
        let mut start = Start {
            world,
            running: &self.running,
            script,
            parents: Parents {
                owner: None,
                actor: None,
            },
        };
        for (place, _) in started_by(Some(script), what.triggers()) {
            if !start.world.has_character(who) {
                return None;
            }
            let room = Value::Number(start.world.place_of(who));
            let given = match what {
                OfZone::Track => [("$r", room), ("$t", somebody::<W>(who))],
                _ => [("$n", somebody::<W>(who)), ("$r", room)],
            };
            if let Some(Value::Number(number)) = start.run(place, given) {
                return Some((number as i32).into());
            }
        }
        None
    }
}

impl<W: World + ?Sized> Start<'_, W> {
    /// Whether the program of a room or an item begins in this round: not all have a turn in each,
    /// and then comes the chance that the first argument gives. A program can
    /// say how many rounds there are between two of them, as in `rand_prog(100, 5)`.
    fn has_turn(&mut self, function: &Function, tick: i64, round: i64) -> bool {
        let percent = match literal(&function.parameters, 0) {
            Literal::Number(percent) => *percent,
            // Said in every round.
            other => {
                self.complain(function, Wrong::HeadKind(0, kind_of(other)));
                return false;
            }
        };
        let period = match literal(&function.parameters, 1) {
            Literal::Number(period) if *period != 0 => *period,
            _ => USUAL_PERIOD,
        };
        tick.wrapping_rem(period) == round.wrapping_rem(period) && self.falls(percent)
    }
}

/// How somebody handles an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    Worn,
    Removed,
    Taken,
    Dropped,
}

impl Handled {
    fn triggers(self) -> &'static [Trigger] {
        match self {
            Handled::Worn => &[Trigger::Wear],
            Handled::Removed => &[Trigger::Remove],
            Handled::Taken => &[Trigger::Get],
            Handled::Dropped => &[Trigger::Drop],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfZone {
    Death,
    Arena,
    Track,
}

impl OfZone {
    fn triggers(self) -> &'static [Trigger] {
        match self {
            OfZone::Death => &[Trigger::Death],
            OfZone::Arena => &[Trigger::Arena],
            OfZone::Track => &[Trigger::Track],
        }
    }
}

fn arguments(parameters: &[Parameter]) -> Vec<Argument<'_>> {
    let values = parameters.iter().map(|parameter| &parameter.value);
    let arguments = values.map(|value| match value {
        Literal::Nothing => Argument::Nothing,
        Literal::Number(number) => Argument::Number(*number),
        Literal::Text(text) => Argument::Text(text.bytes()),
    });
    arguments.collect()
}

/// Which rounds are a room's own: 3 to the power of its number, and of that what is left after a
/// division by 35.
fn tick_of_room(number: i64) -> i64 {
    // The powers come round after 12.
    let power = u32::try_from(number.rem_euclid(12)).unwrap_or(0);
    3_i64.pow(power) % 35
}
