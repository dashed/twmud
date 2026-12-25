//! The forger, who makes one weapon of two: `clan_forger` in spec_rooms.c.

use super::{LIST, named, pays, tell_others};
use crate::commands::{CommandNumber, first_that_counts};
use crate::find::{self, Things, Wanted};
use crate::random::Random;
use crate::sight::is_immortal;
use crate::telling::{Line, Making, Telling};
use crate::world::code::ItemKind;
use crate::world::flags::ItemFlags;
use crate::world::live::{CharacterId, Edge, ItemId, ItemTraits, Place};
use crate::world::making::{WEAPON_SPELL, add_property};
use crate::world::number::ItemNumber;
use crate::world::template::{Effect, MOST_EFFECTS};

const FORGE: CommandNumber = CommandNumber::of("forge");

/// What the forger needs besides telling and the world.
pub trait Scene: Making {
    /// A new one of this kind comes to somebody, as `make_object` makes it. None if there is no such kind.
    fn gets_new(&mut self, who: CharacterId, kind: ItemNumber) -> Option<ItemId>;
}

/// The workpiece for a weapon that hurts like this, what becomes of it, and the word that means it then.
fn piece(edge: Edge) -> (ItemNumber, &'static str, &'static str) {
    match edge {
        Edge::Blunt => (ItemNumber(33), "'s deadly Mace", "mace "),
        Edge::Pierce => (ItemNumber(31), "'s demonic Dagger", "dagger "),
        Edge::Slash | Edge::Ranged => (ItemNumber(32), "'s forged Katana", "katana "),
    }
}

/// One of these on the floor goes into the weapon, and gives it a property: an ivory broach and a
/// sparkling jewel.
const JEWELS: [ItemNumber; 2] = [ItemNumber(2221), ItemNumber(18241)];

/// Spells for a whole room. The authors say that a weapon with the same one twice ends the server.
const FOR_ALL_HERE: [i64; 11] = [10, 23, 32, 34, 55, 71, 72, 96, 97, 110, 127];

const HOW: &str = "In order to forge, type:\n\r\tforge <weapon1 name> <weapon2 name>\n\r";

/// `forge sword katana`, for two things that somebody carries. Whether the forger takes a command.
pub fn command(
    game: &mut impl Scene,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    match command {
        LIST => {
            for line in [
                "The forger can attempt to create a new weapon from two weapons in your inventory \
                 - at a cost.\n\r",
                "Dropping an ivory broach in the room could add some magic to the weapon.\n\r",
                HOW,
            ] {
                game.tell(who, line);
            }
        }
        FORGE => {
            if let Err(why) = forge(game, who, argument) {
                game.tell(who, &why);
            }
        }
        _ => return false,
    }
    true
}

/// All of the effects of both, but no second one of [`FOR_ALL_HERE`].
fn effects_of(weapons: [&ItemTraits; 2]) -> Vec<Effect> {
    let mut all: Vec<Effect> = Vec::new();
    let both = weapons.into_iter().flat_map(|weapon| weapon.effects);
    for effect in both.filter(|effect| effect.on != 0) {
        let is_there = all.iter().any(|other| other.by == effect.by);
        if !(is_there && effect.on == WEAPON_SPELL && FOR_ALL_HERE.contains(&effect.by)) {
            all.push(effect);
        }
    }
    all
}

/// Takes out one after the other as chance wants it, until only one is left, which nobody gets.
fn drawn(mut effects: Vec<Effect>, random: &mut impl Random) -> Vec<Effect> {
    let mut drawn = Vec::new();
    while effects.len() > 1 {
        let place = random.number(0, effects.len() as i32 - 1);
        drawn.push(effects.remove(place as usize));
    }
    drawn
}

/// How many dice a weapon throws at most, times their sides.
fn damage(weapon: &ItemTraits) -> i32 {
    weapon.values[1].wrapping_mul(weapon.values[2])
}

fn root(of: i32) -> i32 {
    f64::from(of).sqrt() as i32
}

