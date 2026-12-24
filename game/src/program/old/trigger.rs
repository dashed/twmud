//! What starts a program of the older language: the triggers in `mobprog.c`.

use std::collections::BTreeMap;

use rules::position::Position;

use super::super::running::Running;
use super::super::text::{first_word, small_number};
use super::super::trigger::{is_still_at, people_around};
use super::super::world::{Being, CharacterNumber, ItemText, NOWHERE, World};
use super::run::{Cast, Target, contains, run};
use super::{OldProgram, Problem};
use crate::world::number::MonsterNumber;
use crate::world::template::{self, Trigger};

/// The programs of all monsters in the older language, in the order in which the server looks at
/// them: the last in the file is the first.
pub(in super::super) type OldTrees = BTreeMap<MonsterNumber, Vec<OldProgram>>;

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

fn others<W: World + ?Sized>(monster: W::Character, actor: Option<W::Character>) -> Cast<W> {
    Cast {
        monster,
        actor,
        item: None,
        target: None,
    }
}

pub(in super::super) fn read_all(
    programs: &BTreeMap<MonsterNumber, Vec<template::OldProgram>>,
    problems: &mut Vec<Problem>,
) -> OldTrees {
    let mut read = |program| {
        let (program, wrong) = OldProgram::read(program);
        problems.extend(wrong);
        program
    };
    let programs = programs.iter();
    let programs = programs.map(|(monster, programs)| {
        let programs = programs.iter().map(&mut read).collect();
        (*monster, programs)
    });
    programs.collect()
}

impl<'a> OldPrograms<'a> {
    pub fn iter(self) -> impl Iterator<Item = (MonsterNumber, &'a OldProgram)> {
        let programs = self.all.iter();
        programs.flat_map(|(monster, programs)| programs.iter().map(|program| (*monster, program)))
    }

