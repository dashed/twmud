//! What starts a program of the newer language: the triggers in `mobprog2.c`.
//!
//! Whatever a program does can make somebody leave, also those whom the trigger is about. So
//! each of them is looked at again before the next program, and when one is gone the others do
//! not run: nobody greets somebody who has left.

use crate::commands::{Argument, MOST_WORDS, Words, starts_at};
use crate::find::is_named;
use crate::moment::{Here, Moment, WhileDying};
use crate::random::{Chances, Random};

use super::Programs;
use super::head::{Trigger, hour_named, is, kind_of, literal};
use super::look::Look;
use super::run::{Given, Parents, call, is_somewhere};
use super::running::Running;
use super::script::{Function, Literal, Parameter, Script};
use super::text::find;
use super::value::{Kind, Value};
use super::world::{
    Being, DeathIn, Entry, From, ItemNumber, ItemText, Origin, Owner, OwnerIn, PLACES_TO_WEAR,
    ValueHere, ValueIn, World,
};
use super::wrong::Wrong;

/// How many rounds there are from one turn of a room or an item to the next, unless its program
/// says it.
const USUAL_PERIOD: i64 = 3;

/// The functions of a script that a trigger starts, with their places.
fn started_by<'a>(
    script: &'a Script,
    triggers: &'static [Trigger],
) -> impl Iterator<Item = (usize, &'a Function)> {
    let functions = script.functions().iter().enumerate();
    functions.filter(|(_, f)| f.trigger.is_some_and(|trigger| triggers.contains(&trigger)))
}

/// A script for something that has happened, and whose it is.
struct Start<'a, W: World + ?Sized> {
    world: &'a mut W,
    moment: &'a mut Moment,
    running: &'a Running,
    script: &'a Script,
    origin: Origin<OwnerIn<W>>,
    /// What started it, if the owner has died.
    death: Option<&'a DeathIn<W>>,
}

/// What a trigger hands to a program, by name.
type Handed<'moment, W, const N: usize> = [(&'static str, ValueHere<'moment, W>); N];

impl<W: World + ?Sized> Start<'_, W> {
    /// Runs those programs that `triggers` start, one after the other, as long as their owner is
    /// there. Each gets its owner and what `wanted` hands to it, if that is anything. Whatever is
    /// needed for that has to be asked for each time, as the program before it can have made
    /// anybody leave. The first answer that `over` takes from what a program returns ends it.
    fn until<const N: usize>(
        &mut self,
        triggers: &'static [Trigger],
        mut wanted: impl for<'m> FnMut(&mut Look<'m, W>, &'m Function) -> Option<Handed<'m, W, N>>,
        over: impl Fn(&W, &Moment, Option<ValueIn<W>>) -> Option<i64>,
    ) -> Option<i64> {
        for (place, function) in started_by(self.script, triggers) {
            let mut given = Vec::with_capacity(N + 1);
            if let Origin::Owner(owner) = self.origin {
                given.push(self.moment.owner(self.world, owner)?);
            }
            let mut look = Look {
                world: &mut *self.world,
                moment: &*self.moment,
                from: From {
                    origin: Some(self.origin),
                    actor: None,
                    function: Some(function),
                    line: function.line,
                },
            };
            let Some(handed) = wanted(&mut look, function) else {
                continue;
            };
            given.extend(handed.map(|(name, value)| Given {
                name: name.as_bytes(),
                value: value.kept(),
            }));
            let parents = Parents {
                origin: self.origin,
                actor: match self.origin {
                    Origin::Owner(Owner::Character(who)) => Some(who),
                    _ => None,
                },
                death: self.death,
            };
            let result = call(
                self.world,
                self.moment,
                self.running,
                self.script,
                place,
                &given,
                parents,
            );
            let answer = over(self.world, self.moment, result);
            if answer.is_some() {
                return answer;
            }
        }
        None
    }

    /// The same for all of them, whatever they return.
    fn each<const N: usize>(
        &mut self,
        triggers: &'static [Trigger],
        wanted: impl for<'m> FnMut(&mut Look<'m, W>, &'m Function) -> Option<Handed<'m, W, N>>,
    ) {
        self.until(triggers, wanted, |_, _, _| None);
    }
}

