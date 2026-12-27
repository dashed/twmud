//! Whoever is in the [`World`](crate::world::live::World) and types a command for a skill: what the
//! rules ask about them is worked out from the world, and nobody else has to say it.

use super::chance::Known;
use super::contest::Contest;
use super::table::Skill;
use super::using::{Able, Scene, User};
use crate::commands::{BETRAYED, Whose};
use crate::effects::change::Flags;
use crate::find::{People, Things, Wanted, item, person};
use crate::sight::is_immortal;
use crate::spells::target::{Aim, Around, Target, Where};
use crate::spells::working::Magic;
use crate::telling::{Act, Telling, To};
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags};
use crate::world::live::{CharacterId, World};

impl Able<'_> {
    /// A contest against oneself, with no modifiers: `SkillChance(ch, ch, 100, 0, 0, skill)`.
    pub(super) fn on_own(&self, stage: &mut impl Played) -> bool {
        const ODDS: Contest = Contest {
            between_equals: 100,
            counts: &[],
            armor: false,
            against: Immunities(0),
        };
        let me = stage.player();
        let world = stage.world();
        let Some(one) = world.contender(me) else {
            return false;
        };
        let chance = ODDS.chance(world.chance_of(me, self.skill()), &one, Some(&one));
        chance.comes(stage.random())
    }
}

impl User {
    /// What the world knows of whoever wants to use a skill. `own` is the one whose rights count: a god
    /// who is in them, say.
    pub fn of(world: &World, who: CharacterId, own: CharacterId) -> User {
        let is = world.character(who);
        let flags = world.flags_of(who).unwrap_or_default();
        let is_a_god = |one| is_immortal(one, &world.rank(own));
        User {
            is_charmed: flags.affected.has(AffectFlags::CHARM),
            is_a_gods: own != who && world.character(own).is_some_and(is_a_god),
            is_a_monsters: is.is_none_or(|is| is.player().is_none()),
            classes: world.classes_of(who).unwrap_or_default(),
            mana: is.map_or(0, |is| is.energy().mana().into()),
            in_peace: world.is_peaceful_around(who),
        }
    }
}

/// What the world does not know about whoever types.
pub trait Played: Magic {
    /// Who does the line.
    fn player(&self) -> CharacterId;

    /// Whose line it is.
    fn whose(&self) -> Whose;

    /// See this room as though standing there, without leaving or moving.
    fn looks_into(&mut self, room: crate::world::live::RoomId);

    /// One step for whoever was pushed, without followers. The way can still be barred.
    fn pushed(&mut self, who: CharacterId, way: crate::world::number::Direction);

    /// What they do shows where they hide: they do not any more, whatever helped them to it.
    /// `game::commands` says when, for [`Scene::betray`](crate::commands::Scene::betray).
    fn come_out(&mut self)
    where
        Self: Sized,
    {
        let me = self.player();
        if let Some(mut effects) = self.world_mut().effects_mut(me) {
            effects.clear(Flags::affected(AffectFlags::HIDE));
        }
        for (text, to) in BETRAYED.into_iter().zip([To::Actor, To::Room]) {
            let act = Act {
                hidden: true,
                ..Act::new(text, me)
            };
            self.act(&act, to);
        }
    }
}

impl<S: Played> Around for S {
    fn find(&self, name: &[u8], place: Where) -> Option<Target<'static>> {
        let me = self.player();
        let wanted = || Wanted::read(name);
        let one = |among| person(self, me, wanted(), among).map(Target::Character);
        let thing = |among| item(self, me, wanted(), among).map(Target::Item);
        match place {
            Where::Here => one(People::Here),
            Where::Anywhere => one(People::HereOrInTheWorld),
            Where::Carried => thing(Things::Carried),
            Where::OnTheFloor => thing(Things::OnTheFloor),
            Where::Worn => thing(Things::Worn),
        }
    }

    fn myself(&self) -> CharacterId {
        self.player()
    }

    fn enemy(&self) -> Option<CharacterId> {
        self.world().opponent(self.player())
    }

    fn aim(&self, at: CharacterId) -> Aim {
        let me = self.player();
        let world = self.world();
        let power = |who: CharacterId| {
            let rank = world.rank(who);
            let one = world.character(who);
            one.filter(|one| is_immortal(one, &rank))
                .map(|_| rank.trust)
        };
        let flags = world.character(at).map(|at| at.traits().flags);
        Aim {
            attackers: world.attackers(at).count() as i32,
            is_fair_game: world.may_attack(me, at).is_ok(),
            // None is less than any power of a god.
            is_a_greater_god: power(at).is_some() && power(at) >= power(me),
            is_liquid: flags.is_some_and(|flags| flags.has(MonsterFlags::LIQUID)),
            is_the_master: world.obeys(me) == Some(at),
        }
    }
}

impl<S: Played> Scene for S {
    fn user(&self) -> User {
        let me = self.player();
        let world = self.world();
        User::of(world, me, self.whose().counts(me, world.who_is(me)))
    }

    fn known(&self, skill: Skill) -> Known {
        Known(self.world().skill_of(self.player(), skill).unwrap_or(0))
    }

    fn waits(&mut self, pulses: u32) {
        let me = self.player();
        self.world_mut().holds_back(me, pulses);
    }

    fn takes_mana(&mut self, mana: i32) {
        let me = self.player();
        self.world_mut().pay_mana(me, mana);
    }
}
