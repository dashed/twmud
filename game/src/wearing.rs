//! What somebody puts on, takes in hand and takes off: `wear`, `wield`, `grab`, `quickdraw` and
//! `remove` in act.obj2.c. `compare` in act.obj1.c only gives advice.
//!
//! Commands and programs that change equipment go through two functions. [`put_on`]
//! asks who may use an item and where it goes, and [`take_off`] whether they can let go of it.
//! [`World::put`] asks nothing of this: whoever calls it by itself moves things that nobody has to
//! put on, as when a player comes back into the game with all that they wore.
//!
//! Where an item goes depends on what it is for, on what is there already and on the hands of whoever
//! puts it on. [`goes`] decides that with values only, and Kani proves for all of them that nothing
//! goes where something is already, and that nobody holds anything beside a two-handed weapon.

use rules::abilities::heaviest_weapon;

use crate::carrying::{Handling, may_use};
use crate::class::{Class, ClassSet, Classes};
use crate::commands::{first_that_counts, halves, number, whole};
use crate::effects::numbers::Strength;
use crate::find::{self, Asked, Each, Things, Wanted, unseen};
use crate::newcomers::{Making, Parts};
use crate::program::Handled;
use crate::pulse::ROUND;
use crate::random::Random;
use crate::sight::{can_see_item, is_immortal};
use crate::skills::Skill;
use crate::skills::shifter::{FORMED, PLATED, TWO_LIMBS_AT};
use crate::slot::Slot;
use crate::spells::working::is_under;
use crate::telling::{Act, Other, Stage, Telling, To, item_name};
use crate::world::code::ItemKind;
use crate::world::flags::{ItemFlags, WearFlags};
use crate::world::live::{Character, CharacterId, ItemId, Place, World};

mod parts;
#[cfg(kani)]
mod proofs;

use parts::{Part, read_of};

/// What counts of an item for where it goes.
struct Thing {
    wear: WearFlags,
    /// With all that is in it.
    weight: i32,
    needs_two_hands: bool,
}

/// What counts of somebody for where something goes.
struct Wearer {
    /// Each slot where they have something, by its number.
    has: [bool; Slot::ALL.len()],
    /// What they wield needs both of their hands.
    wields_with_both: bool,
    /// How many things they can hold.
    hands: u8,
    /// How heavy a weapon can be for them.
    heaviest: i32,
    is_monk: bool,
}

impl Wearer {
    fn has(&self, slot: Slot) -> bool {
        self.has[slot.number()]
    }

    /// How many of their hands are full.
    fn full_hands(&self) -> u8 {
        let is_full = |slot| u8::from(self.has(slot));
        is_full(Slot::Light)
            + is_full(Slot::Shield)
            + is_full(Slot::Held)
            + is_full(Slot::Wielded)
            + u8::from(self.wields_with_both)
    }
}

/// Where something goes that is meant for this part of the body, or what they read why it goes
/// nowhere: the first reason that there is.
fn goes(part: Part, thing: &Thing, who: &Wearer) -> Result<Slot, &'static str> {
    const NO_HAND: &str = "You cannot hold any more items in your hands.\n\r";
    const TOO_HEAVY: &str = "It is too heavy for you to use.\n\r";
    let or = |is_so: bool, why| if is_so { Ok(()) } else { Err(why) };
    let is_weapon = Part::Wielded.takes(thing.wear);
    let fits = part.takes(thing.wear) || part == Part::Held && is_weapon;
    or(fits, part.unfit())?;
    let mut slots = part.slots().iter().copied();
    let slot = slots
        .find(|slot| !who.has(*slot))
        .ok_or_else(|| part.taken())?;
    let has_a_hand = who.full_hands() < who.hands;
    let is_light_enough = thing.weight <= who.heaviest;
    match part {
        Part::Light => {
            or(has_a_hand, NO_HAND)?;
            or(is_light_enough, TOO_HEAVY)?;
        }
        Part::Shield => {
            or(is_light_enough, TOO_HEAVY)?;
            or(
                has_a_hand,
                "You can't hold any more items in your hands.\n\r",
            )?;
        }
        Part::Wielded => {
            or(is_light_enough, TOO_HEAVY)?;
            or(has_a_hand, NO_HAND)?;
            or(
                !thing.needs_two_hands || !who.has(Slot::Held),
                "You do not have both of your hands free.\n\r",
            )?;
            or(
                !who.is_monk,
                "Due to religious beliefs, you may not wield anything.\n\r",
            )?;
        }
        Part::Held => {
            // A second weapon is only for the strong.
            let is_a_second = !part.takes(thing.wear);
            let is_light_enough = match is_a_second {
                true => thing.weight <= who.heaviest / 2,
                false => is_light_enough,
            };
            or(is_light_enough, TOO_HEAVY)?;
            or(
                has_a_hand,
                "You cannot use any more items in your hands.\n\r",
            )?;
            or(
                !thing.needs_two_hands,
                "You must wield a two handed item, not hold it\n\r",
            )?;
            or(!who.wields_with_both, "Sorry, your hands are full.\n\r")?;
        }
        _ => {}
    }
    Ok(slot)
}

