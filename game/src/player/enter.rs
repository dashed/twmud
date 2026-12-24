//! From a save into the world: what `LoadChar` in recept.c and `read_player` in db.player.c do
//! around reading the file.

use std::collections::BTreeMap;

use rules::position::Position;

use crate::class;
use crate::effects::change::{Change, On};
use crate::effects::numbers::{Numbers, Strength};
use crate::effects::{Effects, Kept, race};
use crate::random::Random;
use crate::save::record::{Character as Saved, Conditions as SavedConditions, Skill};
use crate::save::{Effect, Holder, Items, LongText, Save, Skills, Writable};
use crate::slot::Slot;
use crate::world::code::{Code, Coded, ItemKind};
use crate::world::flags::{ItemFlags, MonsterFlags, WearFlags};
use crate::world::live::player::{
    Account, CLASSES, GuildRank, Hands, Home, Learned, Player, Rank, Settings,
};
use crate::world::live::{About, Causes, CharacterId, Conditions, Counting, Energy, ItemId, Life};
use crate::world::live::{Feelings, Money, Newcomer, Place, Traits, World};
use crate::world::text::Text;

use super::item;

/// What has to be known of the game to read a save. The C++ server has it in tables that it fills
/// at the start.
pub trait Lore {
    /// Nothing for a number that no spell and no skill has.
    fn skill(&self, number: usize) -> Option<SkillLore>;

    /// The best dexterity that a mortal of this race can have.
    fn most_dexterity(&self, race: i16) -> i8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillLore {
    /// No spell: it can be learned to 90 percent, and a spell to 95.
    pub is_skill: bool,
    /// The level from which each class can have it.
    pub levels: [u8; CLASSES],
}

/// Somebody who is in the world, though in no room yet, and what is not as it was in the save.
#[derive(Clone, Debug, PartialEq)]
#[must_use = "the next save has what the rules made of the last one"]
pub struct Entered {
    pub who: CharacterId,
    pub adjustments: Vec<Adjustment>,
}

/// What the rules of the game made of a value that a save has. It is what the next save has.
///
/// What every login does is not here: armor, saving throws and bonuses are worked out anew, and the
/// orders of the effects and of the items turn round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Adjustment {
    /// They knew more of it than anybody can, or it is not for their classes, or there is none.
    Skill { number: usize, was: u8, now: u8 },
    /// An effect was over.
    EffectOver { spell: i16 },
    /// A mortal had flags that are for gods.
    GodFlags,
    /// They had more trust than there is.
    Trust,
    /// There was no rule for their hit points.
    HitPointRule,
    /// They were dead or had no mana or movement left: 1 of it.
    Exhausted,
    /// A god has always 100,000 gold and nothing in the bank.
    GodGold,
    /// The class that lost a level at the last death does not exist.
    Death,
    /// An effect says what guild they seem to be in, which only an item does in the game. They are
    /// in none any more.
    Guild,
    /// An item cannot be worn where it was, and is carried.
    TakenOff(Slot),
    /// A weapon that shoots was marked as one to wield or hold.
    Shoots,
}

/// The save has the name of another character. The server would write the next one over theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnotherName;

/// `PLR_NOHASSLE`, `PLR_STEALTH` and `PLR_MASK` in structs.h.
const GOD_FLAGS: u32 = 1 << 5 | 1 << 6 | 1 << 13;
const MOST_TRUST: i8 = 10;
const GOLD_OF_A_GOD: i32 = 100_000;
/// `CLASS_MONK` and `CLASS_BARD`, who can have what is not for their classes.
const ANY_SKILL: u16 = 512 | 1024;
/// The kind of damage of a weapon that shoots.
const SHOOTS: i32 = 12;
/// `dex_app` in constants.c: what is added to the armor for a dexterity of 0 to 25.
const DODGING: [i16; 26] = [
    60, 50, 50, 40, 30, 20, 10, 0, 0, 0, 0, 0, 0, 0, 0, -5, -10, -15, -20, -25, -35, -45, -50, -50,
    -50, -50,
];
/// Of somebody without any.
const NO_ARMOR: i16 = 200;

/// Somebody logs in as `name` and comes into the world with all that they own. They are in no room.
///
/// The save is gone then. What is written after this is all that there is of them:
///
/// ```compile_fail,E0382
/// # use game::{player::{Lore, enter}, random::Random, save::Writable, world::live::World};
/// # fn login(world: &mut World, save: Writable, lore: &impl Lore, random: &mut impl Random) {
/// let entered = enter(world, b"ann", save, lore, random);
/// save.to_bytes();
/// # }
/// ```
pub fn enter(
    world: &mut World,
    name: &[u8],
    save: Writable,
    lore: &impl Lore,
    random: &mut impl Random,
) -> Result<Entered, AnotherName> {
    let save = save.save();
    if !name.eq_ignore_ascii_case(save.character.names.name.as_bytes()) {
        return Err(AnotherName);
    }
    let mut adjustments = Vec::new();
    let (newcomer, player) = character(save, lore, &mut adjustments);
    let who = world.enter_player(newcomer, player);
    bring_items(world, who, &save.items, random, &mut adjustments);
    Ok(Entered { who, adjustments })
}

