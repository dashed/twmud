//! What starts a program of the older language: the triggers in `mobprog.c`.

use super::super::running::Running;
use super::super::text::small_number;
use super::super::trigger::for_those_around;
use super::super::world::{Being, CharacterNumber, DeathIn, ItemText, NOWHERE, World};
use super::run::{Cast, Target, contains, run};
use super::{OldProgram, OldTrees};
use crate::commands::first_that_counts;
use crate::moment::{Here, Moment};
use crate::random::Random as _;
use crate::world::number::MonsterNumber;
use crate::world::template::Trigger;

/// Those of [`super::super::Programs::old`].
#[derive(Clone, Copy, Debug)]
pub struct OldPrograms<'a> {
    pub(in super::super) all: &'a OldTrees,
    pub(in super::super) running: &'a Running,
}

/// What a monster has seen, until its turn comes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Act<C, I> {
    pub text: Vec<u8>,
    pub actor: Option<C>,
    pub item: Option<I>,
    pub target: Option<Target<C, I>>,
}

/// What a `spell_prog` can ask about a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpellKind {
    Offensive,
    OnAnArea,
    Healing,
}

fn others<'a, W: World + ?Sized>(
    monster: W::Character,
    actor: Option<W::Character>,
) -> Cast<'a, W> {
    Cast {
        monster,
        death: None,
        actor,
        item: None,
        target: None,
    }
}

/// Whether a program runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wanted {
    No,
    Yes,
    AndNoOther,
}

impl Wanted {
    fn if_true(is_wanted: bool) -> Wanted {
        if is_wanted { Wanted::Yes } else { Wanted::No }
    }
}

impl<'a> OldPrograms<'a> {
    pub fn iter(self) -> impl Iterator<Item = (MonsterNumber, &'a OldProgram)> {
        let programs = self.all.iter();
        programs.flat_map(|(monster, programs)| programs.iter().map(|program| (*monster, program)))
    }

