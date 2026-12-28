//! Makes monsters and items from their templates. This is the only place that knows both, and the
//! only one that draws numbers for it.

use super::code::ItemKind;
use super::flags::WearFlags;
use super::live::money::Coins;
use super::live::{
    About, Causes, Conditions, Energy, Feelings, Item, ItemId, ItemTraits, Life, Money, Monster,
    Newcomer, OwnFlags, Traits, Weight, World,
};
use super::number::ItemNumber;
use super::template::{
    Extra, HitPoints, ItemTemplate, KindRef, MOST_EFFECTS, MonsterTemplate, Table,
};
use crate::calendar::UnixTime;
use crate::class::{Class, Levels};
use crate::effects::Effects;
use crate::effects::change::Flags;
use crate::effects::numbers::{Numbers, Strength};
use crate::random::Random;

mod level;
mod property;

pub(super) use level::raised;
pub use level::{GivenLevel, Worth};
pub use property::{Chosen, add_property};

/// What every monster has.
const MANA: i16 = 10;
const MOVEMENT: i16 = 150;

/// `MOB_MAX_DIVISOR` in structs.h.
const BEATS: i32 = 200;

pub(crate) fn beat(random: &mut impl Random) -> u8 {
    random.number(0, BEATS - 1) as u8
}

/// What the server draws once for a kind of monster, when it makes the first of them. All of the
/// kind have it in common until the server is started again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rolled {
    pub hit_points: i32,
    pub experience: i64,
}

impl Rolled {
    /// The draws of `parse_mobile` in db.mobile.c.
    pub fn new(template: &MonsterTemplate, random: &mut impl Random) -> Rolled {
        let hit_points = match template.hit_points {
            HitPoints::Fixed(hit_points) => hit_points,
            HitPoints::Dice { dice, most } => {
                let thrown = random.dice(dice.count, dice.sides);
                let thrown = thrown.wrapping_add(dice.bonus);
                most.map_or(thrown, |most| thrown.min(most))
            }
        };
        // The server gives the template abilities too, which nobody ever has.
        abilities(template.level, random);
        Rolled {
            hit_points,
            experience: experience(template, hit_points),
        }
    }
}

/// What a monster of this kind is worth to who kills it. The abilities do not count: it has none yet.
fn experience(template: &MonsterTemplate, hit_points: i32) -> i64 {
    let worth = Worth {
        attacks: template.attacks,
        hit_points,
        dice: template.damage.count,
        sides: template.damage.sides,
        armor: template.armor,
        abilities: [0; 5],
        level: template.level,
    };
    worth.experience()
}

/// By how much a monster differs from others like it, in hit points, gold and what it is worth: up to a fifth
/// of this, more or less. `random_mob_points` in db.mobile.c.
fn a_fifth_more_or_less(value: f64, random: &mut impl Random) -> i32 {
    let most = (value * 0.2) as i32;
    let by = random.number(0, most);
    if random.number(0, 1) != 0 { by } else { -by }
}

/// `SetAbilities`. The server draws for each range of levels that a level is in, and keeps the last.
/// The other numbers are 0.
fn abilities(level: u8, random: &mut impl Random) -> Numbers {
    let mut draw = |from, to| {
        let mut one = || random.number(from, to) as i8;
        Numbers {
            strength: Strength {
                points: one(),
                percent: 0,
            },
            intelligence: one(),
            wisdom: one(),
            dexterity: one(),
            constitution: one(),
            charisma: one(),
            ..Numbers::default()
        }
    };
    if level == 255 {
        return Numbers::default();
    }
    let strong = draw(18, 25);
    match level {
        175.. => strong,
        125..175 => draw(15, 25),
        100..125 => draw(13, 25),
        40..100 => draw(11, 25),
        30..40 => draw(11, 20),
        20..30 => draw(11, 17),
        10..20 => draw(11, 13),
        ..10 => draw(9, 13),
    }
}

/// A new monster: `clone_mobile` and `random_mob_points` in db.mobile.c. It is born now.
pub fn monster(
    template: &MonsterTemplate,
    rolled: Rolled,
    now: UnixTime,
    random: &mut impl Random,
) -> (Monster, Newcomer) {
    let abilities = abilities(template.level, random);
    let beat = beat(random);
    let mut about = |value: f64| a_fifth_more_or_less(value, random);
    let hit_points = rolled.hit_points + about(rolled.hit_points.into());
    let gold = template.gold() + about(template.gold().into());
    let experience = rolled.experience + i64::from(about(rolled.experience as f64));
    let own = Numbers {
        born: now.0,
        sex: template.sex.number(),
        weight: 200,
        height: 198,
        most_hit_points: hit_points,
        more_mana: MANA,
        more_movement: MOVEMENT,
        armor: template.armor,
        hit_bonus: template.hit_bonus,
        damage_bonus: template.damage.bonus,
        saving_throws: [template.saving_throw; 5],
        dice: template.damage.count,
        sides: template.damage.sides,
        ..abilities
    };
    let flags = Flags {
        affected: template.affected_by,
        immunity: template.immunity,
        ..Flags::default()
    };
    let monster = Monster::new(template.entry(), template.name.clone(), now);
    let newcomer = Newcomer {
        about: About {
            short_description: template.short_description.clone(),
            long_description: Some(template.long_description.clone()),
            description: Some(template.description.clone()),
            sounds: template.sounds.clone(),
        },
        traits: Traits {
            flags: template.flags,
            alignment: template.alignment,
            race: template.race,
            attacks: template.attacks,
            default_position: template.default_position,
            beat,
        },
        conditions: Conditions::FOR_EVER,
        feelings: Feelings::default(),
        causes: Causes::new(own, OwnFlags::OfRecord(flags), Effects::default()),
        energy: Energy::new(MANA, MOVEMENT),
        life: Life::new(
            hit_points,
            template.position,
            experience,
            Levels::one(Class::Warrior, template.level),
        ),
        money: Money::new(gold, 0),
    };
    (monster, newcomer)
}