/// The character by themselves: `read_player` and `reset_char` in db.player.c.
fn character(save: &Save, lore: &impl Lore, adjusted: &mut Vec<Adjustment>) -> (Newcomer, Player) {
    let c = &save.character;
    let mut player = player(save);
    if !player.is_god() {
        limit_skills(&mut player.learned, lore, adjusted);
    }
    let over = c.effects.0.iter().filter(|effect| effect.duration == 0);
    adjusted.extend(over.map(|effect| Adjustment::EffectOver {
        spell: effect.spell,
    }));
    let effects = Effects::of_save(&c.effects.0.iter().map(kept).collect::<Vec<_>>());

    let known = |death: &crate::save::record::Death| (0..16).contains(&death.class);
    if player
        .learned
        .death
        .as_ref()
        .is_some_and(|death| !known(death))
    {
        player.learned.death = None;
        adjusted.push(Adjustment::Death);
    }
    if !player.is_god() && c.flags & GOD_FLAGS != 0 {
        player.settings.flags &= !u64::from(GOD_FLAGS);
        adjusted.push(Adjustment::GodFlags);
    }
    if player.learned.hit_point_rule == 0 {
        player.learned.hit_point_rule = if player.level() < 28 { 1 } else { 2 };
        adjusted.push(Adjustment::HitPointRule);
    }

    if player.rank.trust > MOST_TRUST {
        player.rank.trust = 0;
        adjusted.push(Adjustment::Trust);
    }
    let is_god = player.is_god();
    let most = if is_god {
        25
    } else {
        lore.most_dexterity(c.race)
    };
    let mut own = numbers(c, &player.hands, c.abilities.dexterity.min(most).max(1));
    let changes_guild = |e: &Effect| e.duration != 0 && On::of(e.applies_to) == On::Guild;
    if own.guild != 0 && c.effects.0.iter().any(changes_guild) {
        own.guild = 0;
        adjusted.push(Adjustment::Guild);
    }

    let (mut hit, mut mana, mut movement) = (c.points.hit, c.points.mana, c.points.movement);
    if hit <= 0 || mana <= 0 || movement <= 0 {
        (hit, mana, movement) = (hit.max(1), mana.max(1), movement.max(1));
        adjusted.push(Adjustment::Exhausted);
    }
    let mut money = Money::new(c.points.gold, c.points.bank);
    if is_god && money != Money::new(GOLD_OF_A_GOD, 0) {
        money = Money::new(GOLD_OF_A_GOD, 0);
        adjusted.push(Adjustment::GodGold);
    }

    let text = |text: &LongText| Text::from(text.as_bytes());
    let SavedConditions {
        drunk,
        full,
        thirst,
    } = c.conditions;
    let standing = Coded::from_number(Position::Standing.number());
    let levels = class::Levels(std::array::from_fn(|class| c.levels.now[class]));
    let newcomer = Newcomer {
        about: About {
            name: text(&c.names.name),
            short_description: text(&c.names.short_description),
            long_description: Text::default(),
            description: text(&c.names.description),
            sounds: None,
            conditions: Conditions {
                drunk,
                full,
                thirst,
            },
        },
        traits: Traits {
            flags: MonsterFlags::default(),
            alignment: c.alignment,
            race: c.race,
            attacks: 0,
            default_position: standing,
            beat: 0,
        },
        causes: Causes::new(own, race::flags(c.race), effects),
        energy: Energy::new(mana, movement),
        life: Life::new(hit, standing, c.points.experience.into(), levels),
        money,
        feelings: Feelings::default(),
    };
    (newcomer, player)
}

/// What only a player has, as the save has it.
fn player(save: &Save) -> Player {
    let c = &save.character;
    Player {
        name: c.names.name.clone(),
        title: c.names.title.clone(),
        account: Account {
            password: c.password.clone(),
            host: c.host.clone(),
            played: c.times.played,
            logon: c.times.logon.into(),
            dropped: c.dropped.into(),
            deletion: c.deletion,
        },
        learned: Learned {
            classes: c.classes,
            levels: c.levels.clone(),
            skills: c.skills.clone(),
            practices: c.practices,
            tongues: c.tongues,
            hit_point_rule: c.hit_point_rule,
            hero: c.points.hero,
            death: c.death.clone(),
        },
        home: Home {
            town: c.home,
            room: c.room,
            rent: c.rent,
        },
        hands: Hands {
            dice: c.points.hand_dice,
            sides: c.points.hand_sides,
        },
        settings: Settings {
            flags: c.flags.into(),
            prompt: c.prompt.clone(),
            channels: c.channels,
            wimpy: c.wimpy,
            aliases: save.aliases.clone(),
        },
        guild: GuildRank {
            level: c.guild.level,
            papers: c.guild_papers.clone(),
        },
        youth: c.youth.clone(),
        kills: c.kills.clone(),
        rank: Rank {
            trust: c.trust,
            invisible: c.invisible,
            god: c.god.clone(),
            log: c.log.into(),
            poofs: c.poofs.clone(),
        },
    }
}

