//! What makes somebody what they are like: their own numbers and flags, what they are under, and
//! what they wear. What counts in play is worked out from these each time, so it is always what
//! they say. Only here is anything of that written.

use rules::abilities::CutAbilities;

use super::super::begun::Begun;
use super::super::{Built, CharacterId, ItemId, Place, World};
use crate::effects::change::{Change, Flags, On};
use crate::effects::cuts::{self, Disguise, Dispelling, Dispels};
use crate::effects::lasting::{Caster, Effect, Form, Hands, Joining, Lasts, Over};
use crate::effects::numbers::Numbers;
use crate::effects::race;
use crate::effects::worn::worn;
use crate::effects::{Besides, EffectId, Effects};
use crate::skills::Skill;
use crate::slot::Slot;
use crate::world::code::ItemKind;
use crate::world::flags::{AffectFlags, MonsterFlags};

#[cfg(kani)]
mod proofs;

/// The palm reader takes this many hit points and as many off the limit as leave one.
const EYE: i32 = 10;

fn after_eye(mut seen: Numbers) -> Numbers {
    seen.most_hit_points = seen.most_hit_points.saturating_sub(EYE).max(1);
    seen
}

/// What somebody has of their own, and what they are under. What they wear is in the
/// [`World`](super::World).
///
/// Nobody else can write their own numbers, or what they are under but through [`EffectsMut`]:
///
/// ```compile_fail,E0616
/// use game::{effects::numbers::Numbers, world::live::Causes};
/// fn grow(causes: &mut Causes, own: Numbers) {
///     causes.own = own;
/// }
/// ```
/// ```compile_fail,E0596
/// use game::{effects::EffectId, world::live::Causes};
/// fn end(causes: &mut Causes, id: EffectId) {
///     causes.effects().end(id);
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Causes {
    own: Numbers,
    own_flags: OwnFlags,
    effects: Effects,
}

/// Where the flags of somebody come from that no effect and no item gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnFlags {
    /// From the race that they have, whichever that is by now: every player.
    OfRace,
    /// From the record of a monster, whatever its race is.
    OfRecord(Flags),
}

impl Causes {
    pub fn new(own: Numbers, own_flags: OwnFlags, effects: Effects) -> Causes {
        Causes {
            own,
            own_flags,
            effects,
        }
    }

    /// Their own numbers, without anything that lasts for a while only, and without what a player
    /// has trained: see [`Hands`](super::player::Hands).
    pub fn own(&self) -> &Numbers {
        &self.own
    }

    /// For the files around this one, which say what changes somebody for good.
    pub(super) fn own_mut(&mut self) -> &mut Numbers {
        &mut self.own
    }

    /// Whether their flags come with their race, as those of every player do.
    pub(super) fn are_flags_of_race(&self) -> bool {
        self.own_flags == OwnFlags::OfRace
    }

    /// See [`Effects::is_born_with`].
    pub(super) fn is_born_with(&mut self, had: Flags, has: Flags) {
        self.effects.is_born_with(had, has);
    }

    /// The flags of somebody of this race without any effect or item.
    pub(super) fn own_flags(&self, race: i16) -> Flags {
        match self.own_flags {
            OwnFlags::OfRace => race::flags(race),
            OwnFlags::OfRecord(flags) => flags,
        }
    }

    pub fn effects(&self) -> &Effects {
        &self.effects
    }

    /// The weapons that they have made of their hands, for as long as that lasts: `bare_hands` in
    /// handler.c.
    pub fn hands(&self) -> Option<Hands> {
        let mut all = self.effects.list().iter();
        all.find_map(|(_, effect)| match effect.lasts {
            Lasts::Mana {
                form: Form::Hands(hands),
                ..
            } => Some(hands),
            _ => None,
        })
    }
}

