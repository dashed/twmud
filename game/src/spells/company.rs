//! Spells after which somebody is with the caster who was not in the game before: the dead get up, a
//! stone or some armor becomes a being, a mount comes out of a flash. What it is like then is for
//! [`World::builds`](crate::world::live::World::builds).

use super::makes::has_no_such_kind;
use super::working::{Around, Magic, Working, is_around, level_of, reads};
use crate::channels::log::all_gods_read;
use crate::commands::first_that_counts;
use crate::effects::worn::{better_armor, built_in};
use crate::find::best_named;
use crate::following::{by_magic, charm, has_place};
use crate::leaving::{self, Leaver};
use crate::movement::come_into;
pub(super) use crate::newcomers::monster_or_log as new;
use crate::random::Random;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{MonsterFlags, RoomFlags, WearFlags};
use crate::world::live::{
    Build, CannotFollow, CannotMount, CharacterId, Charm, Item, ItemId, Place, Strikes, World,
};
use crate::world::number::{ItemNumber, MonsterNumber};
use rules::position::Position;

/// Somebody dead gets up and follows the caster, with all that was in the corpse.
#[derive(Clone, Copy, Debug)]
pub struct Raises {
    /// What the log calls it, if the world has no such monster.
    called: &'static str,
    kind: MonsterNumber,
    /// What the others in the room read of the caster, and then of the monster.
    begins: &'static str,
    rises: &'static str,
    /// Whether nobody reads that who does not see the caster.
    is_hidden: bool,
    /// What stands in the room behind the name of the corpse.
    looks: &'static str,
    /// How much worse the caster is after it.
    leans: i32,
    /// Of the dice for its hit points, one more than the level.
    sides: i32,
    /// The caster gives it so many parts of what is good or bad in them, by luck: one that is good
    /// takes that from its hit points, and any other one adds it.
    shares: [i32; 2],
    /// Its level is this part of that of the caster.
    level: u8,
    strikes: bool,
}

/// What animate dead calls up: `VMOB_ZOM_PET`.
pub(crate) const ZOMBIE: MonsterNumber = MonsterNumber(109);

pub const ANIMATE: Raises = Raises {
    called: "animate dead",
    kind: ZOMBIE,
    begins: "With mystic power, $n animates a corpse.",
    rises: "$N slowly rises from the ground.",
    is_hidden: true,
    looks: " is here, slowly animating\n\r",
    leans: 10,
    sides: 8,
    shares: [4, 2],
    level: 2,
    strikes: false,
};

pub const POSSESS: Raises = Raises {
    called: "possession",
    kind: MonsterNumber(666),
    begins: "$n summons a spirit from another plane to possess the corpse.",
    rises: "$N rises and lets out a furiously insane shriek.",
    is_hidden: false,
    looks: " is here, grinning evilly\n\r",
    leans: 20,
    sides: 16,
    shares: [2, 1],
    level: 1,
    strikes: true,
};

pub(super) fn raise(stage: &mut impl Magic, working: &Working, corpse: ItemId, raises: &Raises) {
    let caster = working.caster;
    let is_corpse = { stage.world().item(corpse) }.is_some_and(|item| item.corpse().is_some());
    if !is_corpse {
        return reads(stage, caster, "That is not a corpse!\n\r");
    }
    if !has_place(stage, caster) {
        return;
    }
    let Some(who) = calls(stage, caster, raises.kind, raises.called) else {
        return;
    };
    let act = Act::new(raises.begins, caster).hidden();
    stage.act(&act, To::Room);
    let act = Act::new(raises.rises, caster).towards(who);
    let act = if raises.is_hidden { act.hidden() } else { act };
    stage.act(&act, To::Room);
    comes(stage, caster, who);
    follows_for_good(stage, caster, who);

    let world = stage.world();
    let alignment = world
        .character(caster)
        .map_or(0, |is| is.traits().alignment);
    let [least, most] = raises.shares.map(|part| alignment.abs() / part);
    let level = level_of(world, caster);
    let mut looks = world.item(corpse).map_or_else(Vec::new, |corpse| {
        corpse.short_description.as_bytes().to_vec()
    });
    looks.extend(raises.looks.as_bytes());
    let share = stage.random().number(least, most);
    let share = if alignment > 0 { -share } else { share };
    let points = stage
        .random()
        .dice(i32::from(working.level) + 1, raises.sides);
    let most = (points + share).max(1);
    stage.world_mut().builds(
        who,
        Build {
            level: level / raises.level,
            hit_points: Some([most, most / 2]),
            strikes: raises.strikes.then(|| Strikes {
                hits: (level / 5).into(),
                hurts: (level / 5).into(),
                dice: (level / 10).cast_signed(),
                sides: (level / 10).cast_signed(),
                blows: (level / 10).max(1).into(),
            }),
            is_undead: true,
            looks: Some(looks.into()),
            ..Build::default()
        },
    );
    empties(stage.world_mut(), corpse, who);
    stage.world_mut().leans(caster, -raises.leans);
    stage.world_mut().remove_item(corpse);
}

