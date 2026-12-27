//! What magic makes of a monster that it has just called, and a god of a copy. It has a power of its own,
//! by whoever called it, or by the one that it is like, and what makes it like others of its kind is no
//! more than how it begins.

use super::super::{CharacterId, World};
use super::{About, Causes, Energy, Life, OwnFlags, Who};
use crate::class::{Class, ClassSet, Levels};
use crate::effects::change::Change;
use crate::effects::numbers::Numbers;
use crate::effects::race;
use crate::world::code::Coded;
use crate::world::text::Text;
use rules::position::Position;

/// The highest level that magic gives to a monster: `MAX_MORT`.
const HIGHEST: u8 = 125;

/// All that is another than its kind has it. It has no mana in any case.
#[derive(Clone, Debug, Default)]
pub struct Build {
    /// As a warrior, and 125 at most.
    pub level: u8,
    /// The phantasm also gets the class itself.
    pub is_warrior: bool,
    /// The most that it can have, and how many it has.
    pub hit_points: Option<[i32; 2]>,
    pub strikes: Option<Strikes>,
    /// No man and no woman either.
    pub is_undead: bool,
    /// What stands in the room where it is.
    pub looks: Option<Text>,
    /// What it has in it for good, as if it wore the things.
    pub has_in_it: Vec<Change>,
}

/// How hard it strikes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strikes {
    /// How much more often than others it hits, and how much more it hurts.
    pub hits: i16,
    pub hurts: i16,
    /// How many dice it throws for its bare hands, and how many sides each has.
    pub dice: i8,
    pub sides: i8,
    /// In a round.
    pub blows: i16,
}

impl World {
    /// A monster that was dead lives again. It lies there stunned, with one hit point, no mana and no
    /// gold, and nobody learns anything from it any more. Nothing happens to a player, in whatever
    /// shape.
    pub fn comes_to_life(&mut self, monster: CharacterId) {
        let who = self.characters.get_mut(monster);
        let Some(who) = who.filter(|who| matches!(who.who, Who::Monster(_))) else {
            return;
        };
        who.energy = Energy::new(0, who.energy.movement());
        who.life = Life::new(1, Position::Stunned.into(), 0, who.life.levels());
        self.loses_all_gold(monster);
    }

    /// A monster is like this from now on. Nothing happens to a player, in whatever shape.
    pub fn builds(&mut self, monster: CharacterId, build: Build) {
        let who = self.characters.get_mut(monster);
        let Some(who) = who.filter(|who| matches!(who.who, Who::Monster(_))) else {
            return;
        };
        who.energy = Energy::new(0, who.energy.movement());
        let levels = Levels::one(Class::Warrior, build.level.min(HIGHEST));
        let mut own = *who.causes.own();
        let has = match build.hit_points {
            Some([most, has]) => {
                own.most_hit_points = most;
                has
            }
            None => who.life.hit_points(),
        };
        if let Some(strikes) = build.strikes {
            (own.hit_bonus, own.damage_bonus) = (strikes.hits, strikes.hurts);
            (own.dice, own.sides) = (strikes.dice, strikes.sides);
            who.traits.attacks = strikes.blows;
        }
        if build.is_undead {
            who.traits.race = race::UNDEAD;
            own.sex = 0;
        }
        if let Some(looks) = build.looks {
            who.about.long_description = Some(looks);
        }
        let up: Coded<Position> = who.life.position();
        who.life = Life::new(has, up, who.life.experience(), levels);
        let flags = who.own_flags().with_all(&build.has_in_it);
        let effects = who.causes.effects().clone();
        let own = own.changed(&build.has_in_it);
        who.causes = Causes::new(own, OwnFlags::OfRecord(flags), effects);
        if build.is_warrior {
            self.has_classes(monster, ClassSet::of(Class::Warrior));
        }
    }

    /// A new monster is as strong as this one is now, with all that it wears and is under, looks like it and
    /// has the same names: `do_dup`. It has none of that itself, and what it is besides comes from its kind.
    /// Nothing happens to a player, in whatever shape, nor is anybody like one.
    pub(crate) fn resembles(&mut self, new: CharacterId, of: CharacterId) {
        let (Some(like), Some(is)) = (self.numbers_of(of), self.characters.get(of)) else {
            return;
        };
        let Who::Monster(monster) = &is.who else {
            return;
        };
        let (name, looks, life, energy) =
            (monster.name.clone(), is.about.clone(), is.life, is.energy);
        let Some(new) = self.characters.get_mut(new) else {
            return;
        };
        let Who::Monster(monster) = &mut new.who else {
            return;
        };
        monster.name = name;
        new.about = About {
            sounds: new.about.sounds.take(),
            ..looks
        };
        let own = Numbers {
            most_hit_points: like.most_hit_points,
            more_mana: like.more_mana,
            more_movement: like.more_movement,
            armor: like.armor,
            hit_bonus: like.hit_bonus,
            damage_bonus: like.damage_bonus,
            dice: like.dice,
            sides: like.sides,
            ..*new.causes.own()
        };
        let (flags, effects) = (new.own_flags(), new.causes.effects().clone());
        new.causes = Causes::new(own, OwnFlags::OfRecord(flags), effects);
        new.energy = energy;
        let up = new.life.position();
        new.life = Life::new(life.hit_points(), up, life.experience(), life.levels());
    }
}