/// Their own numbers. Armor comes from the dexterity, saving throws and bonuses begin at 0, and the
/// dice of the bare hands are 1 of 2 sides and what is added for good.
fn numbers(c: &Saved, hands: &Hands, dexterity: i8) -> Numbers {
    let dodging = DODGING.get(dexterity as usize).copied().unwrap_or(0);
    let abilities = &c.abilities;
    Numbers {
        strength: Strength {
            points: abilities.strength,
            percent: abilities.more_strength.into(),
        },
        dexterity: abilities.dexterity,
        intelligence: abilities.intelligence,
        wisdom: abilities.wisdom,
        constitution: abilities.constitution,
        charisma: abilities.charisma,
        sex: c.body.sex,
        birth: c.times.birth.into(),
        weight: c.body.weight.into(),
        height: c.body.height.into(),
        more_mana: c.points.more_mana,
        more_movement: c.points.more_movement,
        most_hit_points: c.points.most_hit,
        armor: NO_ARMOR + dodging.min(0),
        hit_bonus: 0,
        damage_bonus: 0,
        saving_throws: [0; 5],
        dice: 1_i8.wrapping_add(hands.dice as i8),
        sides: 2_i8.wrapping_add(hands.sides as i8),
        guild: c.guild.number.into(),
    }
}

fn kept(effect: &Effect) -> Kept {
    Kept {
        of: effect.spell,
        left: effect.duration,
        change: Change {
            on: effect.applies_to,
            by: effect.modifier.into(),
            flags: effect.flags.into(),
        },
    }
}

/// The end of `getskills` in db.player.c.
fn limit_skills(learned: &mut Learned, lore: &impl Lore, adjusted: &mut Vec<Adjustment>) {
    let is_free = learned.classes & ANY_SKILL != 0;
    let levels = learned.levels.now.iter().zip(&learned.levels.highest);
    let levels: Vec<u8> = levels.map(|(now, highest)| *now.max(highest)).collect();
    let limited = |number| {
        let skill = learned.skills.get(number);
        let was = skill.learned;
        let most = lore.skill(number).map_or(0, |lore| {
            let mut classes = levels.iter().zip(lore.levels);
            match (
                is_free || classes.any(|(has, least)| *has >= least),
                lore.is_skill,
            ) {
                (false, _) => 0,
                (true, true) => 90,
                (true, false) => 95,
            }
        });
        let now = was.min(most);
        if now != was {
            adjusted.push(Adjustment::Skill { number, was, now });
        }
        Skill {
            learned: now,
            ..skill
        }
    };
    learned.skills = (0..Skills::MOST).map(limited).collect();
}

/// `getobjects` in db.player.c, and the end of `LoadChar` in recept.c.
fn bring_items(
    world: &mut World,
    who: CharacterId,
    items: &Items,
    random: &mut impl Random,
    adjusted: &mut Vec<Adjustment>,
) {
    let mut brought = BTreeMap::new();
    for (index, holder, saved) in items.iter() {
        let mut item = item::from_save(saved, world.item_kinds(), random);
        let in_hand = WearFlags::WIELD.with(WearFlags::HOLD);
        let shoots = item.kind.known() == Some(ItemKind::Weapon) && item.values[3] == SHOOTS;
        if shoots && item.wear.has(in_hand) {
            item.wear = item.wear.without(in_hand);
            adjusted.push(Adjustment::Shoots);
        }
        let fits_a_hand = item.wear.has(in_hand);
        let id = world.enter_item(item, Counting::Stays);
        brought.insert(index, id);
        let place = match holder {
            Holder::Carried => Place::Carried(who),
            Holder::In(other) => Place::Inside(brought[&other]),
            Holder::Worn(slot) => {
                let fits = fits_a_hand || !matches!(slot, Slot::Wielded | Slot::Held);
                if fits && world.worn(who, slot).is_none() {
                    Place::Worn(who, slot)
                } else {
                    adjusted.push(Adjustment::TakenOff(slot));
                    Place::Carried(who)
                }
            }
        };
        put(world, id, place);
    }
    let two_handed = |slot| {
        let item = world.worn(who, slot).and_then(|item| world.item(item));
        item.is_some_and(|item| item.flags.has(ItemFlags::TWO_HANDED))
    };
    if (two_handed(Slot::Held) || two_handed(Slot::Wielded))
        && let Some(held) = world.worn(who, Slot::Held)
    {
        put(world, held, Place::Carried(who));
        adjusted.push(Adjustment::TakenOff(Slot::Held));
    }
}

/// The item is there, and so is the place: either has just been made.
fn put(world: &mut World, item: ItemId, place: Place) {
    if let Err(why) = world.put(item, place) {
        unreachable!("{item:?} cannot be at {place:?}: {why:?}");
    }
}