/// Flags that a skill, a spell or a program can set by itself: all but those to be charmed and to be
/// in a group. These two say something of whoever they follow, so [`World::charm`] and
/// [`World::take_in`] alone set them, and who has some of both kinds has to say what becomes of each:
///
/// ```
/// use game::effects::change::Flags;
/// use game::world::flags::AffectFlags;
/// use game::world::live::{EffectsMut, Unbound};
/// fn hide(effects: &mut EffectsMut) {
///     let (flags, bonds) = Unbound::split(Flags::affected(AffectFlags::HIDE));
///     assert_eq!(bonds, AffectFlags::default());
///     effects.set(flags);
/// }
/// ```
/// ```compile_fail,E0308
/// use game::effects::change::Flags;
/// use game::world::flags::AffectFlags;
/// use game::world::live::EffectsMut;
/// fn charm(effects: &mut EffectsMut) {
///     effects.set(Flags::affected(AffectFlags::CHARM));
/// }
/// ```
/// ```compile_fail,E0423
/// use game::effects::change::Flags;
/// use game::world::live::Unbound;
/// fn any(flags: Flags) -> Unbound {
///     Unbound(flags)
/// }
/// ```
///
/// A program that sets all flags of somebody leaves the two as they are, and the log says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unbound(Flags);

impl Unbound {
    /// The two others.
    pub const OWNED: [(AffectFlags, &'static str); 2] =
        [(AffectFlags::CHARM, "charm"), (AffectFlags::GROUP, "group")];

    /// Those that anything can set, and which there are of the two others.
    #[must_use]
    pub const fn split(flags: Flags) -> (Unbound, AffectFlags) {
        let [(charm, _), (group, _)] = Unbound::OWNED;
        let both = charm.0 | group.0;
        let affected = flags.affected.0;
        let free = Flags {
            affected: AffectFlags(affected & !both),
            ..flags
        };
        (Unbound(free), AffectFlags(affected & both))
    }

    /// Those of the two words of affections that `others` have not.
    #[must_use]
    pub fn without(self, others: Unbound) -> Flags {
        Flags {
            affected: self.0.affected.without(others.0.affected),
            more: self.0.more.without(others.0.more),
            ..Flags::NONE
        }
    }
}

impl From<Unbound> for Flags {
    fn from(Unbound(flags): Unbound) -> Flags {
        flags
    }
}

/// Changes what somebody is under. Whatever begins has its timer: the world sees to that.
#[derive(Debug)]
pub struct EffectsMut<'a> {
    who: CharacterId,
    causes: &'a mut Causes,
    begun: &'a mut Begun,
    own: Flags,
    worn: Vec<Change>,
    /// Every shape, and whose it is.
    shapes: Vec<(CharacterId, CharacterId)>,
}

impl World {
    /// All that the worn items change, each where it is worn.
    pub fn worn_changes(&self, character: CharacterId) -> Vec<Change> {
        let mut changes = Vec::new();
        for slot in Slot::ALL {
            let item = self.worn(character, slot).and_then(|item| self.item(item));
            if let Some(item) = item {
                changes.append(&mut worn(item, slot.number()));
            }
        }
        changes
    }

    /// So much mana and movement a monster has of its own from now on: `init_atts` in enginit.c. What is
    /// left of them stays.
    pub fn grants_energy(&mut self, monster: CharacterId, mana: i16, movement: i16) {
        let who = self.characters.get_mut(monster);
        if let Some(who) = who.filter(|who| !who.is_player()) {
            who.causes.own.more_mana = mana;
            who.causes.own.more_movement = movement;
        }
    }

    /// A new shape has this of its own.
    pub(in super::super) fn is_built(&mut self, shape: CharacterId, built: &Built) {
        if let Some(shape) = self.characters.get_mut(shape)
            && let super::Who::Shape(monster) = &mut shape.who
        {
            monster.plays = built.plays;
            shape.causes.own = built.numbers;
            shape.traits.race = built.race;
            shape.traits.flags = built.flags.with(MonsterFlags::POLYSELF);
            shape.traits.attacks = built.attacks;
        }
    }

    /// They are seen like this from now on, for good. The C++ server writes what is seen: whatever changes it
    /// at the moment counts in that already, and is taken off again when it ends.
    pub(super) fn is_seen_as(&mut self, who: CharacterId, now: Numbers) {
        let Some(was) = self.numbers_of(who) else {
            return;
        };
        let worn = self.worn_changes(who);
        if let Some(who) = self.characters.get_mut(who) {
            let changes = who.causes.effects.changes(&worn);
            who.causes.own = who.causes.own.seen_as(was, now, &changes);
        }
    }

    /// The curse changes what they have with their equipment and spells still on.
    pub(crate) fn feels_the_eye(&mut self, who: CharacterId) -> Option<super::Death> {
        let seen = self.numbers_of(who)?;
        self.is_seen_as(who, after_eye(seen));
        self.hurt(who, EYE)
    }

