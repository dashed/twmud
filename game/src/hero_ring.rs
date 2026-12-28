//! The ring of the hero. The emperor hands one to whoever is the first in the list of heroes, and
//! whoever holds it gets all their strength back for experience: `mob_hero_ring` in spec_mobs.c and
//! `obj_hero_ring` in spec_obj.c, as patch 0369 has them.
//!
//! The wraith who fetches it from everybody else is [`crate::monsters::wraiths`].

use crate::calendar::Clock;
use crate::channels::log::{Entry, Gods, Subject, logs};
use crate::commands::{BOW, CommandNumber, GET, GIVE, first_that_counts, without_blanks};
use crate::fame;
use crate::find::{self, People, Things, Wanted, is_named, unseen};
use crate::newcomers::{self, Making};
use crate::recovery;
use crate::sight::{View, is_immortal};
use crate::speech::{Speaking, Tone, say};
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::{ItemFlags, MonsterFlags};
use crate::world::live::{CharacterId, Count, ItemId, Place, Slot, World};
use crate::world::number::ItemNumber;

pub const RING: ItemNumber = ItemNumber(3206);
/// What it takes for all their strength, but not from the immortal: `HERO_EXP_RESTORE`.
const PRICE: i64 = 10_000_000;

const STEAL: CommandNumber = CommandNumber::of("steal");
const USE: CommandNumber = CommandNumber::of("use");

// ---- The emperor ----

/// Somebody has typed a command where the emperor is. Whether it was for him.
pub fn emperor(
    game: &mut (impl Speaking + Clock + Making),
    emperor: CharacterId,
    who: CharacterId,
    command: CommandNumber,
) -> bool {
    let (world, now) = (game.world(), game.now());
    let is_somebody = world
        .character(who)
        .is_some_and(|who| !who.traits().flags.has(MonsterFlags::ISNPC));
    if world.item_kinds().find(RING).is_none() {
        if command.0 != 0 {
            let note = Entry::new(Subject::Programs, Gods::All, "The Hero Ring is missing!");
            logs(game, note);
        }
        return false;
    }
    if command != BOW || !is_somebody {
        return false;
    }
    let is_first = fame::is_the_first_hero(world, who, now);
    if is_first && !holds_one(game, who) {
        let made = newcomers::exact_item(RING, Place::Carried(who), &mut game.parts());
        let Ok(ring) = made else {
            return false;
        };
        let own = "As you bow, $N smiles and bestows upon you the $p.";
        let emperors = "As $N bows, you smile and hand over the $p.";
        let others = "As $n bows, $N smiles and hands the $p to $m.";
        meet(game, emperor, who, [own, emperors, others], Some(ring));
    } else {
        let own = "As you bow, $N smiles to you.";
        let emperors = "As $N bows, you smile to $M.";
        let others = "$N smiles as $n bows to $M.";
        meet(game, emperor, who, [own, emperors, others], None);
        let asks = b", I am looking for the hero of the land. Have you seen such a one?";
        let text = [unseen::real_names(game.world(), who), asks].concat();
        say(game, emperor, &text, Tone::Plain);
    }
    true
}