    /// The programs of a monster for this trigger. A player has none.
    fn of<W: World + ?Sized>(
        &self,
        world: &W,
        who: Here<W::Character>,
        trigger: Trigger,
    ) -> Vec<&'a OldProgram> {
        if !world.is(who, Being::Monster) {
            return Vec::new();
        }
        let number = world.number_of(who, CharacterNumber::Number);
        let programs = self.all.get(&MonsterNumber(number as i32));
        let programs = programs.map_or(&[][..], |all| &**all).iter();
        programs
            .filter(|program| program.trigger == trigger)
            .collect()
    }

    /// Runs the first program that is `wanted`.
    fn first<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        trigger: Trigger,
        cast: Cast<'_, W>,
        wanted: impl Fn(&OldProgram) -> bool,
    ) {
        let Some(monster) = moment.here(world, cast.monster) else {
            return;
        };
        let mut programs = self.of(world, monster, trigger).into_iter();
        if let Some(program) = programs.find(|program| wanted(program)) {
            run(world, moment, self.running, program, cast);
        }
    }

    /// Runs every program that is `wanted`, as long as the monster and whom it is about are there.
    fn each<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        trigger: Trigger,
        cast: Cast<'_, W>,
        mut wanted: impl FnMut(&mut W, &OldProgram) -> Wanted,
    ) {
        let Cast { monster, actor, .. } = cast;
        let programs = moment.here(world, monster);
        let programs = programs.map(|monster| self.of(world, monster, trigger));
        for program in programs.unwrap_or_default() {
            let is_gone = |who| moment.here(world, who).is_none();
            if is_gone(monster) || actor.is_some_and(is_gone) {
                return;
            }
            let wanted = wanted(world, program);
            if wanted != Wanted::No {
                run(world, moment, self.running, program, cast);
            }
            if wanted == Wanted::AndNoOther {
                return;
            }
        }
    }

    /// Runs programs by the percentage in their head: `mprog_percent_check`. Those who greet, and
    /// those who do something from time to time, can do more than one thing at once.
    fn percent<W: World + ?Sized>(
        &self,
        world: &mut W,
        moment: &mut Moment,
        trigger: Trigger,
        cast: Cast<'_, W>,
    ) {
        let more = matches!(trigger, Trigger::Greet | Trigger::AllGreet | Trigger::Rand);
        self.each(world, moment, trigger, cast, |world, program| {
            if world.random().number(1, 100) >= small_number(&program.argument) {
                Wanted::No
            } else if more {
                Wanted::Yes
            } else {
                Wanted::AndNoOther
            }
        });
    }

    /// A monster sees something that somebody does. It acts on it later, in
    /// [`OldPrograms::react`], and only on the last thing that it saw.
    pub fn saw<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        act: Act<W::Character, W::Item>,
    ) {
        let moment = Moment::begins();
        if let Some(monster) = moment.here(world, monster)
            && !self.of(world, monster, Trigger::Act).is_empty()
        {
            world.keep_seen(monster, act);
        }
    }

    /// A monster acts on what it saw. What it sees meanwhile, it forgets.
    pub fn react<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        let mut moment = Moment::begins();
        let here = moment.here(world, monster);
        let Some(act) = here.and_then(|monster| world.take_seen(monster)) else {
            return;
        };
        let cast = Cast {
            item: act.item,
            target: act.target,
            ..others(monster, act.actor)
        };
        self.first(world, &mut moment, Trigger::Act, cast, |program| {
            is_heard(&program.argument, &act.text)
        });
        if let Some(monster) = moment.here(world, monster) {
            world.take_seen(monster);
        }
    }

    /// Somebody gives gold to a monster. A monster with such a program gets it as an item.
    pub fn bribe<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        from: W::Character,
        amount: i32,
    ) {
        let mut moment = Moment::begins();
        let Some(here) = moment.here(world, monster) else {
            return;
        };
        if self.of(world, here, Trigger::Bribe).is_empty() {
            return;
        }
        let cast = Cast {
            item: world.heap_of_gold(here, amount),
            ..others(monster, Some(from))
        };
        self.first(world, &mut moment, Trigger::Bribe, cast, |program| {
            amount >= small_number(&program.argument)
        });
    }

    /// A monster has died. It stands up to do what its program says, and only with this death in
    /// hand: nobody else lets the dead do anything. It cries out behind it, which is up to the fight.
    pub fn death<W: World + ?Sized>(
        &self,
        world: &mut W,
        death: &DeathIn<W>,
        killer: Option<W::Character>,
    ) {
        let mut moment = Moment::begins();
        let who = world.who_died(death);
        if let Some(here) = moment.here(world, who)
            && !self.of(world, here, Trigger::Death).is_empty()
        {
            world.rises(death);
            let cast = Cast {
                death: Some(death),
                ..others(who, killer)
            };
            self.percent(world, &mut moment, Trigger::Death, cast);
        }
    }

    /// A monster comes into a room.
    pub fn entry<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        let mut moment = Moment::begins();
        self.percent(world, &mut moment, Trigger::Entry, others(monster, None));
    }

    /// A round of a fight.
    pub fn fight<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        enemy: Option<W::Character>,
    ) {
        let mut moment = Moment::begins();
        self.percent(world, &mut moment, Trigger::Fight, others(monster, enemy));
    }

    /// Somebody has given an item to a monster. The program must name all names of the item.
    pub fn give<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        from: W::Character,
        item: W::Item,
    ) {
        let mut moment = Moment::begins();
        let Some(here) = moment.here(world, item) else {
            return;
        };
        let name = world.text_of_item(here, ItemText::Name).to_vec();
        let cast = Cast {
            item: Some(item),
            ..others(monster, Some(from))
        };
        self.first(world, &mut moment, Trigger::Give, cast, |program| {
            contains(&program.argument, &name) || first_that_counts(&program.argument).0 == b"all"
        });
    }

    /// Somebody comes into the room.
    pub fn greet<W: World + ?Sized>(&self, world: &mut W, who: W::Character) {
        for_those_around(world, who, |world, moment, monster| {
            let (here, comes) = (moment.here(world, monster)?, moment.here(world, who)?);
            if monster == who || !world.is(here, Being::Monster) {
                return None;
            }
            let sees = world.can_see(here, comes);
            if world.enemy_of(here).is_some() || !world.is(here, Being::Awake) {
                return None;
            }
            // One that has both, and sees who comes, does not even ask for the other.
            let greets = sees && !self.of(world, here, Trigger::Greet).is_empty();
            let trigger = if greets {
                Trigger::Greet
            } else {
                Trigger::AllGreet
            };
            self.percent(world, moment, trigger, others(monster, Some(who)));
            Some(())
        });
    }

    /// A round of a fight, for monsters that do something when they are hurt.
    pub fn health<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        enemy: Option<W::Character>,
    ) {
        let mut moment = Moment::begins();
        let Some(here) = moment.here(world, monster) else {
            return;
        };
        let number = |what| world.number_of(here, what) as i32;
        let hit = number(CharacterNumber::Hit).wrapping_mul(100);
        let percent = hit.checked_div(number(CharacterNumber::MostHit));
        let cast = others(monster, enemy);
        self.first(world, &mut moment, Trigger::Health, cast, |program| {
            percent.is_some_and(|percent| percent < small_number(&program.argument))
        });
    }

    /// The turn of a monster, every few seconds.
    pub fn random<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        let mut moment = Moment::begins();
        self.percent(
            world,
            &mut moment,
            Trigger::Rand,
            others(monster, Some(monster)),
        );
    }

    /// Somebody says something in a room. A monster also hears itself.
    pub fn speech<W: World + ?Sized>(&self, world: &mut W, who: W::Character, said: &[u8]) {
        for_those_around(world, who, |world, moment, monster| {
            let cast = others(monster, Some(who));
            self.first(world, moment, Trigger::Speech, cast, |program| {
                is_heard(&program.argument, said)
            });
            Some(())
        });
    }

    /// Somebody casts a spell on a monster that is awake.
    pub fn spell<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        caster: W::Character,
        spell: i32,
    ) {
        let mut moment = Moment::begins();
        let Some(here) = moment.here(world, monster) else {
            return;
        };
        let is_awake = world.is(here, Being::Awake);
        if monster == caster || world.place_of(here) == NOWHERE || !is_awake {
            return;
        }
        let moment = &mut moment;
        self.each(
            world,
            moment,
            Trigger::Spell,
            others(monster, Some(caster)),
            |world, program| {
                let word = first_that_counts(&program.argument).0;
                Wanted::if_true(match &word[..] {
                    _ if small_number(&word) == spell => true,
                    b"all" => true,
                    b"offensive" => world.spell_is(spell, SpellKind::Offensive),
                    b"defensive" => !world.spell_is(spell, SpellKind::Offensive),
                    b"areafx" => world.spell_is(spell, SpellKind::OnAnArea),
                    b"heal" => world.spell_is(spell, SpellKind::Healing),
                    _ => false,
                })
            },
        );
    }

    /// An hour of the day begins. The hours go from 1 to 24.
    pub fn weather<W: World + ?Sized>(&self, world: &mut W, monster: W::Character, hour: i32) {
        let mut moment = Moment::begins();
        let place = moment.here(world, monster).map(|who| world.place_of(who));
        if place.is_none_or(|place| place == NOWHERE) {
            return;
        }
        let moment = &mut moment;
        self.each(
            world,
            moment,
            Trigger::Weather,
            others(monster, None),
            |_, program| {
                let word = first_that_counts(&program.argument).0;
                Wanted::if_true(match &word[..] {
                    _ if small_number(&word) == hour => true,
                    b"all" => true,
                    b"night" => hour == 20,
                    b"midnight" => hour == 24,
                    b"morning" => hour == 8,
                    b"noon" => hour == 12,
                    _ => false,
                })
            },
        );
    }
}