/// The classes marked on the item, in the order of `PureItemClass`.
fn marked(flags: ItemFlags) -> impl Iterator<Item = Class> {
    /// In the order in which the server asks whose class alone it is.
    const REFUSES: [(ItemFlags, Class); 11] = [
        (ItemFlags::ANTI_CLERIC, Class::Cleric),
        (ItemFlags::ANTI_MAGE, Class::Mage),
        (ItemFlags::ANTI_THIEF, Class::Thief),
        (ItemFlags::ANTI_FIGHTER, Class::Warrior),
        (ItemFlags::ANTI_PALADIN, Class::Paladin),
        (ItemFlags::ANTI_DRUID, Class::Druid),
        (ItemFlags::ANTI_PSI, Class::Psionicist),
        (ItemFlags::ANTI_RANGER, Class::Ranger),
        (ItemFlags::ANTI_BARD, Class::Bard),
        (ItemFlags::ANTI_MONK, Class::Monk),
        (ItemFlags::ANTI_SHIFTER, Class::Shifter),
    ];
    REFUSES
        .into_iter()
        .filter_map(move |(flag, class)| flags.has(flag).then_some(class))
}

/// `IsRestricted` with `GetItemClassRestrictions`. Appraisal asks this even of a pure item.
pub(crate) fn restricted(flags: ItemFlags, classes: ClassSet) -> bool {
    classes.is_within(marked(flags).fold(ClassSet::default(), ClassSet::with))
}

/// Whose an item is that says so of itself: of one class alone, or of all but some.
fn is_theirs(flags: ItemFlags, classes: ClassSet, is_player: bool) -> Result<(), &'static str> {
    if flags.has(ItemFlags::PURE_CLASS) {
        // The flags mean the opposite then, and only the first of them counts.
        return match marked(flags).next().map(ClassSet::of).unwrap_or_default() == classes {
            true => Ok(()),
            false => Err("You have no idea how to use that!\n\r"),
        };
    }
    match is_player && restricted(flags, classes) {
        true => Err("You are forbidden to do that.\n\r"),
        false => Ok(()),
    }
}

/// Somebody puts on an item that they carry, or takes it in hand. `wear` in act.obj2.c.
///
/// None for something that goes nowhere: whoever could not use it anyway reads that first.
///
/// Whoever is of the wrong alignment is zapped by it, and it lies on the floor. Its programs run
/// then too, as if it had been put on.
fn put_on(stage: &mut impl Handling, who: CharacterId, item: ItemId, part: Option<Part>) {
    let slot = match may_put_on(stage, who, item, part) {
        Ok(slot) => slot,
        Err(Kept::For(why)) => return stage.tell(who, why),
        Err(Kept::NoPlace) => {
            let line = [b"You can't wear ", called(stage.world(), item), b".\n\r"].concat();
            return stage.tell(who, &line);
        }
        Err(Kept::Told) => return,
    };
    if let Some(said) = read_of(slot) {
        let name = item_name(stage, item, who, false);
        let line = [said.before.as_bytes(), name, said.behind.as_bytes()].concat();
        stage.tell(who, &line);
        let act = Act::new(said.others, who).with(item);
        // Of a light everybody reads, also who does not see them.
        let act = match slot {
            Slot::Light => act,
            _ => act.hidden(),
        };
        stage.act(&act, To::Room);
    }
    if comes_on(stage, who, item, slot) {
        stage.handled(who, item, Handled::Worn);
    }
}