/// All that is in a corpse is with somebody now.
pub(super) fn empties(world: &mut World, corpse: ItemId, who: CharacterId) {
    let inside: Vec<_> = world.items_in(Place::Inside(corpse)).collect();
    for item in inside {
        let put = world.put(item, Place::Carried(who));
        debug_assert!(put.is_ok(), "both are in the world");
    }
}

/// A being out of a stone that the caster holds: `cast_conjure_elemental` in spells.c.
pub(super) fn conjure(stage: &mut impl Magic, working: &Working, words: &[u8]) {
    let caster = working.caster;
    let (word, _) = first_that_counts(words);
    let (kind, stone) = match word.to_ascii_lowercase().as_slice() {
        b"fire" => (10, 5233),
        b"water" => (11, 5230),
        b"earth" => (12, 5239),
        b"air" => (13, 5243),
        _ => return reads(stage, caster, NO_SUCH),
    };
    let Some(held) = stage.world().worn(caster, Slot::Held) else {
        let text = "You must be holding the correct elemental stone.\n\r";
        return reads(stage, caster, text);
    };
    // It is no longer in their hand, whatever comes of it.
    stage.world_mut().take_off(caster, &[Slot::Held]);
    let number = stage.world().item(held).map(Item::number);
    if number != Some(ItemNumber(stone)) {
        let text = "You must have the correct elemental stone to do this.\n\r";
        return reads(stage, caster, text);
    }
    let Some(who) = new(stage, MonsterNumber(kind)) else {
        return reads(stage, caster, NO_SUCH);
    };

    let text = "$n gestures, and $p dissolves into a large cloud of smoke!";
    stage.act(&Act::new(text, caster).with(held).hidden(), To::Room);
    let text = "You gesture, and $p dissolves into a large cloud of smoke!";
    stage.act(&Act::new(text, caster).with(held).hidden(), To::Actor);
    stage.world_mut().remove_item(held);
    comes(stage, caster, who);
    let text = "The cloud quickly dissipates revealing $n!";
    stage.act(&Act::new(text, who).hidden(), To::Room);
    let level = level_of(stage.world(), caster);
    let most = i32::from(level) * 10;
    let build = Build {
        level: level / 2,
        hit_points: Some([most, most]),
        ..Build::default()
    };
    stage.world_mut().builds(who, build);
    let bond = by_magic(stage.world(), who, caster, Skill::ConjureElemental, -2);
    if let Some(bond) = bond {
        follows(stage, caster, who, bond);
    }
}