/// What the new weapon throws: how many dice, and how many sides they have.
type Dice = [i32; 2];

/// The dice of a weapon made of two that do so much at most, for somebody with this luck. It does more
/// than each of them. The second pair is what a god gets.
fn dice(
    damages: [i32; 2],
    level: u8,
    charisma: i32,
    is_great: bool,
    random: &mut impl Random,
) -> [Dice; 2] {
    let luck = random.percent();
    let (more_luck, more) = match is_great {
        true => {
            let more = (f64::from(level).sqrt() + f64::from(charisma / 2)) as i32;
            (more, (f64::from(more).sqrt() * 2.0) as i32)
        }
        false => (0, 2),
    };
    let best = damages[0].max(damages[1]);
    let sides = root(damages[0].wrapping_add(damages[1])) + more;
    let less = i32::from(sides > 10);
    let count = match luck {
        _ if luck < 20 - more_luck => sides - 2 - less,
        _ if luck < 60 + more_luck / 2 => sides - 1 - less,
        _ => sides + more,
    };
    let least = root(best);
    // Two that did no damage can leave none.
    let count = random.number(least, count.max(1).max(least)).max(1);
    let drawn = random.number(least, sides);
    // The server counts the sides up until it does more than either.
    let needed = best / count + 1;
    [[count, drawn.max(needed)], [sides, sides]]
}