/// An item put straight into a free hand can still zap its owner.
/// A full hand prevents even the attempt.
pub(crate) fn puts_in_hand(stage: &mut impl Stage, who: CharacterId, item: ItemId) -> bool {
    stage.world().worn(who, Slot::Held).is_none() && comes_on(stage, who, item, Slot::Held)
}

/// The item goes where they wear it, or falls down if it zaps them: `equip_char` in handler.c. False if
/// it stays where it is, because something else is there.
fn comes_on(stage: &mut impl Stage, who: CharacterId, item: ItemId, slot: Slot) -> bool {
    let place = match stage.world().room_of(who) {
        Some(room) if is_zapped(stage, who, item) => {
            let act = |text| Act::new(text, who).with(item);
            let read = act("You are zapped by $p and instantly drop it.");
            stage.act(&read, To::Actor);
            let read = act("$n is zapped by $p and instantly drops it.");
            stage.act(&read, To::Room);
            Place::Room(room)
        }
        _ => Place::Worn(who, slot),
    };
    stage.world_mut().put(item, place).is_ok()
}

/// Why somebody does not put an item on.
enum Kept {
    For(&'static str),
    /// It is not made to be worn anywhere.
    NoPlace,
    /// They have read why, or one of the two is not there any more.
    Told,
}

impl From<&'static str> for Kept {
    fn from(why: &'static str) -> Kept {
        Kept::For(why)
    }
}

/// Where the item goes, if they can use it and have room for it.
fn may_put_on(
    stage: &mut impl Handling,
    who: CharacterId,
    item: ItemId,
    part: Option<Part>,
) -> Result<Slot, Kept> {
    let world = stage.world();
    let is = world.character(who).ok_or(Kept::Told)?;
    let thing = world.item(item).ok_or(Kept::Told)?;
    let classes = world.classes_of(who).unwrap_or_default();
    if !is_immortal(is, &world.rank(who)) {
        is_theirs(thing.flags, classes.set, is.is_player())?;
    }
    // Whoever has hands can hold a light, also if they are not built like people.
    if !(is.is_humanoid() || part == Some(Part::Light) && is.has_hands()) {
        return Err(Kept::For("You can't wear things!\n\r"));
    }
    if !may_use(stage, who, item) {
        return Err(Kept::Told);
    }
    let part = part.ok_or(Kept::NoPlace)?;
    let world = stage.world();
    let thing = world.item(item).ok_or(Kept::Told)?;
    let is_covered = |slots: &[Slot]| part.slots().iter().any(|slot| slots.contains(slot));
    if is_under(world, who, Skill::Form) && is_covered(FORMED) {
        return Err(Kept::For(
            "You can't use that while your arms and hands are weapons.\n\r",
        ));
    }
    if is_under(world, who, Skill::Plate) && is_covered(PLATED) {
        return Err(Kept::For(
            "You can't use that while your skin is armor plating.\n\r",
        ));
    }
    let thing = Thing {
        wear: thing.wear,
        weight: world.weight(item),
        needs_two_hands: thing.flags.has(ItemFlags::TWO_HANDED),
    };
    let wearer = wearer(world, who, &classes).ok_or(Kept::Told)?;
    Ok(goes(part, &thing, &wearer)?)
}

fn wearer(world: &World, who: CharacterId, classes: &Classes) -> Option<Wearer> {
    /// `NUM_OF_HANDS`: one each for a light, a shield, a weapon and something else.
    const HANDS: u8 = 4;
    let abilities = world.abilities_of(who)?;
    let strength = Strength {
        points: abilities.strength() as i8,
        percent: abilities.strength_percent().into(),
    };
    let more_hands = match is_under(world, who, Skill::Limb) {
        true if classes.levels.of(Class::Shifter) >= TWO_LIMBS_AT => 2,
        true => 1,
        false => 0,
    };
    let wielded = world.worn(who, Slot::Wielded);
    let wielded = wielded.and_then(|item| world.item(item));
    Some(Wearer {
        has: Slot::ALL.map(|slot| world.worn(who, slot).is_some()),
        wields_with_both: wielded.is_some_and(|item| item.flags.has(ItemFlags::TWO_HANDED)),
        hands: HANDS + more_hands,
        heaviest: heaviest_weapon(strength),
        is_monk: classes.set.has(Class::Monk),
    })
}