    /// The programs of a monster for this trigger.
    fn of<W: World + ?Sized>(
        &self,
        world: &W,
        who: W::Character,
        trigger: Trigger,
    ) -> Vec<&'a OldProgram> {
        let number = world.number_of(who, CharacterNumber::Number);
        let programs = self.all.get(&MonsterNumber(number as i32));
        let programs = programs.map_or(&[][..], Vec::as_slice).iter();
        programs
            .filter(|program| program.trigger == trigger)
            .collect()
    }

    /// Runs the first program whose words somebody has said or done: `mprog_wordlist_check`.
    fn words<W: World + ?Sized>(
        &self,
        world: &mut W,
        trigger: Trigger,
        text: &[u8],
        cast: Cast<W>,
    ) {
        let mut programs = self.of(world, cast.monster, trigger).into_iter();
        if let Some(program) = programs.find(|program| is_heard(&program.argument, text)) {
            run(world, self.running, program, cast);
        }
    }

    /// Runs programs by the percentage in their head: `mprog_percent_check`. Those who greet, and
    /// those who do something from time to time, can do more than one thing at once.
    fn percent<W: World + ?Sized>(
        &self,
        world: &mut W,
        trigger: Trigger,
        monster: W::Character,
        actor: Option<W::Character>,
    ) {
        let one_is_enough = !matches!(trigger, Trigger::Greet | Trigger::AllGreet | Trigger::Rand);
        for program in self.of(world, monster, trigger) {
            let there = |who| world.has_character(who);
            if !there(monster) || !actor.is_none_or(there) {
                return;
            }
            if world.number(1, 100) < small_number(&program.argument) {
                run(world, self.running, program, others(monster, actor));
                if one_is_enough {
                    return;
                }
            }
        }
    }

    /// A monster sees something that somebody does. It acts on it later, in
    /// [`OldPrograms::react`], and only on the last thing that it saw.
    pub fn saw<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        act: Act<W::Character, W::Item>,
    ) {
        if world.is(monster, Being::Monster) && !self.of(world, monster, Trigger::Act).is_empty() {
            world.keep_seen(monster, act);
        }
    }

    /// A monster acts on what it saw. What it sees meanwhile, it forgets.
    pub fn react<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        let Some(act) = world.take_seen(monster) else {
            return;
        };
        let cast = Cast {
            monster,
            actor: act.actor,
            item: act.item,
            target: act.target,
        };
        self.words(world, Trigger::Act, &act.text, cast);
        if world.has_character(monster) {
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
        let programs = self.of(world, monster, Trigger::Bribe);
        if programs.is_empty() || !world.is(monster, Being::Monster) {
            return;
        }
        let item = world.heap_of_gold(monster, amount);
        let mut programs = programs.into_iter();
        if let Some(program) = programs.find(|program| amount >= small_number(&program.argument)) {
            let cast = Cast {
                item,
                ..others(monster, Some(from))
            };
            run(world, self.running, program, cast);
        }
    }

    /// Somebody dies. A monster stands up to do what its program says, and then cries out.
    pub fn death<W: World + ?Sized>(
        &self,
        world: &mut W,
        who: W::Character,
        killer: Option<W::Character>,
    ) {
        let programs = self.of(world, who, Trigger::Death);
        if world.is(who, Being::Monster) && !programs.is_empty() {
            world.stand_up(who);
            self.percent(world, Trigger::Death, who, killer);
        }
        if world.has_character(who) {
            world.cry_out(who);
        }
    }

    /// A monster comes into a room.
    pub fn entry<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        if world.is(monster, Being::Monster) {
            self.percent(world, Trigger::Entry, monster, None);
        }
    }

    /// A round of a fight.
    pub fn fight<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        enemy: Option<W::Character>,
    ) {
        if world.is(monster, Being::Monster) {
            self.percent(world, Trigger::Fight, monster, enemy);
        }
    }

    /// Somebody has given an item to a monster. The program must name all names of the item.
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
        let name = world.text_of_item(item, ItemText::Name);
        let wanted = |program: &&OldProgram| {
            contains(&program.argument, name) || first_word(&program.argument).0 == b"all"
        };
        let mut programs = self.of(world, monster, Trigger::Give).into_iter();
        if let Some(program) = programs.find(wanted) {
            let cast = Cast {
                item: Some(item),
                ..others(monster, Some(from))
            };
            run(world, self.running, program, cast);
        }
    }

    /// Somebody comes into the room.
    pub fn greet<W: World + ?Sized>(&self, world: &mut W, who: W::Character) {
        let place = world.place_of(who);
        for monster in people_around(world, who) {
            if !world.has_character(who) {
                return;
            }
            let is_other = is_still_at(world, monster, place)
                && world.is(monster, Being::Monster)
                && monster != who;
            if !is_other {
                continue;
            }
            let sees = world.can_see(monster, who);
            if world.enemy_of(monster).is_some() || !world.is(monster, Being::Awake) {
                continue;
            }
            // One that has both, and sees who comes, does not even ask for the other.
            let greets = sees && !self.of(world, monster, Trigger::Greet).is_empty();
            let trigger = if greets {
                Trigger::Greet
            } else {
                Trigger::AllGreet
            };
            self.percent(world, trigger, monster, Some(who));
        }
    }

    /// A round of a fight, for monsters that do something when they are hurt.
    pub fn health<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        enemy: Option<W::Character>,
    ) {
        if !world.is(monster, Being::Monster) {
            return;
        }
        let number = |what| world.number_of(monster, what) as i32;
        let hit = number(CharacterNumber::Hit).wrapping_mul(100);
        let percent = hit.checked_div(number(CharacterNumber::MostHit));
        let is_hurt = |program: &&OldProgram| {
            percent.is_some_and(|percent| percent < small_number(&program.argument))
        };
        let mut programs = self.of(world, monster, Trigger::Health).into_iter();
        if let Some(program) = programs.find(is_hurt) {
            run(world, self.running, program, others(monster, enemy));
        }
    }

    /// The turn of a monster, every few seconds.
    pub fn random<W: World + ?Sized>(&self, world: &mut W, monster: W::Character) {
        self.percent(world, Trigger::Rand, monster, Some(monster));
    }

    /// Somebody says something in a room. A monster also hears itself.
    pub fn speech<W: World + ?Sized>(&self, world: &mut W, who: W::Character, said: &[u8]) {
        let place = world.place_of(who);
        for monster in people_around(world, who) {
            if !world.has_character(who) {
                return;
            }
            if is_still_at(world, monster, place) && world.is(monster, Being::Monster) {
                self.words(world, Trigger::Speech, said, others(monster, Some(who)));
            }
        }
    }

    /// Somebody casts a spell on a monster that sleeps, rests or is worse off.
    pub fn spell<W: World + ?Sized>(
        &self,
        world: &mut W,
        monster: W::Character,
        caster: W::Character,
        spell: i32,
    ) {
        let position = world.number_of(monster, CharacterNumber::Position);
        if monster == caster
            || world.place_of(monster) == NOWHERE
            || position >= Position::Sitting as i64
            || !world.is(monster, Being::Monster)
        {
            return;
        }
        for program in self.of(world, monster, Trigger::Spell) {
            if !world.has_character(monster) || !world.has_character(caster) {
                return;
            }
            let word = first_word(&program.argument).0;
            let is_meant = match &word[..] {
                _ if small_number(&word) == spell => true,
                b"all" => true,
                b"offensive" => world.spell_is(spell, SpellKind::Offensive),
                b"defensive" => !world.spell_is(spell, SpellKind::Offensive),
                b"areafx" => world.spell_is(spell, SpellKind::OnAnArea),
                b"heal" => world.spell_is(spell, SpellKind::Healing),
                _ => false,
            };
            if is_meant {
                run(world, self.running, program, others(monster, Some(caster)));
            }
        }
    }

    /// An hour of the day begins. The hours go from 1 to 24.
    pub fn weather<W: World + ?Sized>(&self, world: &mut W, monster: W::Character, hour: i32) {
        if world.place_of(monster) == NOWHERE || !world.is(monster, Being::Monster) {
            return;
        }
        for program in self.of(world, monster, Trigger::Weather) {
            if !world.has_character(monster) {
                return;
            }
            let word = first_word(&program.argument).0;
            let is_meant = match &word[..] {
                _ if small_number(&word) == hour => true,
                b"all" => true,
                b"night" => hour == 20,
                b"midnight" => hour == 24,
                b"morning" => hour == 8,
                b"noon" => hour == 12,
                _ => false,
            };
            if is_meant {
                run(world, self.running, program, others(monster, None));
            }
        }
    }
}

/// Whether a text has the words that a program waits for: `p some words` for these in a row, and
/// otherwise any one of the words.
fn is_heard(argument: &[u8], text: &[u8]) -> bool {
    let argument = super::super::text::without_space(argument).to_ascii_lowercase();
    let text = text.to_ascii_lowercase();
    // The search for one word begins where the one for the word before it ended, so not all of
    // them are found.
    let mut from = 0;
    if let [b'p', b' ', phrase @ ..] = &argument[..] {
        return is_in(phrase, &text, &mut from);
    }
    let mut rest = &argument[..];
    loop {
        let (word, behind) = first_word(rest);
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