/// An animal of the wilds or a monster of another plane: `cast_ansum` and `cast_monsum` in spells.c.
#[derive(Clone, Copy, Debug)]
pub struct Summons {
    /// What it is called, from which level on somebody can call it, and its number.
    kinds: [(&'static str, u8, i32); 7],
    is_wild: bool,
    /// Of the log, if the world has no such monster. The caster reads nothing then.
    called: &'static str,
    around: &'static str,
    own: &'static str,
}

pub const MONSTERS: Summons = Summons {
    kinds: [
        ("goblin", 5, 300),
        ("orc", 10, 301),
        ("kobold", 15, 302),
        ("bugbear", 20, 303),
        ("cockatrice", 25, 304),
        ("griffin", 30, 305),
        ("behir", 50, 306),
    ],
    is_wild: false,
    called: "monsum",
    around: "$n waves $s hand, and $N appears!",
    own: "You wave your hand, and $N appears!",
};

pub const ANIMALS: Summons = Summons {
    kinds: [
        ("fox", 5, 29000),
        ("owl", 10, 29001),
        ("stag", 15, 29002),
        ("cougar", 20, 29003),
        ("grizzly", 25, 29004),
        ("treant", 30, 29005),
        ("giant", 50, 29006),
    ],
    is_wild: true,
    called: "ansum",
    around: "$n waves $s hand, and summons $N from the wilds!",
    own: "You summon $N from the wilds!",
};

pub(super) fn summon(stage: &mut impl Magic, working: &Working, summons: &Summons, words: &[u8]) {
    let caster = working.caster;
    if !has_place(stage, caster) {
        return;
    }
    let world = stage.world();
    let room = world.room_of(caster).and_then(|room| world.room(room));
    let is_inside = room.is_some_and(|room| room.flags.has(RoomFlags::INDOORS));
    if summons.is_wild && !is_around(stage, caster, Around::Wilds) {
        let text = "You must be in the wilderness to summon your animals friends.\n\r";
        return reads(stage, caster, text);
    }
    let level = level_of(stage.world(), caster);
    let (word, _) = first_that_counts(words);
    let Some(kind) = best_named(&summons.kinds, &word, level) else {
        return reads(stage, caster, "Could not find anything like that.\n\r");
    };
    let Some(who) = new(stage, MonsterNumber(*kind)) else {
        let text = format!("bad mob vnum in {}", summons.called);
        return all_gods_read(stage, &text);
    };
    let called = stage.world().character(who);
    let is_huge = called.is_some_and(|is| is.traits().flags.has(MonsterFlags::HUGE));
    if is_huge && is_inside {
        let text = "You attempt to summon a creature but this area is too small for it to fit!\n\r";
        reads(stage, caster, text);
        let gone = leaving::leaves(stage, Leaver::Monster(who));
        debug_assert!(gone.is_ok(), "nobody has seen it, and it has nothing");
        return;
    }
    comes(stage, caster, who);
    let act = |text| Act::new(text, caster).towards(who);
    stage.act(&act(summons.around), To::Room);
    stage.act(&act(summons.own), To::Actor);
    let build = Build {
        level: level / 2,
        ..Build::default()
    };
    stage.world_mut().builds(who, build);
    if let Some(bond) = by_magic(stage.world(), who, caster, working.spell, -4) {
        follows(stage, caster, who, bond);
    }
}

const NO_SUCH: &str = "There are no elementals of that type available.\n\r";

/// A spectre comes from another plane: `do_phantasmal_killer` in skills.c. It costs its master next to no
/// mana, as that is up to its level before it gets another one.
pub(super) fn phantasm(stage: &mut impl Magic, working: &Working) -> Option<CharacterId> {
    let caster = working.caster;
    let Some(who) = new(stage, MonsterNumber(29600)) else {
        all_gods_read(stage, "screwup in phantasmal killer.");
        let text = "This skill is experiencing technical difficulty.\n\r";
        reads(stage, caster, text);
        return None;
    };
    comes(stage, caster, who);
    let act = |text| Act::new(text, caster).towards(who);
    stage.act(&act("You've summoned $N.\n\r"), To::Actor);
    let text = "$n summons $N from the spirit world!";
    stage.act(&act(text).hidden(), To::Room);
    if let Some(bond) = by_magic(stage.world(), who, caster, working.spell, -4) {
        follows(stage, caster, who, bond);
    }
    let level = level_of(stage.world(), caster);
    let most = i32::from(level) * 5;
    // The skill leaves the damage bonus and the sides of the dice as the ghost had them.
    let own = stage.world().character(who)?.causes().own();
    let build = Build {
        level: level / 2,
        is_warrior: true,
        hit_points: Some([most, most]),
        strikes: Some(Strikes {
            hits: (level / 5).into(),
            hurts: own.damage_bonus,
            dice: (level / 5).cast_signed(),
            sides: own.sides,
            blows: (level / 10).into(),
        }),
        ..Build::default()
    };
    stage.world_mut().builds(who, build);
    Some(who)
}

/// The pieces of armor that make a golem, in the order in which the server asks what a thing is, and how
/// much of its armor each gives.
const PIECES: [(WearFlags, i32); 6] = [
    (WearFlags::WEAR_HEAD, 1),
    (WearFlags::WEAR_FEET, 1),
    (WearFlags::WEAR_BODY, 3),
    (WearFlags::WEAR_LEGS, 2),
    (WearFlags::WEAR_ARMS, 2),
    (WearFlags::WEAR_HANDS, 1),
];

/// A golem out of the armor that lies there.
pub(super) fn assemble(stage: &mut impl Magic, working: &Working) {
    let caster = working.caster;
    if !is_around(stage, caster, Around::Wilderness) {
        let text = "You have to be in the wilderness to use mother nature's creation power!";
        return reads(stage, caster, text);
    }
    let Some(pieces) = pieces_around(stage.world(), caster) else {
        let text = "You don't have all the correct pieces of armor!\n\r";
        return reads(stage, caster, text);
    };
    let Some(who) = calls(stage, caster, MonsterNumber(29604), "golem") else {
        return;
    };
    comes(stage, caster, who);
    // They see it before it has in it what the armor gives: that can make it invisible.
    let text = "$n waves $s hands over a pile of armor on the ground...";
    stage.act(&Act::new(text, caster).hidden(), To::Room);
    let text = "You wave your hands over a pile of armor...";
    stage.act(&Act::new(text, caster).hidden(), To::Actor);
    let text = "The armor flys together to form a humanoid figure!";
    stage.act(&Act::new(text, caster).hidden(), To::Room);
    let text = "$N is quickly assembled from the pieces of armor!";
    stage.act(&Act::new(text, caster).towards(who).hidden(), To::Actor);

    let world = stage.world();
    let of = |(piece, (_, share)): (&ItemId, &(_, i32))| {
        world.item(*piece).map_or(0, |piece| piece.values[0]) * share
    };
    let armor: i32 = pieces.iter().zip(&PIECES).map(of).sum();
    let level = level_of(world, caster);
    let mut has_in_it: Vec<_> = [better_armor(armor)].into();
    for place in [1, 5, 2, 4, 3, 0] {
        let piece = world.item(pieces[place]);
        has_in_it.extend(piece.into_iter().flat_map(built_in));
    }
    let most = stage.random().dice(armor / 5, level.into());
    let build = Build {
        level,
        hit_points: Some([most, most]),
        strikes: Some(Strikes {
            hits: (armor / 10) as i16,
            hurts: (armor / 10) as i16,
            dice: (level / 10).cast_signed(),
            sides: (level / 10).cast_signed(),
            blows: (level / 15).max(1).into(),
        }),
        has_in_it,
        ..Build::default()
    };
    stage.world_mut().builds(who, build);
    for piece in pieces {
        stage.world_mut().remove_item(piece);
    }
    follows_for_good(stage, caster, who);
}

/// The first thing on the floor for each of the [`PIECES`]. One thing is only one of them, whatever
/// else it covers.
fn pieces_around(world: &World, caster: CharacterId) -> Option<[ItemId; PIECES.len()]> {
    let room = world.room_of(caster)?;
    let mut found = [None; PIECES.len()];
    for item in world.items_in(Place::Room(room)) {
        let Some(is) = world
            .item(item)
            .filter(|is| is.kind == ItemKind::Armor.into())
        else {
            continue;
        };
        let mut places = found.iter_mut().zip(&PIECES);
        let free = places.find(|(place, (covers, _))| place.is_none() && is.wear.has(*covers));
        if let Some((place, _)) = free {
            *place = Some(item);
        }
    }
    let [a, b, c, d, e, f] = found;
    Some([a?, b?, c?, d?, e?, f?])
}

/// A mount for the caster, who sits on it at once.
pub(super) fn mount(stage: &mut impl Magic, working: &Working) {
    let caster = working.caster;
    let world = stage.world();
    let alignment = world
        .character(caster)
        .map_or(0, |is| is.traits().alignment);
    let kind = match (working.level, alignment) {
        (..12, _) => 29613,
        (12..18, _) => 29612,
        (18..24, _) => 29611,
        (24..30, _) => 29610,
        (_, 350..) => 29614,
        (_, ..=-350) => 29615,
        _ => 29616,
    };
    let Some(who) = calls(stage, caster, MonsterNumber(kind), "mount spell") else {
        return;
    };
    comes(stage, caster, who);
    let text = "In a flash of light, $n appears.";
    stage.act(&Act::new(text, who), To::Room);
    reads(stage, caster, "You hop on your mount's back.\n\r");
    // They ride only one at a time.
    stage.world_mut().dismount(caster, Position::Standing);
    // The mount has just come to them, and nobody else has seen it.
    let _: Result<(), CannotMount> = stage.world_mut().ride(caster, who);
}

/// A new monster of this kind, which is nowhere yet.
pub(super) fn calls(
    stage: &mut impl Magic,
    caster: CharacterId,
    kind: MonsterNumber,
    spell: &str,
) -> Option<CharacterId> {
    let called = new(stage, kind);
    if called.is_none() {
        has_no_such_kind(stage, caster, spell);
    }
    called
}

/// It is in the room of the caster now. Magic gives it no mana.
pub(super) fn comes(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) {
    let world = stage.world_mut();
    let Some(room) = world.room_of(caster) else {
        return;
    };
    let mana = world.character(who).map_or(0, |is| is.energy().mana());
    world.pay_mana(who, mana.into());
    let came = come_into(stage, who, room);
    debug_assert!(came.is_ok(), "the caster is there, so the zone is awake");
}

/// It follows the caster and obeys, and no spell has to last for that.
fn follows_for_good(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) {
    follows(stage, caster, who, Charm::ForGood);
}

pub(super) fn follows(stage: &mut impl Magic, caster: CharacterId, who: CharacterId, bond: Charm) {
    // It has just come, so nobody follows it.
    let _: Result<(), CannotFollow> = charm(stage, who, caster, bond);
}