/// The new weapon, or what somebody reads instead. Nothing has changed then, unless there is no workpiece.
fn forge(game: &mut impl Scene, who: CharacterId, argument: &[u8]) -> Result<(), Vec<u8>> {
    let (first, rest) = first_that_counts(argument);
    let (second, _) = first_that_counts(rest);
    if first.is_empty() || second.is_empty() {
        return Err(HOW.into());
    }
    let meant = |name: &[u8]| {
        let item = find::item(game, who, Wanted::read(name), Things::Carried);
        item.ok_or_else(|| [b"You have no item named ", name, b".\n\r"].concat())
    };
    let items = [meant(&first)?, meant(&second)?];
    let refuses = |text: &str| {
        let both = [&first[..], b" and ", &second[..]].concat();
        Err([&both[..], text.as_bytes()].concat())
    };
    if items[0] == items[1] {
        return refuses(" are the same weapon!\n\r");
    }
    let world = game.world();
    let (Some(is), [Some(one), Some(other)]) =
        (world.character(who), items.map(|item| world.item(item)))
    else {
        return Ok(());
    };
    let weapons: [&ItemTraits; 2] = [one, other];
    if weapons
        .iter()
        .any(|weapon| weapon.kind != ItemKind::Weapon.into())
    {
        return refuses(" are not both weapons!\n\r");
    }
    let has = |flag| weapons.map(|weapon| weapon.flags.has(flag));
    if has(ItemFlags::PURE_CLASS).contains(&true) {
        let text = "The Forger whispers, 'Are you crazy? \
                    Tampering with PURE items would anger the gods!'\n\r";
        return Err(text.into());
    }
    let edges = weapons.map(ItemTraits::edge);
    if edges[0] != edges[1] {
        let [one, other] = edges.map(Edge::name);
        let text = format!("The weapons need to be of the same damage type! {one}!={other}\n\r");
        return Err(text.into());
    }
    let (name, their) = named(game, who);
    if !weapons.iter().all(|weapon| weapon.is_kept()) {
        let start = b"You can't forge godly items, ";
        return Err([start, &name[..], b"!\n\r"].concat());
    }
    let is_rare = has(ItemFlags::RARE);
    if is_rare.contains(&true) {
        let name = if is_rare[0] { &first } else { &second };
        let end = b" is too rare to be tampered with!\n\r";
        return Err([&name[..], end].concat());
    }
    let mut cost = 100_000;
    if weapons.iter().all(|weapon| weapon.cost >= 0) {
        cost = weapons[0]
            .cost
            .wrapping_add(weapons[1].cost)
            .wrapping_add(cost);
    }
    let rank = world.rank(who);
    let (is_god, is_great) = (rank.trust != 0, is_immortal(is, &rank));
    let effects = effects_of(weapons);
    let damages = weapons.map(damage);
    let levels = weapons.map(|weapon| weapon.level);
    let flags = weapons.map(|weapon| weapon.flags.0);
    let level = is.life().level();
    let charisma = world.numbers_of(who).map_or(0, |has| has.charisma.into());
    if !is_god && !pays(game, who, cost.max(0).unsigned_abs()) {
        let text = format!(
            "The Forger says, 'You can not afford to forge these weapons! \
             It costs {cost} coins.'\n\r"
        );
        return Err(text.into());
    }
    let effects = drawn(effects, game.random());
    let (piece, title, word) = piece(edges[0]);
    let Some(made) = game.gets_new(who, piece) else {
        game.log(b"screwup in clan_forger");
        return Err("The Forger screwed up...".into());
    };
    // One in a hundred gets lost.
    let effects = effects.into_iter().take(MOST_EFFECTS);
    let effects = effects.map(|effect| (game.random().percent() < 100).then_some(effect));
    let effects: Vec<Option<Effect>> = effects.collect();
    if let Some(weapon) = game.world_mut().item_mut(made) {
        for (slot, effect) in weapon.effects.iter_mut().zip(effects) {
            *slot = effect.unwrap_or(*slot);
        }
    }
    adds_a_jewel(game, who, made);
    let is_higher = levels.iter().any(|level| *level > 89);
    let [dice, of_a_god] = dice(damages, level, charisma, is_higher, game.random());
    if let Some(weapon) = game.world_mut().item_mut(made) {
        weapon.flags = ItemFlags(match is_great {
            true => flags[0],
            false => flags[0] | flags[1] | ItemFlags::RARE.0,
        });
        [weapon.values[1], weapon.values[2]] = if is_great { of_a_god } else { dice };
        weapon.encumbrance = 33;
        weapon.level = levels[0].max(levels[1]);
        (weapon.cost, weapon.rent, weapon.weight) = (100_000, 999.into(), 5.into());
        weapon.short_description = [&name[..], title.as_bytes()].concat().into();
        weapon.name = [word.as_bytes(), &name.to_ascii_lowercase()]
            .concat()
            .into();
    }
    for item in items {
        game.world_mut().remove_item(item);
    }
    let own = "The Forger takes your items, and heats them up in the magical hearth.\n\r";
    game.tell(who, own);
    let end = b"'s items, and puts them in the magical hearth.\n\r";
    let text = [b"The Forger takes ", &name[..], end].concat();
    tell_others(game, who, Line::Plain(&text));
    let own = "After some time the Forger smiles and says, \
               'Your item has been successfully crafted!'\n\r";
    game.tell(who, own);
    if !is_great {
        let text = format!(
            "The Forger takes away {cost} of your coins, and hands over your new weapon.\n\r"
        );
        game.tell(who, text.as_bytes());
    }
    let start = [b"The Forger gives ", &name[..], b" ", their].concat();
    let text = [&start[..], b" newly crafted weapon!\n\r"].concat();
    tell_others(game, who, Line::Plain(&text));
    Ok(())
}

/// The first jewel on the floor is gone, and the weapon has a property.
fn adds_a_jewel(game: &mut impl Scene, who: CharacterId, weapon: ItemId) {
    let world = game.world();
    let floor = world.room_of(who).map(Place::Room);
    let is_jewel = |item: &ItemId| {
        let number = world.item(*item).map(|item| item.number());
        number.is_some_and(|number| JEWELS.contains(&number))
    };
    let jewel = floor.and_then(|floor| world.items_in(floor).find(is_jewel));
    let Some(jewel) = jewel else {
        return;
    };
    let (world, random) = game.parts();
    if let Some(weapon) = world.item_mut(weapon) {
        add_property(weapon, random);
    }
    world.remove_item(jewel);
}
