//! Of how much use something is that a monster can do, as it finds things now: englogic.c. Nothing is
//! drawn here, and nothing changes. This looks up what counts, and [`reckoning`](super::reckoning) says what
//! comes of the numbers.

use rules::position::Position;

use super::Scene;
use super::reckoning::{self, Fighter, Stab, Takes, when};
use crate::class::Class;
use crate::effects::change::Flags;
use crate::effects::race::UNDEAD;
use crate::following::has_place_for_more;
use crate::skills::{Contender, Skill, reaction, upper_hand};
use crate::spells::saving::{Saving, throw};
use crate::spells::working::{Around, is_around, is_under};
use crate::world::flags::{AffectFlags, Immunities, MonsterFlags, MoreAffectFlags};
use crate::world::live::{Character, CharacterId, Kind, Slot, World};

/// Against nothing in particular.
const NOTHING: Immunities = Immunities(0);

/// How much it is worth to `who` now. From 1 on it is of use. The server's tables name twenty things
/// that nobody judges, and no monster does one of them: here they are worth nothing.
pub fn worth(scene: &impl Scene, who: CharacterId, enemy: Option<CharacterId>, what: Skill) -> i32 {
    let world = scene.world();
    let Some(one) = Side::of(world, who) else {
        return 0;
    };
    let other = || Side::of(world, enemy?);
    let own = for_itself(scene, &one, what);
    own.unwrap_or_else(|| other().map_or(0, |other| against(scene, &one, &other, what)))
}

/// Whether there is a weapon in the hand of the enemy, and room to strike it away.
pub fn could_disarm(world: &World, who: CharacterId, enemy: CharacterId) -> bool {
    let sides = Side::of(world, who).zip(Side::of(world, enemy));
    sides.is_some_and(|(one, other)| reckoning::can_disarm(&one.fighter(), &other.fighter()))
}

/// None if it is not for the monster itself.
fn for_itself(scene: &impl Scene, one: &Side, what: Skill) -> Option<i32> {
    use Skill::*;
    let (has, most) = (one.is.life().hit_points(), scene.most(one.id).hit_points);
    let has_lost = |more_than| reckoning::has_lost(has, most, more_than);
    let stays = one.is.traits().flags.has(MonsterFlags::SENTINEL);
    let lacks = |flag| !one.flags.affected.has(flag);
    let shield = |flag| when(!one.flags.more.has(flag) && !one.is_under(what), 3);
    let ends = |spell| when(one.stands() && one.is_under(spell), 2);
    let is_seen = lacks(AffectFlags::INVISIBLE) && !one.is_under(Invisibility);
    let walks_loudly = one.stands() && lacks(AffectFlags::SNEAK);
    Some(match what {
        CureLight => when(has_lost(12), 1),
        CureSerious => when(has_lost(25), 2),
        CureCritic => when(has_lost(50), 2),
        Heal => when(has_lost(100), 3),
        LayHands => {
            let level = one.is.life().levels().of(Class::Paladin);
            reckoning::lay_hands(one.alignment(), level, most.saturating_sub(has))
        }
        RemovePoison => ends(Poison),
        RemoveCurse => ends(Curse),
        Sanctuary => {
            let is_open = lacks(AffectFlags::SANCTUARY) && !one.is_under(what);
            when(one.stands() && is_open, 3)
        }
        FireShield => when(lacks(AffectFlags::FIRESHIELD) && !one.is_under(what), 3),
        ElectricShield => shield(MoreAffectFlags::ELECSHIELD),
        ColdShield => shield(MoreAffectFlags::COLDSHIELD),
        PoisonShield => shield(MoreAffectFlags::POISONSHIELD),
        EnergyShield => shield(MoreAffectFlags::ENERGYSHIELD),
        VampireShield => shield(MoreAffectFlags::VAMPSHIELD),
        ManaShield => shield(MoreAffectFlags::MANASHIELD),
        MoveShield => shield(MoreAffectFlags::MOVESHIELD),
        AcidShield => shield(MoreAffectFlags::ACIDSHIELD),
        SpellShield => when(stays && !one.is_under(what), 3),
        Invisibility => when(one.stands() && is_seen, 2),
        Vanish => when(one.stands() && is_seen, 3),
        Sneak => when(walks_loudly, 3),
        Camouflage => {
            let is_wild = is_around(scene, one.id, Around::Wilderness);
            when(is_wild && walks_loudly, 3)
        }
        Hide => when(one.stands() && stays && lacks(AffectFlags::HIDE), 3),
        Berserk => {
            let energy = one.is.energy();
            let is_able = reckoning::can_rage(energy.mana(), energy.movement());
            let fights = one.world.opponent(one.id).is_some();
            when(fights && is_able && lacks(AffectFlags::BERSERK), 3)
        }
        IllusionaryShroud | Tolerance => 3,
        _ => return None,
    })
}