    /// Some of their constitution is gone for good, as after `clone`.
    pub fn weakens(&mut self, who: CharacterId) {
        if let Some(who) = self.characters.get_mut(who) {
            let constitution = &mut who.causes.own.constitution;
            *constitution = constitution.wrapping_sub(1);
        }
    }

    /// The flags that somebody has now. None if they are gone.
    pub fn flags_of(&self, character: CharacterId) -> Option<Flags> {
        let who = self.character(character)?;
        let worn = self.worn_changes(character);
        Some(who.causes.effects.flags(Besides {
            own: who.own_flags(),
            worn: &worn,
        }))
    }

    /// The flags that somebody would have with nothing on, and under nothing: those of their birth, and
    /// those that a skill, a spell or a program has set by itself. None if they are gone.
    pub fn bare_flags_of(&self, character: CharacterId) -> Option<Flags> {
        let who = self.character(character)?;
        let mut effects = who.causes.effects.clone();
        effects.end_all();
        Some(effects.flags(Besides {
            own: who.own_flags(),
            worn: &[],
        }))
    }

    /// The numbers of somebody now. None if they are gone.
    ///
    /// Their abilities are not cut yet to what their race can have. What asks how good somebody is
    /// at something wants [`World::abilities_of`].
    pub fn numbers_of(&self, character: CharacterId) -> Option<Numbers> {
        self.numbers_with(character, &self.worn_changes(character))
    }

    /// The same spells and other effects, after taking everything off.
    pub(in super::super) fn with_nothing_on(&self, character: CharacterId) -> Option<Numbers> {
        self.numbers_with(character, &[])
    }

    fn numbers_with(&self, character: CharacterId, worn: &[Change]) -> Option<Numbers> {
        let who = self.character(character)?;
        let own = match who.player() {
            Some(player) => player.hands.trained(who.causes.own),
            None => who.causes.own,
        };
        let changes = who.causes.effects.changes(worn);
        Some(own.changed(&changes))
    }

    /// The abilities of somebody as they count now. None if they are gone.
    pub fn abilities_of(&self, character: CharacterId) -> Option<CutAbilities> {
        let numbers = self.numbers_of(character)?;
        Some(CutAbilities::of(
            &numbers,
            self.character(character)?.limit(),
        ))
    }

    /// To change what somebody is under. None if they are gone.
    pub fn effects_mut(&mut self, character: CharacterId) -> Option<EffectsMut<'_>> {
        let (worn, shapes) = (self.worn_changes(character), self.shapes());
        let who = self.characters.get_mut(character)?;
        let own = who.own_flags();
        Some(EffectsMut {
            who: character,
            causes: &mut who.causes,
            begun: &mut self.begun,
            own,
            worn,
            shapes,
        })
    }

    /// Of the flags in the first word of the server they have only what they are born with, whatever a
    /// skill or a program has set or taken away: `flags_by_birth` in db.player.c. Nothing is worn.
    pub(super) fn is_as_born(&mut self, character: CharacterId) {
        let (Some(has), Some(who)) = (self.flags_of(character), self.characters.get_mut(character))
        else {
            return;
        };
        let own = who.own_flags();
        let has = has.affected;
        who.causes
            .effects
            .clear(Flags::affected(has.without(own.affected)));
        who.causes.effects.set(Flags {
            affected: own.affected.without(has),
            more: own.more,
            ..Flags::default()
        });
    }

    /// All that somebody is under goes along into another body, and is before all that this one was
    /// under: `trans_affects` in magicutils.c. The forms of a shifter go along, too: `shifter_normalize`
    /// only takes the kind of blows back that they gave. What each was called, and is called now.
    pub(in super::super) fn effects_go_along(
        &mut self,
        from: CharacterId,
        to: CharacterId,
    ) -> Vec<(EffectId, EffectId)> {
        let Some(from) = self.characters.get_mut(from) else {
            return Vec::new();
        };
        let effects = &mut from.causes.effects;
        let all: Vec<_> = effects.list().iter().rev().copied().collect();
        effects.end_all();
        let Some(to) = self.characters.get_mut(to) else {
            return Vec::new();
        };
        let named = |(id, effect)| (id, to.causes.effects.begin(effect));
        all.into_iter().map(named).collect()
    }