impl<'moment, W: World + ?Sized> Look<'moment, W> {
    fn who(&self, who: W::Character) -> Option<Here<'moment, W::Character>> {
        self.moment.here(self.world, who)
    }

    fn what(&self, item: W::Item) -> Option<Here<'moment, W::Item>> {
        self.moment.here(self.world, item)
    }

    fn percent(&mut self, function: &Function) -> Option<i64> {
        match literal(&function.parameters, 0) {
            Literal::Number(percent) => Some(*percent),
            other => {
                self.complain(Wrong::HeadKind(0, kind_of(other)));
                None
            }
        }
    }

    /// Whether the first argument, a number of percent, lets the program run this time.
    fn chance(&mut self, function: &Function) -> bool {
        self.percent(function)
            .is_some_and(|percent| self.falls(percent))
    }

    fn falls(&mut self, percent: i64) -> bool {
        i64::from(self.world.random().number(0, 100)) <= percent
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
                other => self.complain(Wrong::HeadKind(place, kind_of(other))),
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
                        self.complain(Wrong::HeadKind(1, kind_of(other)));
                        None
                    }
                }
            }
            Literal::Nothing => {
                self.complain(Wrong::HeadKind(0, Kind::None));
                None
            }
        }
    }

    /// Whether a program is for an item with these names.
    fn given(&mut self, function: &Function, item: Here<W::Item>) -> bool {
        let names = self.world.text_of_item(item, ItemText::Name).to_vec();
        match literal(&function.parameters, 0) {
            Literal::Number(count) => {
                let word = self.words(function, 1, *count, |word| is_named(word, &names));
                word.is_some()
            }
            Literal::Text(word) => is_named(word.bytes(), &names) || is(word.bytes(), "all"),
            Literal::Nothing => {
                self.complain(Wrong::HeadKind(0, Kind::None));
                false
            }
        }
    }

    /// Whether the program of a room or an item begins in this round: not all have a turn in each,
    /// and then comes the chance that the first argument gives. A program can
    /// say how many rounds there are between two of them, as in `rand_prog(100, 5)`.
    fn has_turn(&mut self, function: &Function, tick: i64, round: i64) -> bool {
        // A bad argument is reported every round, even before the turn comes due.
        let Some(percent) = self.percent(function) else {
            return false;
        };
        let period = match literal(&function.parameters, 1) {
            Literal::Number(period) if *period != 0 => *period,
            _ => USUAL_PERIOD,
        };
        tick.wrapping_rem(period) == round.wrapping_rem(period) && self.falls(percent)
    }

    fn anybody_in(&mut self, room: W::Room) -> ValueHere<'moment, W> {
        let people = self.world.people_in(room);
        let chosen = anybody(self.world, people);
        Value::Character(chosen.and_then(|who| self.who(who)))
    }
}