/// What is for the enemy.
fn against(scene: &impl Scene, one: &Side, other: &Side, what: Skill) -> i32 {
    use Skill::*;
    let outdoors = is_around(scene, one.id, Around::Outdoors);
    let wilderness = is_around(scene, one.id, Around::Wilderness);
    let rains = is_around(scene, one.id, Around::Rain);
    let harm = |kind| other.suffers(kind);
    let spell = |kind| other.falls_for(Saving::Spell, kind);
    let grip = || other.falls_for(Saving::Paralysis, Immunities::HOLD);
    let afresh = |worth| when(!other.is_under(what), worth);
    let (us, them) = (one.fighter(), other.fighter());
    let is_free = !other.flags.affected.has(AffectFlags::PARALYSIS);
    match what {
        AcidRain => harm(Immunities::ACID),
        ChillTouch | FrostCloud | IceStorm => harm(Immunities::COLD),
        BurningHands | Fireball | FireWind | LavaStorm => harm(Immunities::FIRE),
        ShockingGrasp | ChainElectrocution => harm(Immunities::ELEC),
        CallLightning => when(outdoors && rains, harm(Immunities::ELEC)),
        Implode | HarmfulTouch | Rupture | Disintegrate => harm(Immunities::ENERGY),
        VampyricTouch => harm(Immunities::DRAIN),
        Earthquake | WindStorm | Geyser => when(outdoors, 2),
        Thorn | Vine | CreepingDoom => when(wilderness, 2),
        // Whoever comes to help strikes with something blunt.
        PhantasmalKiller => {
            let leads = has_place_for_more(one.world, one.id);
            when(leads, harm(Immunities::BLUNT))
        }
        AnimalSummoning => {
            let leads = has_place_for_more(one.world, one.id);
            when(wilderness && leads, harm(Immunities::BLUNT))
        }

        EnergyDrain => spell(Immunities::DRAIN),
        Poison | PoisonGas => spell(Immunities::POISON),
        Electrocute | ElectricFire => spell(Immunities::ELEC),
        Flamestrike => spell(Immunities::FIRE),
        AcidBlast => spell(Immunities::ACID),
        Wither => spell(Immunities::ENERGY),
        Sleep => when(one.stands(), spell(Immunities::SLEEP)),
        Blindness | Curse | FaerieFire => afresh(spell(NOTHING)),
        Weakness => afresh(spell(Immunities::DRAIN)),
        Sunray => {
            let sees = !other.is_under(Blindness);
            when(outdoors && !scene.is_night() && sees, spell(NOTHING))
        }
        Paralyze => when(is_free, grip()),
        Web => {
            let movement = other.is.energy().movement();
            let is_quick = reckoning::is_quick(movement, scene.most(other.id).movement);
            when(is_quick, grip())
        }
        Fear => {
            let is_undead = other.is.traits().race == UNDEAD;
            let fears = reckoning::fears(us.level, them.level, is_undead);
            when(fears, spell(Immunities::HOLD))
        }
        DispelMagic => reckoning::dispel(us.level, them.level, other.is_warded()),

        Blast => 3,
        Backstab => reckoning::stab(&us, &them, one.stab(other)),
        Kick => reckoning::kick(&us, &them, other.contender.armor),
        Trip => reckoning::topple(&us, &them),
        Bash => {
            let has_shield = one.world.worn(one.id, Slot::Shield).is_some();
            when(has_shield, reckoning::topple(&us, &them))
        }
        Disarm => reckoning::disarm(&us, &them),
        Stun => {
            let movement = one.is.energy().movement();
            let takes = other.takes(Immunities::HOLD);
            when(is_free, reckoning::stun(&us, &them, takes, movement))
        }
        Thrust => one.outwits(Class::Ranger, other),
        WarCry => {
            let level = one.is.life().levels().of(Class::Paladin);
            let outwits = one.outwits(Class::Paladin, other);
            reckoning::frighten(one.alignment(), level, them.level, outwits)
        }
        _ => 0,
    }
}