/// An item exactly as its file has it: `make_object` with `NORAND`, as for the items of a save.
pub fn exact_item(template: &ItemTemplate, random: &mut impl Random) -> Item {
    let mut item = as_in_the_file(template);
    item.beat = beat(random);
    Item::by(template.entry(), item)
}

/// The one from which the others of its kind are made. Nothing is drawn for it.
fn as_in_the_file(template: &ItemTemplate) -> ItemTraits {
    let mut about = ItemTraits {
        name: template.name.clone(),
        short_description: template.short_description.clone(),
        description: Some(template.description.clone()),
        action_description: template.action_description.clone(),
        kind: template.kind,
        flags: template.flags,
        wear: template.wear,
        values: template.values,
        weight: weight_of(template),
        cost: template.cost,
        rent: template.rent.into(),
        level: template.level,
        durability: template.durability,
        encumbrance: template.encumbrance,
        extras: template.extras.iter().rev().cloned().collect(),
        ..ItemTraits::default()
    };
    for (slot, effect) in about.effects.iter_mut().zip(&template.effects) {
        *slot = *effect;
    }
    about
}

/// The file of a container for drinks says what it weighs with what is in it there.
pub(super) fn weight_of(template: &ItemTemplate) -> Weight {
    match template.kind.known() {
        Some(ItemKind::DrinkContainer) => {
            Weight::Empty(i64::from(template.weight) - i64::from(template.values[1]))
        }
        _ => Weight::Always(template.weight),
    }
}

/// What a save says is of this kind, before the rest of it is read. It has only its number if the files
/// do not know the kind any more.
pub fn saved_item(
    number: ItemNumber,
    kind: Option<&ItemTemplate>,
    random: &mut impl Random,
) -> Item {
    match kind {
        Some(kind) => exact_item(kind, random),
        None => Item::new(number),
    }
}

pub(crate) const CORPSE: ItemNumber = ItemNumber(21);

/// What becomes a corpse: of the kind that the files have for it or, if they have none, of no kind.
pub fn corpse(kinds: &Table<ItemTemplate>, random: &mut impl Random) -> Item {
    match kinds.find(CORPSE) {
        Some(kind) => exact_item(kind, random),
        None => Item::new(ItemNumber::NONE),
    }
}

/// The kind from which the remains of a broken item are made.
pub(crate) const SCRAPS: ItemNumber = ItemNumber(30);

/// What is left of something that broke: like others of the kind that the files have for it, and then of
/// no kind. Whoever breaks it says of what it is: `MakeScrap` in scrap.c.
pub fn scraps(world: &mut World, random: &mut impl Random) -> Option<Item> {
    let pile = rolled_item(world, SCRAPS, random)?;
    Some(Item::by(ItemNumber::NONE, ItemTraits::clone(&pile)))
}

/// Something whose maker says what it is, and of which only the number is known, or not even that:
/// `create_object` in db.object.c.
pub(crate) fn of_no_kind(number: ItemNumber) -> Item {
    Item::new(number)
}

/// A pile of so many coins, of no kind: `create_money` in db.object.c. Whoever looks at it reads
/// about how many they are, and for some amounts chance has a say in that.
///
/// The coins themselves are not in it: see [`World::new_pile`](super::live::World::new_pile).
pub(super) fn coins(amount: Coins, random: &mut impl Random) -> Item {
    let amount = amount.get();
    let (keywords, short, long, looks) = match amount {
        1 => (
            "coin gold",
            "a gold coin",
            "One miserable gold coin.",
            "One miserable gold coin.".to_owned(),
        ),
        _ => (
            "coins gold",
            "gold coins",
            "A pile of gold coins.",
            looks_like(amount, random),
        ),
    };
    let mut pile = Item::new(ItemNumber::NONE);
    pile.name = keywords.into();
    pile.short_description = short.into();
    pile.description = Some(long.into());
    pile.extras = vec![Extra {
        keywords: keywords.into(),
        description: looks.as_str().into(),
    }];
    pile.kind = ItemKind::Money.into();
    pile.wear = WearFlags::TAKE;
    pile.cost = amount.cast_signed();
    pile
}