fn somebody<W: World + ?Sized>(who: Here<'_, W::Character>) -> ValueHere<'_, W> {
    Value::Character(Some(who))
}

fn text<'moment, W: World + ?Sized>(text: &[u8]) -> ValueHere<'moment, W> {
    Value::text(text)
}

/// One of these, each as likely as the others. The first one is drawn without a number.
fn anybody<C>(
    world: &mut (impl Chances + ?Sized),
    people: impl IntoIterator<Item = C>,
) -> Option<C> {
    let mut chosen = None;
    for (count, who) in people.into_iter().enumerate() {
        if chosen.is_none() || world.random().number(0, count as i32) == 0 {
            chosen = Some(who);
        }
    }
    chosen
}

/// Everybody in the room of `who`, as it is now.
fn people_around<W: World + ?Sized>(world: &W, who: Here<W::Character>) -> Vec<W::Character> {
    let room = world.room(world.place_of(who));
    room.map(|room| world.people_in(room)).unwrap_or_default()
}

impl Moment {
    /// Whose program it is, with the name that the program has for them.
    fn owner<W: World + ?Sized>(&self, world: &W, owner: OwnerIn<W>) -> Option<Given<W>> {
        let (name, value) = match owner {
            Owner::Character(who) => ("$t", somebody::<W>(self.here(world, who)?)),
            Owner::Item(item) => ("$o", Value::Item(Some(self.here(world, item)?))),
            Owner::Room(room) => {
                world.room_with_script(room)?;
                ("$rm", Value::Room(Some(room)))
            }
        };
        Some(Given {
            name: name.as_bytes(),
            value: value.kept(),
        })
    }
}

impl Programs {
    /// The script of whoever or whatever has one.
    fn script_of<W: World + ?Sized>(
        &self,
        world: &W,
        moment: &Moment,
        owner: OwnerIn<W>,
    ) -> Option<&Script> {
        let script = match owner {
            Owner::Character(who) => {
                let number = world.monster_with_script(moment.here(world, who)?)?;
                self.monsters.get(&number)
            }
            Owner::Item(item) => {
                let number = world.item_with_script(moment.here(world, item)?)?;
                self.items.get(&number)
            }
            Owner::Room(room) => self.rooms.get(&world.room_with_script(room)?),
        };
        script.map(|script| &**script)
    }

    fn start<'a, W: World + ?Sized>(
        &'a self,
        world: &'a mut W,
        moment: &'a mut Moment,
        owner: OwnerIn<W>,
    ) -> Option<Start<'a, W>> {
        Some(Start {
            script: self.script_of(world, moment, owner)?,
            world,
            moment,
            running: &self.running,
            origin: Origin::Owner(owner),
            death: None,
        })
    }

    /// The same for a monster, and not for a player.
    fn monster<'a, W: World + ?Sized>(
        &'a self,
        world: &'a mut W,
        moment: &'a mut Moment,
        who: W::Character,
    ) -> Option<Start<'a, W>> {
        let is_monster = world.is(moment.here(world, who)?, Being::Monster);
        is_monster.then(|| self.start(world, moment, Owner::Character(who)))?
    }

    /// An hour of the day begins. The hours go from 1 to 24.
    pub fn weather<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        hour: i64,
    ) {
        let Some(mut start) = self.start(world, moment, Owner::Character(who)) else {
            return;
        };
        start.each(&[Trigger::Weather], |_, function| {
            let wanted = match literal(&function.parameters, 0) {
                Literal::Number(number) => *number == hour,
                Literal::Text(word) => {
                    hour_named(word.bytes()).is_some_and(|named| named == 0 || named == hour)
                }
                Literal::Nothing => false,
            };
            wanted.then_some([])
        });
    }

    /// Somebody comes into the room.
    pub fn greet<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        during: Option<&WhileDying<'_, DeathIn<W>>>,
    ) {
        const BOTH: &[Trigger] = &[Trigger::AllGreet, Trigger::Greet];
        for_those_around(world, moment, who, |world, moment, monster| {
            let here = moment.here(world, monster)?;
            let greets =
                monster != who && world.is(here, Being::Awake) && world.enemy_of(here).is_none();
            if !greets {
                return None;
            }
            let death = during.and_then(|program| program.answering(world, here));
            let mut start = self.monster(world, moment, monster)?;
            start.death = death;
            start.each(BOTH, |look, function| {
                let who = look.who(who)?;
                let hidden = function.trigger == Some(Trigger::Greet)
                    && !look.world.can_see(look.who(monster)?, who);
                let runs = !hidden && look.chance(function);
                runs.then(|| [("$n", somebody::<W>(who))])
            });
            Some(())
        });
    }

    /// The turn of a monster, every few seconds.
    pub fn random<W: World + ?Sized>(&self, world: &mut W, moment: &mut Moment, who: W::Character) {
        let Some(mut start) = self.monster(world, moment, who) else {
            return;
        };
        start.each(&[Trigger::Rand], |look, function| {
            let here = look.who(who)?;
            if !is_somewhere(look.world, here) || !look.chance(function) {
                return None;
            }
            let people = people_around(look.world, here).into_iter();
            let other = anybody(look.world, people.filter(|other| *other != who));
            Some([("$r", Value::Character(other.and_then(|who| look.who(who))))])
        });
    }

    /// Somebody has given an item to a monster.
    pub fn give<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        monster: W::Character,
        from: W::Character,
        item: W::Item,
    ) {
        let Some(mut start) = self.monster(world, moment, monster) else {
            return;
        };
        start.each(&[Trigger::Give], |look, function| {
            let (from, item) = (look.who(from)?, look.what(item)?);
            let runs = look.given(function, item);
            runs.then(|| [("$n", somebody::<W>(from)), ("$o", Value::Item(Some(item)))])
        });
    }

    /// Somebody says something in a room. Monsters of their own kind do not listen.
    pub fn speech<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        said: &[u8],
    ) {
        for_those_around(world, moment, who, |world, moment, monster| {
            // Only a listener owning a script can answer. A different entry
            // with the same number does not share its kind.
            let kind = |who| world.monster_with_script(who);
            let is_other = monster != who
                && kind(moment.here(world, monster)?) != kind(moment.here(world, who)?);
            let mut start = is_other.then(|| self.monster(world, moment, monster))??;
            start.each(&[Trigger::Speech], |look, function| {
                let who = look.who(who)?;
                let word = look.heard(function, said)?;
                Some([
                    ("$n", somebody::<W>(who)),
                    ("$m", text::<W>(word)),
                    ("$s", text::<W>(said)),
                ])
            });
            Some(())
        });
    }

    /// A monster has died. It stands up to do what its programs say, and only with this death in
    /// hand: nobody else lets the dead do anything.
    pub fn death<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        death: &DeathIn<W>,
        killer: Option<W::Character>,
    ) {
        let who = world.who_died(death);
        let Some(mut start) = self.monster(world, moment, who) else {
            return;
        };
        start.death = Some(death);
        start.each(&[Trigger::Death], |look, function| {
            if !look.chance(function) {
                return None;
            }
            look.world.rises(death);
            let killer = killer.and_then(|killer| look.who(killer));
            Some([("$n", Value::Character(killer))])
        });
    }

    /// A round of a fight.
    pub fn fight<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        enemy: Option<W::Character>,
    ) {
        self.of_two(world, moment, who, enemy, &[Trigger::Fight]);
    }

    /// A monster has killed somebody. Without them, it does nothing more.
    pub fn kill<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        victim: W::Character,
    ) {
        self.of_two(world, moment, who, Some(victim), &[Trigger::Kill]);
    }

    fn of_two<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        other: Option<W::Character>,
        triggers: &'static [Trigger],
    ) {
        let Some(mut start) = self.monster(world, moment, who) else {
            return;
        };
        start.each(triggers, |look, function| {
            let who = look.who(who)?;
            let other = other.and_then(|other| look.who(other));
            let is_over = function.trigger == Some(Trigger::Kill) && other.is_none();
            if is_over || !look.chance(function) {
                return None;
            }
            if function.trigger == Some(Trigger::Kill) {
                look.world.stand_up(who);
            }
            Some([("$n", Value::Character(other))])
        });
    }

    /// A monster comes into a room.
    pub fn entry<W: World + ?Sized>(&self, world: &mut W, moment: &mut Moment, who: W::Character) {
        if let Some(mut start) = self.monster(world, moment, who) {
            start.each(&[Trigger::Entry], |look, function| {
                let percent = look.percent(function)?;
                super::report(look.world, Entry::Said(b"entry_prog found"));
                if !look.falls(percent) {
                    return None;
                }
                super::report(look.world, Entry::Said(b"entry_prog going"));
                Some([])
            });
        }
    }

    /// Somebody wears an item, takes it off, picks it up or drops it.
    pub fn handled<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        how: Handled,
        item: W::Item,
        who: W::Character,
    ) {
        if let Some(mut start) = self.start(world, moment, Owner::Item(item)) {
            start.each(how.triggers(), |look, function| {
                let who = look.who(who)?;
                look.chance(function).then(|| [("$n", somebody::<W>(who))])
            });
        }
    }

    /// A round of a fight, for all that somebody wears.
    pub fn fight_of_items<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        enemy: W::Character,
    ) {
        for place in 0..PLACES_TO_WEAR {
            let Some(here) = moment.here(world, who) else {
                return;
            };
            let item = world.worn_by(here, place);
            let start = item.and_then(|item| self.start(world, moment, Owner::Item(item)));
            let Some(mut start) = start else {
                continue;
            };
            start.each(&[Trigger::Fight], |look, function| {
                let (who, enemy) = (look.who(who)?, look.who(enemy)?);
                let runs = look.chance(function);
                runs.then(|| [("$n", somebody::<W>(who)), ("$t", somebody::<W>(enemy))])
            });
        }
    }

    /// A round for an item. The rounds are counted by the caller, and each item has its own.
    pub fn random_of_item<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        item: W::Item,
        round: i64,
    ) {
        let Some(mut start) = self.start(world, moment, Owner::Item(item)) else {
            return;
        };
        start.each(&[Trigger::Rand], |look, function| {
            let item = look.what(item)?;
            let tick = look.world.number_of_item(item, ItemNumber::Tick);
            if !look.has_turn(function, tick, round) {
                return None;
            }
            let holder = look.world.holder_of(item).and_then(|who| look.who(who));
            let place = match holder {
                Some(who) => look.world.place_of(who),
                None => look.world.place_of_item(item),
            };
            // Not in room 0 either.
            let room = look.world.room(place).filter(|_| place > 0)?;
            Some([("$r", look.anybody_in(room))])
        });
    }

    /// Runs those `command` programs of a monster, an item or a room that a line starts, up to
    /// the first that returns a number: see [`crate::commands::Hearers::program`].
    pub fn command<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        owner: OwnerIn<W>,
        who: W::Character,
        words: &Words,
    ) -> Option<i64> {
        let mut start = self.start(world, moment, owner)?;
        start.until(
            &[Trigger::Command],
            |look, function| {
                let who = look.who(who)?;
                let arguments = arguments(&function.parameters);
                let word = starts_at(&arguments, &words.word, |place| {
                    let kind = kind_of(literal(&function.parameters, place));
                    look.complain(Wrong::HeadKind(place, kind));
                })?;
                let word = match arguments[word] {
                    Argument::Text(word) => word,
                    _ => b"",
                };
                Some([
                    ("$n", somebody::<W>(who)),
                    ("$m", text::<W>(word)),
                    ("$s", text::<W>(&words.word)),
                    ("$a", text::<W>(words.argument)),
                ])
            },
            |_, _, result| number(result),
        )
    }

    /// Somebody says something in a room, for the room itself.
    pub fn speech_in_room<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        who: W::Character,
        said: &[u8],
    ) {
        let place = moment.here(world, who).map(|who| world.place_of(who));
        let Some(room) = place.and_then(|place| world.room(place)) else {
            return;
        };
        if let Some(mut start) = self.start(world, moment, Owner::Room(room)) {
            start.each(&[Trigger::Speech], |look, function| {
                let who = look.who(who)?;
                let word = look.heard(function, said)?;
                Some([
                    ("$n", somebody::<W>(who)),
                    ("$m", text::<W>(word)),
                    ("$s", text::<W>(said)),
                ])
            });
        }
    }

    /// A round for a room.
    pub fn random_of_room<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        room: W::Room,
        round: i64,
    ) {
        if let Some(mut start) = self.start(world, moment, Owner::Room(room)) {
            start.each(&[Trigger::Rand], |look, function| {
                let tick = tick_of_room(look.world.number_of_room(room));
                let runs = look.has_turn(function, tick, round);
                runs.then(|| [("$r", look.anybody_in(room))])
            });
        }
    }

    /// A zone hears that a player dies in it, leaves its arena, or that somebody is tracked. The
    /// first number that a program returns is the answer.
    pub fn zone<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        what: OfZone,
        who: W::Character,
    ) -> Option<i64> {
        let here = moment.here(world, who)?;
        if what != OfZone::Track && !world.is(here, Being::Player) {
            return None;
        }
        let zone = world.zone_of(world.room(world.place_of(here))?);
        let mut start = Start {
            script: self.zones.get(&zone)?,
            world,
            moment,
            running: &self.running,
            origin: Origin::Zone(zone),
            death: None,
        };
        start.until(
            what.triggers(),
            |look, _| {
                let who = look.who(who)?;
                let room = Value::Number(look.world.place_of(who));
                Some(match what {
                    OfZone::Track => [("$r", room), ("$t", somebody::<W>(who))],
                    _ => [("$n", somebody::<W>(who)), ("$r", room)],
                })
            },
            |_, _, result| number(result),
        )
    }
}

/// Everybody in the room of `who` hears of something that they do, until they are gone. Whoever
/// has left the room before their turn has none.
pub(super) fn for_those_around<W: World + ?Sized>(
    world: &mut W,
    moment: &mut Moment,
    who: W::Character,
    mut hears: impl FnMut(&mut W, &mut Moment, W::Character) -> Option<()>,
) {
    let Some(here) = moment.here(world, who) else {
        return;
    };
    let place = world.place_of(here);
    for other in people_around(world, here) {
        if moment.here(world, who).is_none() {
            return;
        }
        let is_there = moment.here(world, other);
        if is_there.is_some_and(|other| world.place_of(other) == place) {
            hears(world, moment, other);
        }
    }
}

/// The number that a program returns, as far as the server keeps it.
fn number<C, I, R>(result: Option<Value<C, I, R>>) -> Option<i64> {
    match result {
        Some(Value::Number(number)) => Some((number as i32).into()),
        _ => None,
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

/// Which rounds are a room's own: its number to the power of 3, and of that what is left after a
/// division by 35.
fn tick_of_room(number: i64) -> i64 {
    (number % 35).pow(3) % 35
}
