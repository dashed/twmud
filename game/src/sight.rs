//! Who sees whom, and who sees the room that they are in.

use rules::position::Position;

use crate::world::flags::{AffectFlags, ItemFlags, MonsterFlags};
use crate::world::live::{Character, CharacterId, ItemId, Kind, Light, RoomId, World};

#[cfg(kani)]
mod proofs;

/// What the record of a player says of them. [`Character`] does not have it yet: it comes with the
/// saves and the commands of gods.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rank {
    /// How much of a god they are, or 0: `trust`.
    pub trust: i32,
    /// A god who may see everybody: the group of commands `GCMD_HIGH`.
    pub sees_everybody: bool,
    /// Only a trust from here on sees them, or somebody who sees the unseen up to it.
    pub unseen_below: i32,
    pub sees_unseen: i32,
    /// `PLR_MASK`
    pub masked: bool,
    /// `PLR_STEALTH`
    pub stealthy: bool,
    /// `PLR_BRUJAH`
    pub brujah: bool,
    /// They have the levels of one class only, and it is this one.
    pub pure_thief: bool,
    pub pure_psionicist: bool,
}

/// The world, and what one needs besides to say who sees what in it.
pub trait View {
    fn world(&self) -> &World;
    fn rank(&self, who: CharacterId) -> Rank;
    /// Neither sun nor moon reaches the room now.
    fn night(&self, room: RoomId) -> bool;

    fn light(&self, room: RoomId) -> Light {
        self.world().light(room, self.night(room))
    }
}

/// Whether somebody sees another now.
pub fn can_see(view: &impl View, viewer: CharacterId, other: CharacterId) -> bool {
    let world = view.world();
    let looks = |who| Looks::new(view, who);
    let light = |who| world.room_of(who).map(|room| view.light(room));
    match (looks(viewer), looks(other)) {
        (Some(looks), Some(others)) => sees(&looks, light(viewer), &others, light(other)),
        _ => false,
    }
}

/// Whether somebody sees the room that they are in now, on the screen and on the map of their client.
pub fn can_see_room(view: &impl View, who: CharacterId) -> bool {
    let world = view.world();
    let (Some(is), Some(room)) = (world.character(who), world.room_of(who)) else {
        return false;
    };
    let Some(looks) = Looks::new(view, who) else {
        return false;
    };
    sees_room(&looks, is.life().position().known(), view.light(room))
}

/// A player, also in the shape of a monster: `IS_PC`.
pub fn is_player(who: &Character) -> bool {
    who.kind() == Kind::Player || who.traits().flags.has(MonsterFlags::POLYSELF)
}

/// `IS_IMMORTAL`
pub fn is_immortal(who: &Character, rank: &Rank) -> bool {
    match is_player(who) {
        true => rank.trust != 0,
        false => who.traits().flags.has(MonsterFlags::IMMORTAL),
    }
}

/// The trust that somebody has over others. No monster has any, whoever is in it: `TRUST`.
pub fn trust(who: &Character, rank: &Rank) -> i32 {
    match who.kind() {
        Kind::Player => rank.trust,
        Kind::Monster(_) => 0,
    }
}

/// What a character is like, as far as seeing and being seen depends on it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Looks {
    /// A god who may see everybody: the group of commands `GCMD_HIGH`.
    pub sees_everybody: bool,
    /// `IS_IMMORTAL`.
    pub immortal: bool,
    /// The trust of a god, or 0; a monster has none.
    pub trust: i32,
    /// Only a trust from here on sees them, or somebody with [`Looks::sees_unseen`].
    pub unseen_below: i32,
    pub sees_unseen: i32,
    /// `PLR_MASK`.
    pub masked: bool,
    pub blind: bool,
    pub great_sight: bool,
    pub true_sight: bool,
    pub infravision: bool,
    pub hidden: bool,
    pub invisible: bool,
    pub detects_invisible: bool,
    /// They have the levels of one class only, and it is this one.
    pub pure_thief: bool,
    pub pure_psionicist: bool,
    /// The highest of their levels.
    pub level: i32,
}

impl Looks {
    /// None if they are gone.
    pub fn new(view: &impl View, id: CharacterId) -> Option<Looks> {
        let who = view.world().character(id)?;
        let flags = view.world().flags_of(id)?.affected;
        let is = |flag| flags.has(flag);
        let rank = &view.rank(id);
        Some(Looks {
            sees_everybody: rank.sees_everybody,
            immortal: is_immortal(who, rank),
            trust: trust(who, rank),
            unseen_below: rank.unseen_below,
            sees_unseen: rank.sees_unseen,
            masked: rank.masked,
            blind: is(AffectFlags::BLIND),
            great_sight: is(AffectFlags::GREAT_SIGHT),
            true_sight: is(AffectFlags::TRUE_SIGHT),
            infravision: is(AffectFlags::INFRAVISION),
            hidden: is(AffectFlags::HIDE),
            invisible: is(AffectFlags::INVISIBLE),
            detects_invisible: is(AffectFlags::DETECT_INVISIBLE),
            pure_thief: rank.pure_thief,
            pure_psionicist: rank.pure_psionicist,
            level: who.life().level().into(),
        })
    }
}

/// Whether somebody sees another: `CAN_SEE`. The light is that of the room which each is in;
/// whoever is in none neither sees nor is seen, but by gods.
pub fn sees(viewer: &Looks, light: Option<Light>, other: &Looks, others: Option<Light>) -> bool {
    if viewer.sees_everybody {
        return true;
    }
    if other.unseen_below > viewer.trust.max(viewer.sees_unseen) {
        return false;
    }
    if viewer.immortal {
        return true;
    }
    let (Some(light), Some(others)) = (light, others) else {
        return false;
    };
    if other.masked || viewer.blind {
        return false;
    }
    // Nobody finds a pure thief who hides, but a pure psionicist with great sight.
    if other.hidden && other.pure_thief {
        return viewer.great_sight && viewer.pure_psionicist;
    }
    // These two also see in the dark.
    if viewer.great_sight {
        return true;
    }
    if other.hidden {
        return false;
    }
    if viewer.true_sight {
        return true;
    }
    if other.invisible && !(viewer.detects_invisible && viewer.level >= other.level - 30) {
        return false;
    }
    viewer.infravision || (light.shows_people() && others.shows_people())
}

/// Whether somebody sees the room around them. No
/// position is known for a number above all those that have a name, and whoever has one is awake.
pub fn sees_room(viewer: &Looks, position: Option<Position>, light: Light) -> bool {
    let awake = position.is_none_or(|position| position > Position::Sleeping);
    awake
        && !viewer.blind
        && (light.shows_people() || viewer.immortal || viewer.great_sight || viewer.true_sight)
}

/// Whether somebody sees an item, wherever it is.
pub fn can_see_item(view: &impl View, viewer: CharacterId, item: ItemId) -> bool {
    let world = view.world();
    let (Some(looks), Some(item)) = (Looks::new(view, viewer), world.item(item)) else {
        return false;
    };
    let light = world.room_of(viewer).map(|room| view.light(room));
    sees_item(&looks, light, item.flags.has(ItemFlags::INVISIBLE))
}

/// Whether somebody sees an item: `CAN_SEE_OBJ`. The light is that of the room which they are in.
/// Who is in none sees nothing by it.
pub fn sees_item(viewer: &Looks, light: Option<Light>, invisible: bool) -> bool {
    if viewer.immortal {
        return true;
    }
    if viewer.blind {
        return false;
    }
    viewer.great_sight
        || (!invisible || viewer.detects_invisible) && light.is_some_and(Light::shows_items)
}
