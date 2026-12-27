//! Whoever is in the [`World`](crate::world::live::World) and types `cast` or `sing`: what
//! [`casting`](super::casting) asks about them is worked out from the world, and nobody else has to
//! say it. The spell then does what [`working`](super::working) has for it.

use rules::position::Position;

use super::casting::{Art, Caster, Page, Scene, Silence};
use super::target::Target;
use super::working::{Fate, Goal, Magic, Source, Working, is_god, reads, reads_the_line, work};
use crate::effects::change::On;
use crate::fight::Means;
use crate::skills::{Learning, Played, Skill, UserScene as _};
use crate::slot::Slot;
use crate::telling::{Line, Telling};
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, ItemTraits, World};
use crate::world::template::Effect;

/// The book that somebody holds.
fn book(world: &World, who: CharacterId) -> Option<ItemId> {
    let held = world.worn(who, Slot::Held)?;
    (world.item(held)?.kind == ItemKind::SpellBook.into()).then_some(held)
}

/// The spells in a book, each with the number of its page. How often a page can still be read is in
/// the value with the same number, so there are as many pages as values.
fn pages(book: &ItemTraits) -> impl Iterator<Item = (usize, Skill)> {
    let pages = book.effects.iter().take(book.values.len()).enumerate();
    pages.filter_map(|(place, page)| {
        let spell = Skill::from_number(i32::try_from(page.by).ok()?)?;
        page.is_on(On::Page).then_some((place, spell))
    })
}

/// A spell comes on the first free page of a book, where it can be read so often. False if there is none, or
/// it is no book: `can_inscribe` and `inscribe_book`.
pub(crate) fn writes_a_page(book: &mut ItemTraits, spell: Skill, often: i32) -> bool {
    let is_book = book.kind == ItemKind::SpellBook.into();
    let free = book.effects.iter().position(|page| page.is_on(On::Nothing));
    let Some(page) = free.filter(|page| is_book && *page < book.values.len()) else {
        return false;
    };
    book.effects[page] = Effect::new(On::Page, spell.number().into());
    book.values[page] = often;
    true
}

impl<S: Played> Scene for S {
    fn caster(&self) -> Option<Caster> {
        let me = self.player();
        let world = self.world();
        let is = world.character(me)?;
        let is_god = is_god(self, me);
        let affected = world.flags_of(me).unwrap_or_default().affected;
        let room = world.room_of(me).and_then(|room| world.room(room));
        let room = room.map(|room| room.flags).unwrap_or_default();
        let user = self.user();
        let book = book(world, me).and_then(|book| world.item(book));
        Some(Caster {
            is_god,
            learner: world.learner_of(me)?,
            has_skills: world.can_know(me),
            position: is.life().position().known().unwrap_or(Position::Dead),
            mana: user.mana,
            is_charmed: user.is_a_monsters && user.is_charmed,
            is_a_gods: user.is_a_gods,
            is_humanoid: is.is_humanoid(),
            hands_are_full: [Slot::Wielded, Slot::Held]
                .into_iter()
                .all(|hand| world.worn(me, hand).is_some()),
            pages: book.map_or(Vec::new(), |book| {
                pages(book).map(|(_, spell)| spell).collect()
            }),
            silence: if affected.has(AffectFlags::SILENCE) {
                Some(Silence::Theirs)
            } else if room.has(RoomFlags::SILENCE) && !is_god {
                Some(Silence::Around)
            } else {
                None
            },
            in_peace: user.in_peace,
        })
    }

    fn is_dead(&self, who: CharacterId) -> bool {
        let who = self.world().character(who);
        who.is_some_and(|who| who.life().position() == Position::Dead.into())
    }

    fn is_magic_free(&self) -> bool {
        let world = self.world();
        let room = world
            .room_of(self.player())
            .and_then(|room| world.room(room));
        room.is_some_and(|room| room.flags.has(RoomFlags::NO_MAGIC))
    }

    fn works(&mut self, art: Art, spell: Skill, on: Target, argument: &[u8]) {
        let me = self.player();
        let classes = self.world().classes_of(me).unwrap_or_default();
        let on = match on {
            Target::Character(who) => Some(Goal::Somebody(who)),
            Target::Item(what) => Some(Goal::Something(what)),
            Target::Word(word) => Some(Goal::Words(word)),
            // For whoever reads the line themselves: it is not said that they were looked for.
            Target::Nothing => reads_the_line(spell).then_some(Goal::Words(argument)),
        };
        goes_off(
            self,
            spell,
            classes.levels.of(classes.best_for_magic()),
            Source::Spell,
            on,
        );
        if let Some(Goal::Somebody(who)) = on
            && art == Art::Magic
            && [who, me]
                .into_iter()
                .all(|one| self.world().character(one).is_some())
        {
            self.notices(who, me, Means::Skill(spell));
        }
    }

    fn reads_page(&mut self, spell: Skill) {
        let me = self.player();
        let Some(book) = book(self.world(), me).and_then(|book| self.world_mut().item_mut(book))
        else {
            return;
        };
        let Some((place, _)) = pages(book).find(|(_, page)| *page == spell) else {
            return;
        };
        match Page(book.values[place]).read() {
            Some(Page(left)) => book.values[place] = left,
            None => {
                book.values[place] = book.values[place].saturating_sub(1);
                book.effects[place] = Effect::new(On::Nothing, -1);
                reads(self, me, "The page goes blank.\n\r");
            }
        }
    }

    fn has_used(&mut self, spell: Skill) {
        let me = self.player();
        let Some(learner) = self.world().learner_of(me) else {
            return;
        };
        let learned = self.world().learned_of(me, spell);
        if let Learning::Improved(now) = spell.learn(learned, &learner, self.random()) {
            self.world_mut().teach(me, spell, now);
            let text = format!("$CrYou have improved in {}!$CN\n\r", spell.terms().name);
            self.tell(me, Line::Colored(text.as_bytes()));
        }
    }
}

/// What a monster does of its own, as strong as it is.
pub(crate) fn of_a_monster(
    world: &World,
    monster: CharacterId,
    spell: Skill,
    on: CharacterId,
) -> Working<'static> {
    at_level(monster, spell, on, world.level_of(monster))
}

fn at_level(monster: CharacterId, spell: Skill, on: CharacterId, level: u8) -> Working<'static> {
    Working {
        spell,
        level,
        source: Source::Spell,
        caster: monster,
        on: Some(Goal::Somebody(on)),
    }
}

/// A monster casts because its procedure says so. Nobody asks whether it knows the spell, speaks, stands or is
/// in a place without magic, and it costs nothing here: the server leaves all of that to the procedures.
pub(crate) fn monster_casts(
    stage: &mut impl Magic,
    monster: CharacterId,
    spell: Skill,
    on: CharacterId,
) -> Fate {
    let level = stage.world().level_of(monster);
    monster_casts_at(stage, monster, spell, on, level)
}

/// Some procedures name a fixed strength, even for somebody in the
/// shape of that monster with quite a different level.
pub(crate) fn monster_casts_at(
    stage: &mut impl Magic,
    monster: CharacterId,
    spell: Skill,
    on: CharacterId,
    level: u8,
) -> Fate {
    work(stage, at_level(monster, spell, on, level))
}

/// A spell comes out of whoever plays, or out of something that they use.
pub(super) fn goes_off(
    stage: &mut impl Played,
    spell: Skill,
    level: u8,
    source: Source,
    on: Option<Goal>,
) {
    let working = Working {
        spell,
        level,
        source,
        caster: stage.player(),
        on,
    };
    // Whoever asks looks whether those are still there whom they need after it.
    let _: Fate = work(stage, working);
}