/// Whether the item does not suit their alignment. Only gods in their own body are spared.
fn is_zapped(stage: &impl Stage, who: CharacterId, item: ItemId) -> bool {
    let world = stage.world();
    let suits = |is: &Character| {
        let alignment = is.traits().alignment;
        world.item(item).is_none_or(|item| item.suits(alignment))
    };
    world.rank(who).trust == 0 && !world.character(who).is_none_or(suits)
}

/// Somebody takes off what they have in this slot, and carries it: `remove_equip`. What a bow was
/// loaded with comes along. False if they keep it on, and then they have read why.
///
/// `is_told`: they and the others read of it.
pub fn take_off(stage: &mut impl Handling, who: CharacterId, slot: Slot, is_told: bool) -> bool {
    let world = stage.world();
    let Some(item) = world.worn(who, slot) else {
        return false;
    };
    let missile = world.worn(who, Slot::Loaded);
    let missile = missile.filter(|_| slot == Slot::Wielded);
    let sticks = |item| {
        let item = world.item(item);
        item.is_some_and(|item| item.flags.has(ItemFlags::NODROP))
    };
    let more = world.carried_count(who) + usize::from(missile.is_some());
    let why = if sticks(item) {
        "You can't let go of it, it must be CURSED!\n\r"
    } else if missile.is_some_and(sticks) {
        "The missile is CURSED!  You can't let go of either.\n\r"
    } else if world.most_things(who).is_none_or(|most| most <= more) {
        "You can't carry that many items.\n\r"
    } else {
        stage.world_mut().take_off(who, &[slot]);
        if is_told {
            let act = |text| Act::new(text, who).with(item);
            stage.act(&act("You stop using $p."), To::Actor);
            stage.act(&act("$n stops using $p.").hidden(), To::Room);
        }
        if missile.is_some() {
            take_off(stage, who, Slot::Loaded, false);
        }
        stage.handled(who, item, Handled::Removed);
        return true;
    };
    stage.tell(who, why);
    false
}

// ---- What a player types ----

fn called(world: &World, item: ItemId) -> &[u8] {
    let item = world.item(item);
    item.map_or(b"", |item| item.short_description.as_bytes())
}

/// Where an item goes that somebody wears without a word of where.
fn usual(world: &World, item: ItemId) -> Option<Part> {
    let item = world.item(item)?;
    let is_a_light = item.kind.known() == Some(ItemKind::Light);
    let shines = Part::Light.takes(item.wear).then_some(Part::Light);
    match is_a_light {
        true => shines.or(Part::best(item.wear)),
        false => Part::best(item.wear).or(shines),
    }
}

/// Before anything else is read of it.
fn colon(stage: &mut impl Handling, who: CharacterId, name: Vec<u8>) {
    stage.tell(who, &[&name[..], b" :"].concat());
}

/// `do_compare` judges armour by its first value and weapons by the sum of their two dice fields.
fn measure(kind: Option<ItemKind>, values: [i32; 4]) -> Option<i64> {
    match kind? {
        ItemKind::Armor => Some(values[0].into()),
        ItemKind::Weapon => Some(i64::from(values[1]) + i64::from(values[2])),
        _ => None,
    }
}

/// With one name act.obj1.c looks through the inventory, even though its reply speaks of what
/// somebody wears. It passes over weapons and armour and asks whether they could take the item again.
fn comparable(stage: &impl Telling, who: CharacterId, first: ItemId) -> Option<ItemId> {
    let world = stage.world();
    let kind = world.item(first)?.kind;
    if matches!(
        kind.known(),
        Some(ItemKind::Weapon | ItemKind::FireWeapon | ItemKind::Armor | ItemKind::Worn)
    ) || !world.can_hold_more(who)
    {
        return None;
    }
    world.items_in(Place::Carried(who)).find(|id| {
        let same = world
            .item(*id)
            .is_some_and(|item| item.kind == kind && item.wear.has(WearFlags::TAKE));
        same && world.can_lift(who, *id) && can_see_item(stage, who, *id)
    })
}