/// Whether a text has the words that a program waits for: `p some words` for these in a row, and
/// otherwise any one of the words.
fn is_heard(argument: &[u8], text: &[u8]) -> bool {
    let argument = crate::commands::without_space(argument).to_ascii_lowercase();
    let text = text.to_ascii_lowercase();
    // The search for one word begins where the one for the word before it ended, so not all of
    // them are found.
    let mut from = 0;
    if let [b'p', b' ', phrase @ ..] = &argument[..] {
        return is_in(phrase, &text, &mut from);
    }
    let mut rest = &argument[..];
    loop {
        let (word, behind) = first_that_counts(rest);
        if word.is_empty() {
            return false;
        }
        if is_in(&word, &text, &mut from) {
            return true;
        }
        rest = behind;
    }
}

/// Whether a word is in the text from `from` on, with a space or an end on both sides. The search
/// goes on one letter behind where it found the word last, and takes that for the beginning of a
/// word, too. `from` is then where the last one was found.
fn is_in(word: &[u8], text: &[u8], from: &mut usize) -> bool {
    for start in *from..=text.len() {
        if !text[start..].starts_with(word) {
            continue;
        }
        let begins = start == *from || text[start - 1] == b' ';
        let behind = text.get(start + word.len());
        if begins && matches!(behind, None | Some(b' ' | b'\n' | b'\r')) {
            return true;
        }
        *from = start + 1;
    }
    false
}