/// What whoever bows reads of it, the emperor, and everybody else.
fn meet(
    game: &mut impl Speaking,
    emperor: CharacterId,
    who: CharacterId,
    [own, emperors, others]: [&'static str; 3],
    ring: Option<ItemId>,
) {
    for (text, [actor, other], to) in [
        (own, [who, emperor], To::Actor),
        (emperors, [emperor, who], To::Actor),
        (others, [who, emperor], To::Room),
    ] {
        let act = Act::new(text, actor).towards(other).hidden();
        let act = ring.map_or(act.clone(), |ring| act.with(ring));
        game.act(&act, to);
    }
}

/// Whether one of the rings that they see is on them, or in something of theirs. Everything counts that
/// has this name, whatever kind it is of, but no more of them than there are rings.
fn holds_one(view: &impl View, who: CharacterId) -> bool {
    let world = view.world();
    (1..=count(world))
        .map_while(|which| nth(view, who, which))
        .any(|ring| world.holder(ring) == Some(who))
}

/// So many rings there are, also in the saves of players who are not here.
pub(crate) fn count(world: &World) -> i32 {
    world.item_count(RING).map_or(0, Count::all)
}

/// The how manieth of all that they see and that has this name, whatever kind it is of.
pub(crate) fn nth(view: &impl View, who: CharacterId, nth: i32) -> Option<ItemId> {
    let name = format!("{nth}.hero ring.");
    find::item(view, who, Wanted::read(name.as_bytes()), Things::World)
}

// ---- The ring ----

/// What somebody types for a ring.
#[derive(Clone, Copy)]
enum Meant<'a> {
    /// Any word that begins with `all`.
    All,
    One(Wanted<'a>),
}

/// Somebody has typed a command, and this behind it, where a ring lies or while they have one. Whether
/// that was for the ring.
///
/// Nobody but a god gets it off the floor or gives it away. There are ways around that, as in the C++
/// server: `get all` with empty hands, `get ring` with another ring in the hand, and `give ring to`.
pub fn ring(
    game: &mut (impl Stage + Clock),
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if ![GET, GIVE, STEAL, USE].contains(&command) {
        return false;
    }
    let (word, rest) = first_that_counts(argument);
    let meant = match &word[..] {
        [] => return false,
        [b'a', b'l', b'l', ..] => Meant::All,
        word => Meant::One(Wanted::read(word)),
    };
    let world = game.world();
    let Ok(ring) = named(world, who, command, meant) else {
        return false;
    };
    if command == USE {
        return uses(game, who);
    }
    let Some(ring) = ring else {
        return false;
    };
    let is_god = world.rank(who).trust.is_god();
    let is_free = world
        .item(ring)
        .is_some_and(|ring| !ring.flags.has(ItemFlags::NODROP));
    let act = |text| Act::new(text, who).with(ring);
    if command == GET {
        if is_god {
            return false;
        }
        let own = act("$p disintegrates when you try to pick it up!");
        game.act(&own, To::Actor);
        let others = act("$n tries to get $p, but it disintegrates in $s hand!");
        game.act(&others, To::Room);
        game.world_mut().remove_item(ring);
        return !matches!(meant, Meant::All);
    }
    let named = without_blanks(rest);
    let found = find::person(game, who, Wanted::read(named), People::Here);
    let Some(other) = found.filter(|_| !named.is_empty() && is_free) else {
        return false;
    };
    let towards = |text| Act::new(text, other).with(ring).towards(who);
    if command == STEAL {
        let own = act("You cannot seem to steal $p from $N.").towards(other);
        game.act(&own, To::Actor);
        game.act(&towards("$N tried to steal something from you!"), To::Actor);
        game.act(&towards("$N tried to steal something from $n!"), To::Room);
        return true;
    }
    if is_god {
        return false;
    }
    let own = act("You try to give $p to $N, but it vanishes!").towards(other);
    game.act(&own, To::Actor);
    let others = towards("$N tries to give $p to you, but it fades away!");
    game.act(&others, To::Actor);
    let all = act("As $n tries to give $p to $N, it vanishes!").towards(other);
    game.act(&all, To::Room);
    game.world_mut().remove_item(ring);
    !matches!(meant, Meant::All)
}

/// Only the entry with the assignment can act as the hero's ring.
fn is_the_ring(world: &World, item: ItemId) -> bool {
    let Some(thing) = world.item(item) else {
        return false;
    };
    world.item_kinds().indexed_number(thing.entry()) == Some(RING)
}

/// The ring that is meant, or none. An error if something else is meant that they carry, or nothing.
fn named(
    world: &World,
    who: CharacterId,
    command: CommandNumber,
    meant: Meant<'_>,
) -> Result<Option<ItemId>, ()> {
    let is_ring = |item: &ItemId| is_the_ring(world, *item);
    let counts = |item: &ItemId| {
        let of_a_kind = world
            .item(*item)
            .filter(|is| world.item_kinds().place(is.entry()).is_some());
        of_a_kind.is_some_and(|is| match meant {
            Meant::All => true,
            Meant::One(wanted) => is_named(wanted.name(), is.name.as_bytes()),
        })
    };
    let before = match meant {
        // Whoever carries nothing means nothing by it.
        Meant::All if world.carried_count(who) == 0 => usize::MAX,
        Meant::All => 0,
        Meant::One(wanted) => wanted.nth().checked_sub(1).ok_or(())? as usize,
    };
    let from = |place| world.items_in(place).filter(counts).skip(before);
    let mut ring = None;
    if command == GET {
        let floor = world.room_of(who).ok_or(())?;
        ring = from(Place::Room(floor)).find(is_ring);
        if ring.is_none() {
            return Err(());
        }
    }
    let mut carried = from(Place::Carried(who));
    let theirs = match meant {
        Meant::All => carried.find(is_ring),
        Meant::One(_) => match carried.next() {
            Some(other) if !is_ring(&other) => return Err(()),
            first => first,
        },
    };
    Ok(theirs.or(ring))
}

/// They hold up what they have in their hand. Whether it is a ring.
fn uses(game: &mut (impl Stage + Clock), who: CharacterId) -> bool {
    let (world, now) = (game.world(), game.now());
    let held = world.worn(who, Slot::Held);
    let is_ring = |ring: &ItemId| is_the_ring(world, *ring);
    let (Some(ring), Some(is)) = (held.filter(is_ring), world.character(who)) else {
        return false;
    };
    let act = |text| Act::new(text, who).with(ring).hidden();
    let to_others = |text| act(text).towards(who);
    let is_free = is_immortal(is, &world.rank(who));
    let left = is.life().experience().saturating_sub(PRICE);
    if !is_free && left < 0 {
        let own = act("As you hold the $o up, nothing happens...");
        game.act(&own, To::Actor);
        let others = "As $N holds $S $o up, $e gets an unhappy look upon $s face.";
        game.act(&to_others(others), To::Room);
        return true;
    }
    if !is_free {
        game.world_mut().is_robbed_of_experience(who, left);
    }
    for text in [
        "As you hold the $o up towards the heavens,",
        "you feel drained of energy but then...",
        "you feel a rush of power flow through you.",
    ] {
        game.act(&act(text), To::Actor);
    }
    let others = "As $N holds $S $o up towards the sky, an aura of power forms about $m.";
    game.act(&to_others(others), To::Room);
    if let Some(body) = recovery::body(game, who, now) {
        recovery::lacks_nothing(game.world_mut(), who, body.most());
    }
    true
}