/// The two names count separately, even if they find one and the same item.
pub fn compare(stage: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    const MISSING: &str = "You do not have that item.\n\r";

    let (name, rest) = first_that_counts(argument);
    if name.is_empty() {
        return stage.tell(who, "Compare what to what?\n\r");
    }
    let carried = |word: &[u8]| find::item(stage, who, Wanted::read(word), Things::Carried);
    let Some(first) = carried(&name) else {
        return stage.tell(who, MISSING);
    };
    let (other, _) = first_that_counts(rest);
    let second = if other.is_empty() {
        let Some(item) = comparable(stage, who, first) else {
            return stage.tell(who, "You aren't wearing anything comparable.\n\r");
        };
        item
    } else {
        let Some(item) = carried(&other) else {
            return stage.tell(who, MISSING);
        };
        item
    };
    let item = |id| stage.world().item(id);
    let (Some(one), Some(two)) = (item(first), item(second)) else {
        return;
    };
    let message = if first == second {
        "You compare $p to itself.  It looks about the same."
    } else if one.kind == two.kind
        && let Some(a) = measure(one.kind.known(), one.values)
        && let Some(b) = measure(two.kind.known(), two.values)
    {
        match a.cmp(&b) {
            std::cmp::Ordering::Equal => "$p and $P look about the same.",
            std::cmp::Ordering::Greater => "$p looks better than $P.",
            std::cmp::Ordering::Less => "$p looks worse than $P.",
        }
    } else {
        "You can't compare $p and $P."
    };
    let act = Act::new(message, who)
        .with(first)
        .other(Other::Item(second));
    stage.act(&act, To::Actor);
}

/// A monster has just picked this up. It leaves weapons in its
/// inventory and first checks its alignment (`can_wear_test`). Like
/// anybody else it then tries to wear something by its first name.
pub(crate) fn tries_on(stage: &mut impl Handling, who: CharacterId, item: ItemId) {
    let world = stage.world();
    let (Some(is), Some(thing)) = (world.character(who), world.item(item)) else {
        return;
    };
    if world.place(item) != Some(Place::Carried(who)) || thing.wear.has(WearFlags::WIELD) {
        return;
    }
    if thing.suits(is.traits().alignment) || is_immortal(is, &world.rank(who)) {
        let name = find::first_letters(thing.name.as_bytes()).to_vec();
        wear(stage, who, &name);
    }
}

/// `wear`: a thing and maybe a part of the body, or `all`.
pub fn wear(stage: &mut impl Handling, who: CharacterId, argument: &[u8]) {
    let (name, rest) = first_that_counts(argument);
    let (typed, _) = first_that_counts(rest);
    match &name[..] {
        b"" => return stage.tell(who, "Wear what?\n\r"),
        b"all" => return wear_all(stage, who),
        _ => {}
    }
    let Some(item) = find::item(stage, who, Wanted::read(&name), Things::Carried) else {
        let line = [b"You do not seem to have the '", &name[..], b"'.\n\r"].concat();
        return stage.tell(who, &line);
    };
    let part = match typed.is_empty() {
        true => usual(stage.world(), item),
        false => {
            let named = Part::named(&typed);
            if named.is_none() {
                let line = [&typed[..], b" is an unknown body location.\n\r"].concat();
                return stage.tell(who, &line);
            }
            named
        }
    };
    colon(stage, who, item_name(stage, item, who, false).to_vec());
    put_on(stage, who, item, part);
}

/// All that they carry and see, as far as it can be worn at all. What can be worn as a light is worn
/// so, whatever else it is good for.
fn wear_all(stage: &mut impl Handling, who: CharacterId) {
    let carried = Place::Carried(who);
    let mut all = Each::of(stage.world(), who, Asked::Everything, carried);
    while let Some(item) = all.next(stage) {
        if !can_see_item(stage, who, item) {
            continue;
        }
        let wear = stage.world().item(item).map(|item| item.wear);
        let place = |wear| match Part::Light.takes(wear) {
            true => Some(Part::Light),
            false => Part::best(wear),
        };
        if let Some(part) = wear.and_then(place) {
            colon(stage, who, item_name(stage, item, who, false).to_vec());
            put_on(stage, who, item, Some(part));
        }
    }
}