    /// An item is put on: whoever wears it has the flags that it gives.
    pub(in super::super) fn gives_flags(&mut self, item: ItemId, place: Place) {
        let Place::Worn(who, slot) = place else {
            return;
        };
        if let (Some(item), Some(who)) = (self.things.get(item), self.characters.get_mut(who)) {
            who.causes.effects.put_on(&worn(item, slot.number()));
        }
    }

    /// An item is put on: if it is a weapon, and whoever wears it a monster, their own strength is
    /// what they need for it from now on, whatever it was, and stays so when the weapon goes. Nobody
    /// who plays gets any: `raw_equip` in db.relate.c.
    pub(in super::super) fn gives_strength(&mut self, item: ItemId, place: Place) {
        let Place::Worn(who, _) = place else {
            return;
        };
        let is_weapon = self
            .item(item)
            .is_some_and(|item| item.kind.known() == Some(ItemKind::Weapon));
        let is_monster = self.character(who).is_some_and(|who| !who.is_player());
        if !is_weapon || !is_monster {
            return;
        }
        let (weight, worn) = (self.weight(item), self.worn_changes(who));
        if let Some(who) = self.characters.get_mut(who) {
            let changes = who.causes.effects.changes(&worn);
            who.causes.own = who.causes.own.armed(weight, &changes);
        }
    }

    /// The payer is the one who owes the mana each hour. A shape pays for its
    /// player. A borrowed monster pays only for itself.
    #[must_use]
    pub(crate) fn stops_paying(
        &mut self,
        who: CharacterId,
        target: CharacterId,
        spell: Option<Skill>,
    ) -> Vec<i16> {
        let owner = self.whose(who);
        if self.character(who).is_none() || self.has_theirs(owner) != who {
            return Vec::new();
        }
        let Some(target) = self.characters.get_mut(target) else {
            return Vec::new();
        };
        let of = spell.map(|spell| spell.number() as i16);
        target.causes.effects.stops_paying(owner, of)
    }

    /// They follow somebody now, but are not in that one's group, nor in one of their own, until
    /// they are taken into it: `add_follower` in spell_parser.c.
    pub(in super::super) fn leaves_group(&mut self, character: CharacterId) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.leave_group();
        }
    }

    /// They have this flag no more, whatever gives it.
    pub(in super::super) fn loses(&mut self, character: CharacterId, flag: AffectFlags) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.clear(Flags::affected(flag));
        }
    }

    /// They are charmed, or in a group. For [`World::charm`] and [`World::take_in`] alone, which know
    /// whether they follow whoever it is.
    pub(super) fn binds(&mut self, character: CharacterId, flag: AffectFlags) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.set(Flags::affected(flag));
        }
    }

    /// They follow nobody any more, so nobody has charmed them.
    pub(in super::super) fn free(&mut self, character: CharacterId) {
        if let Some(character) = self.characters.get_mut(character) {
            character.causes.effects.free();
        }
    }
}

/// Strips `CHARM` and `GROUP` bits from an effect's flag payload so only `World::charm` and
/// `World::take_in` can bind followers or groups (B11).
pub(super) fn unbound_effect(mut effect: Effect) -> Effect {
    let [(charm, _), (group, _)] = Unbound::OWNED;
    let bonds = (charm.0 | group.0).cast_signed();
    match On::of(effect.change.on) {
        On::Affected => effect.change.by &= !bonds,
        On::More | On::FlagsOfMore | On::Sex | On::Resistant | On::Immune | On::Susceptible => {}
        _ => effect.change.flags &= !bonds,
    }
    effect
}