/// The monster, or its enemy.
struct Side<'a> {
    world: &'a World,
    id: CharacterId,
    is: &'a Character,
    flags: Flags,
    contender: Contender,
    saving_throws: [i16; 5],
    /// How many fight them.
    attackers: usize,
}

impl Side<'_> {
    fn of(world: &World, id: CharacterId) -> Option<Side<'_>> {
        Some(Side {
            world,
            id,
            is: world.character(id)?,
            flags: world.flags_of(id)?,
            contender: world.contender(id)?,
            saving_throws: world.numbers_of(id)?.saving_throws,
            attackers: world.attackers(id).count(),
        })
    }

    /// Nobody does who fights.
    fn stands(&self) -> bool {
        self.is.life().position().is_above(Position::Fighting)
    }

    fn alignment(&self) -> i32 {
        self.is.traits().alignment
    }

    fn is_under(&self, spell: Skill) -> bool {
        is_under(self.world, self.id, spell)
    }

    fn fighter(&self) -> Fighter {
        Fighter {
            level: self.contender.level,
            reaction: reaction(&self.contender.abilities),
            attackers: self.attackers,
            rides: self.world.mount(self.id).is_some(),
            is_armed: self.world.worn(self.id, Slot::Wielded).is_some(),
        }
    }

    fn takes(&self, kind: Immunities) -> Takes {
        let immunity = self.flags.immunity;
        Takes {
            is_immune: immunity.immune.has(kind),
            resists: immunity.resistant.has(kind),
            is_susceptible: immunity.susceptible.has(kind),
        }
    }

    /// Whether there is something on them that [`Skill::DispelMagic`] is for.
    fn is_warded(&self) -> bool {
        use Skill::*;
        const WARDS: [Skill; 10] = [
            Sanctuary,
            FireShield,
            ElectricShield,
            ColdShield,
            PoisonShield,
            EnergyShield,
            VampireShield,
            ManaShield,
            MoveShield,
            AcidShield,
        ];
        let affected = self.flags.affected;
        affected.has(AffectFlags::SANCTUARY.with(AffectFlags::FIRESHIELD))
            || WARDS.into_iter().any(|ward| self.is_under(ward))
    }

    /// How much this kind of harm hurts them.
    fn suffers(&self, kind: Immunities) -> i32 {
        reckoning::harm(self.takes(kind))
    }

    /// How seldom they save themselves from this. The class counts for a player in their own body.
    fn falls_for(&self, saving: Saving, kind: Immunities) -> i32 {
        let mut throws = i32::from(self.saving_throws[saving as usize]);
        if self.is.kind() == Kind::Player {
            let classes = self.world.classes_of(self.id).unwrap_or_default();
            let class = classes.best_for_magic();
            throws += throw(class, classes.levels.of(class), saving);
        }
        reckoning::falls_for(self.takes(kind), throws)
    }

    fn stab(&self, other: &Side) -> Stab {
        let weapon = self.world.worn(self.id, Slot::Wielded);
        let weapon = weapon.and_then(|weapon| self.world.item(weapon));
        Stab {
            stands: self.stands(),
            fights: self.world.opponent(self.id).is_some(),
            weapon: weapon.map(|weapon| weapon.values[3]),
            they_are_huge: other.is.traits().flags.has(MonsterFlags::HUGE),
            they_are_immune: other.takes(Immunities::PIERCE).is_immune,
        }
    }

    /// How likely one of this class is to get the better of them.
    fn outwits(&self, class: Class, other: &Side) -> i32 {
        let level = self.is.life().levels().of(class);
        let hand = upper_hand(level, &self.contender, &other.contender);
        reckoning::outwit(hand, other.contender.abilities.dexterity())
    }
}