/// All that they typed as one name. None for nothing.
fn one_name(argument: &[u8]) -> Option<Wanted<'_>> {
    let name = whole(argument);
    (!name.is_empty()).then(|| Wanted::read(name))
}

/// `wield`: a thing.
pub fn wield(stage: &mut impl Handling, who: CharacterId, argument: &[u8]) {
    let item = one_name(argument).and_then(|name| find::item(stage, who, name, Things::Carried));
    let Some(item) = item else {
        return stage.tell(who, "Wield what?\n\r");
    };
    colon(stage, who, called(stage.world(), item).to_vec());
    put_on(stage, who, item, Some(Part::Wielded));
}

/// `notch`: somebody loads the bow that they wield, or another weapon of the kind. What is on it already
/// comes off first. `do_load` in act.obj1.c.
///
/// Whoever does not see themselves, as in the dark, does not read what they do with the bow.
///
/// Whoever is zapped by what they load reads that they have loaded it all the same, as in the server.
pub fn notch(stage: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = stage.world();
    let is_a = |item: ItemId, kind: ItemKind| {
        let item = world.item(item);
        item.filter(|item| item.kind == kind.into())
    };
    let wielded = world.worn(who, Slot::Wielded);
    let Some(bow) = wielded.and_then(|item| is_a(item, ItemKind::FireWeapon)) else {
        let text = "You must wield the projectile weapon you want to load.\n\r";
        return stage.tell(who, text);
    };
    let (pull, caliber) = (bow.values[0], bow.values[3]);
    let abilities = world.abilities_of(who);
    let strength = abilities.map_or(0, |is| {
        i32::from(is.strength()) + i32::from(is.strength_percent()) / 3
    });
    if strength < pull {
        let text = "You aren't strong enough to draw such a mighty weapon.\n\r";
        return stage.tell(who, text);
    }
    if let Some(loaded) = world.worn(who, Slot::Loaded) {
        if world.most_things(who) == Some(world.carried_count(who)) {
            return stage.tell(who, "Your hands are to full to unload.\n\r");
        }
        stage.world_mut().take_off(who, &[Slot::Loaded]);
        let act = |text| Act::new(text, who).with(loaded);
        stage.act(&act("You first unload $p.").hidden(), To::Actor);
        stage.act(&act("$n unloads $p."), To::Room);
    }
    let (name, _) = halves(argument);
    if name.is_empty() {
        let text = "You must specify the projectile to load!\n\r";
        return stage.tell(who, text);
    }
    let Some(item) = find::item(stage, who, Wanted::read(name), Things::Carried) else {
        return stage.tell(who, "You don't seem to have that.\n\r");
    };
    let act = |text| Act::new(text, who).with(item);
    let missile = stage.world().item(item);
    let missile = missile.filter(|item| item.kind == ItemKind::Missile.into());
    match missile.map(|missile| missile.values[3]) {
        None => return stage.act(&act("$p is not a valid missile.").hidden(), To::Actor),
        Some(fits) if fits != caliber => {
            let text = "You can't load $p in that sort of weapon.";
            return stage.act(&act(text).hidden(), To::Actor);
        }
        Some(_) => {}
    }
    comes_on(stage, who, item, Slot::Loaded);
    stage.act(&act("You load $p.").hidden(), To::Actor);
    stage.act(&act("$n loads $p."), To::Room);
    stage.world_mut().holds_back(who, ROUND);
}

/// `grab` and `hold`. They find a light also where they see nothing.
pub fn grab(stage: &mut impl Handling, who: CharacterId, argument: &[u8]) {
    let world = stage.world();
    let carried = Place::Carried(who);
    let item = one_name(argument).and_then(|name| unseen::item_in(world, carried, name));
    let Some(item) = item else {
        return stage.tell(who, "Hold what?\n\r");
    };
    let is = world.item(item);
    let is_a_light = is.is_some_and(|item| item.kind.known() == Some(ItemKind::Light));
    let shines = is.is_some_and(|item| Part::Light.takes(item.wear));
    if is_a_light {
        colon(stage, who, item_name(stage, item, who, false).to_vec());
        let part = if shines { Part::Light } else { Part::Held };
        put_on(stage, who, item, Some(part));
    } else if can_see_item(stage, who, item) {
        colon(stage, who, called(world, item).to_vec());
        put_on(stage, who, item, Some(Part::Held));
    } else {
        stage.tell(who, "You don't have such an object.\n\r");
    }
}