fn looks_like(amount: u32, random: &mut impl Random) -> String {
    match amount {
        ..10 => format!("There is {amount} coins."),
        10..100 => format!("There is about {} coins", amount / 10 * 10),
        100..1000 => format!("It looks like something round {} coins", amount / 100 * 100),
        1000..100_000 => {
            let thousands = (amount / 1000) as i32;
            let guess = 1000 * (thousands + random.number(0, thousands));
            format!("You guess there is {guess} coins")
        }
        _ => "There is A LOT of coins".to_owned(),
    }
}

/// An item as a reset or a shop gets it: `clone_object` in db.object.c. It differs a little from
/// others of its kind if it is worth something, and one in 25 has a [`property`] on top.
pub fn varied_item(template: &ItemTemplate, random: &mut impl Random) -> Item {
    varied(template.entry(), as_in_the_file(template), random).0
}

/// A new item of this kind, including one whose place has not been decided yet.
pub(crate) fn rolled_item(
    world: &mut World,
    number: impl Into<KindRef<ItemNumber>>,
    random: &mut impl Random,
) -> Option<Item> {
    let template = world.item_kinds().find(number)?;
    let (item, added) = varied(template.entry(), as_in_the_file(template), random);
    world.count_property(added);
    Some(item)
}

/// The forge gives a property to something already in the world.
pub(crate) fn give_property(world: &mut World, item: ItemId, random: &mut impl Random) {
    if let Some(item) = world.item_mut(item) {
        let added = add_property(item, random);
        world.count_property(added);
    }
}

/// clone_object copies the real entry. Only the original keeps a
/// number retained for the next save.
pub(super) fn copied_kind(entry: KindRef<ItemNumber>) -> KindRef<ItemNumber> {
    if entry.has_place() {
        entry
    } else {
        ItemNumber::NONE.into()
    }
}

/// The clone spell and the clan shop both use `copy_object` to copy an existing item.
/// Returns none if the original is gone.
///
/// It is as that one is now, but for what luck changes in it, as in [`varied_item`]. In the world it is one
/// more of its kind for what the zones allow. It has no coins, nothing is in it, and it is nobody's
/// corpse, whatever it looks like. It has as many hours left, and whether it is gone after them is for
/// whoever brings it into the world: [`newcomers::copy`](crate::newcomers::copy).
pub fn copy_of(world: &mut World, item: ItemId, random: &mut impl Random) -> Option<Item> {
    let of = world.item(item)?;
    let like = ItemTraits {
        remains: None,
        ..ItemTraits::clone(of)
    };
    let hours = of.hours();
    let (mut copy, added) = varied(copied_kind(of.entry()), like, random);
    world.count_property(added);
    copy.has_hours(hours);
    Some(copy)
}

/// From this cost on, an ordinary clone may lose effects.
const COSTLY: i32 = 5000;

fn copied(
    number: KindRef<ItemNumber>,
    like: ItemTraits,
    chosen: bool,
    random: &mut impl Random,
) -> Item {
    // The order of the draws is that of the server.
    let kept: [bool; MOST_EFFECTS] =
        std::array::from_fn(|_| random.percent() < 65 || chosen || like.cost < COSTLY);
    let mut item = Item::by(number, like);
    item.beat = beat(random);
    item.extras.reverse();
    let all = std::mem::take(&mut item.effects);
    let kept = all.iter().zip(kept).filter(|(_, kept)| *kept);
    for (slot, (effect, _)) in item.effects.iter_mut().zip(kept) {
        *slot = *effect;
    }

    item
}

/// What `clone_object` gives a god who already chose the property. A full
/// item keeps its effects and cannot receive the new one.
pub(crate) fn with_property(
    world: &mut World,
    number: KindRef<ItemNumber>,
    chosen: Chosen,
    random: &mut impl Random,
) -> Option<(Item, bool)> {
    let kind = world.item_kinds().find(number)?;
    let mut item = copied(kind.entry(), as_in_the_file(kind), true, random);
    let added = chosen.apply_property(&mut item, random);
    world.count_property(added);
    Some((item, added))
}

fn varied(number: KindRef<ItemNumber>, like: ItemTraits, random: &mut impl Random) -> (Item, bool) {
    const HIGHEST_LEVEL: i64 = 125;
    let mut item = copied(number, like, false, random);
    if item.cost > COSTLY {
        match item.kind.known() {
            Some(ItemKind::Weapon) => {
                for value in &mut item.values[1..3] {
                    let half = *value / 2;
                    *value = (half + random.number_range(0, half)).max(1);
                }
                let damage = i64::from(item.values[1].wrapping_mul(item.values[2]));
                let level = damage * 3 / 5 / 5 * 5;
                item.level = item.level.max(level.min(HIGHEST_LEVEL));
            }
            Some(ItemKind::Armor | ItemKind::Treasure) => {
                let value = &mut item.values[0];
                *value = random.number_range(0, *value).max(1);
            }
            _ => {}
        }
    }
    let added = random.number_range(1, 1000) < 40 && add_property(&mut item, random);
    (item, added)
}