impl EffectsMut<'_> {
    /// Begins an effect without allowing it to grant `CHARM` or `GROUP` directly.
    /// Only [`World::charm`] can install a charming effect; calling `begin_charm` from outside
    /// `world::live::character` does not compile:
    ///
    /// ```compile_fail,E0624
    /// use game::effects::lasting::Effect;
    /// use game::world::live::EffectsMut;
    /// fn sneak_charm(effects: &mut EffectsMut, effect: Effect) {
    ///     effects.begin_charm(effect);
    /// }
    /// ```
    pub fn begin(&mut self, effect: Effect) -> EffectId {
        let effect = self.of_its_caster(unbound_effect(effect));
        let id = self.causes.effects.begin(effect);
        self.waits(id)
    }

    /// Only [`World::charm`] in `company.rs` calls this after verifying and establishing following.
    pub(super) fn begin_charm(&mut self, effect: Effect) -> EffectId {
        let effect = self.of_its_caster(effect);
        let id = self.causes.effects.begin(effect);
        self.waits(id)
    }

    pub fn join(&mut self, effect: Effect, joining: Joining) -> EffectId {
        let effect = self.of_its_caster(unbound_effect(effect));
        let id = self.causes.effects.join(effect, joining);
        self.waits(id)
    }

    /// Conformance-only hook so C++ differential tests can recreate raw C++ `affected_by` /
    /// `affect_to_char` fixture states that production code refuses to construct.
    #[cfg(feature = "conformance")]
    pub fn begin_raw_for_conformance(&mut self, effect: Effect) -> EffectId {
        let effect = self.of_its_caster(effect);
        let id = self.causes.effects.begin(effect);
        self.waits(id)
    }

    /// Conformance-only hook mirroring C++ `affect_join` for differential effect-history tests.
    #[cfg(feature = "conformance")]
    pub fn join_raw_for_conformance(&mut self, effect: Effect, joining: Joining) -> EffectId {
        let effect = self.of_its_caster(effect);
        let id = self.causes.effects.join(effect, joining);
        self.waits(id)
    }

    /// Its hour or its round begins now.
    fn waits(&mut self, id: EffectId) -> EffectId {
        if let Some(effect) = self.causes.effects.get(id) {
            self.begun.effect(self.who, id, effect.due().pulses());
        }
        id
    }

    /// Whoever casts in another shape has cast it themselves, and still has when that shape is gone.
    fn of_its_caster(&self, effect: Effect) -> Effect {
        let own = |caster| {
            let mut shapes = self.shapes.iter();
            let is = shapes.find(|(shape, _)| Some(*shape) == caster);
            is.map(|(_, own)| *own).or(caster)
        };
        let caster = own(effect.caster);
        Effect { caster, ..effect }
    }

    pub fn end(&mut self, id: EffectId) -> bool {
        self.causes.effects.end(id)
    }

    pub fn end_all_of(&mut self, of: i16) {
        self.causes.effects.end_all_of(of);
    }

    pub fn end_all(&mut self) {
        self.causes.effects.end_all();
    }

    /// They were not in the game for so many seconds, which ends all if it was a day.
    pub fn was_away(&mut self, seconds: i64) {
        self.causes.effects.was_away(seconds);
    }

    /// See [`World::effect_is_due`], which knows who cast it.
    pub(in super::super) fn passes(
        &mut self,
        id: EffectId,
        caster: Option<Caster>,
        saves: bool,
    ) -> Option<Over<CharacterId>> {
        self.causes.effects.passes(id, caster, saves)
    }

    pub fn slap(&mut self) {
        self.causes.effects.slap();
    }

    /// A skill, a spell or a program sets flags.
    pub fn set(&mut self, Unbound(flags): Unbound) {
        self.causes.effects.set(flags);
    }

    pub fn clear(&mut self, flags: Flags) {
        self.causes.effects.clear(flags);
    }

    /// They were saved.
    pub fn saved(&mut self) {
        self.causes.effects.saved(&self.worn);
    }

    pub fn appear(&mut self) {
        cuts::appear(&mut self.causes.effects);
    }

    pub fn throw_off(&mut self, disguise: Disguise) -> bool {
        self.with(|effects, besides| cuts::throw_off(effects, besides, disguise))
    }

    pub fn wake_up(&mut self) {
        self.with(cuts::wake_up);
    }

    pub fn stop_meditating(&mut self) -> bool {
        self.with(cuts::stop_meditating)
    }

    pub fn calm_down(&mut self) -> bool {
        self.with(cuts::calm_down)
    }

    pub fn reveal(&mut self) -> bool {
        self.with(cuts::reveal)
    }

    /// What dispel magic tries next.
    pub fn next_dispelled(&mut self, dispelling: &mut Dispelling) -> Option<Dispels> {
        self.with(|effects, besides| dispelling.next(effects, besides))
    }

    pub fn dispel(&mut self, what: Dispels) {
        cuts::dispel(&mut self.causes.effects, what);
    }

    fn with<T>(&mut self, change: impl FnOnce(&mut Effects, Besides) -> T) -> T {
        let besides = Besides {
            own: self.own,
            worn: &self.worn,
        };
        change(&mut self.causes.effects, besides)
    }
}