/// `quickdraw`: a weapon takes the place of what they have in their hand, or that hand is empty then.
/// It costs nothing and teaches nothing.
pub fn quick_draw(stage: &mut (impl Handling + Making), who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return stage.tell(who, "Quick draw what?\n\r");
    }
    let Some(weapon) = find::item(stage, who, Wanted::read(&name), Things::Carried) else {
        let act = Act::new("You don't seem to have the $T.", who).other(Other::Text(&name));
        return stage.act(&act, To::Actor);
    };
    let is = stage.world().item(weapon);
    if is.is_none_or(|item| item.kind.known() != Some(ItemKind::Weapon)) {
        let act = Act::new("You can't wield $o.", who).with(weapon);
        return stage.act(&act, To::Actor);
    }
    let is_quick = is_quick(stage, who);
    take_off(stage, who, Slot::Wielded, true);
    if !is_quick {
        stage.tell(who, "You fumble the attempt to change weapons.\n\r");
        let act = Act::new("$n fumbles an attempt to quickly change weapons.", who);
        stage.act(&act.hidden(), To::Room);
        return stage.world_mut().holds_back(who, 2 * ROUND);
    }
    // A program of what they had there can have taken this one from them.
    let world = stage.world();
    if world.worn(who, Slot::Wielded).is_none() && world.place(weapon) == Some(Place::Carried(who))
    {
        put_on(stage, who, weapon, Some(Part::Wielded));
    }
}

/// Nothing is drawn for a monster that was never taught anything.
fn is_quick(stage: &mut impl Making, who: CharacterId) -> bool {
    /// From here on they are as quick as they have learned to be.
    const QUICK: i32 = 20;
    let Parts { world, random, .. } = stage.parts();
    let dexterity = world.abilities_of(who).map_or(0, |has| has.dexterity());
    let learned = world.skill_of(who, Skill::QuickDraw).unwrap_or(0);
    let chance = i32::from(dexterity).min(QUICK) * i32::from(learned) / QUICK;
    world.can_know(who) && random.number(1, 101) <= chance
}

/// `remove`: a thing, `all`, or the numbers of some places, as `5,6`.
pub fn remove(stage: &mut impl Handling, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return stage.tell(who, "Remove what?\n\r");
    }
    if name == b"all" {
        for slot in Slot::ALL {
            take_off(stage, who, slot, false);
        }
        let act = Act::new("$n stops using $s equipment.", who).hidden();
        return stage.act(&act, To::Room);
    }
    let is_a_list = name
        .iter()
        .all(|byte| byte.is_ascii_digit() || *byte == b',');
    if is_a_list && name[0] != b',' {
        let numbers = name.split(|byte| *byte == b',');
        // Two commas end it.
        for typed in numbers.take_while(|typed| !typed.is_empty()) {
            let slot = number(typed).and_then(|number| usize::try_from(number).ok());
            let slot = slot.and_then(Slot::from_number);
            match slot.filter(|slot| stage.world().worn(who, *slot).is_some()) {
                Some(slot) => {
                    take_off(stage, who, slot, true);
                }
                None => not_worn(stage, who, typed),
            }
        }
        return;
    }
    let worn = |slot: &Slot| {
        let item = stage.world().worn(who, *slot)?;
        let names = stage.world().item(item)?.name.as_bytes();
        (can_see_item(stage, who, item) && find::is_named(&name, names)).then_some(())
    };
    match Slot::ALL.into_iter().find(|slot| worn(slot).is_some()) {
        Some(slot) => {
            take_off(stage, who, slot, true);
        }
        None => not_worn(stage, who, &name),
    }
}

fn not_worn(stage: &mut impl Handling, who: CharacterId, typed: &[u8]) {
    let line = [b"You aren't wearing ", typed, b"\n\r"].concat();
    stage.tell(who, &line);
}
