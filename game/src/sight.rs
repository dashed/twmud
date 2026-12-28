//! Who sees whom, and who sees the room that they are in.

use rules::position::Position;

use crate::class::Class;
use crate::commands::{Group, Groups};
use crate::moment::{Deaths, Holds};
use crate::world::flags::{AffectFlags, ItemFlags, PlayerFlags};
use crate::world::live::{Character, CharacterId, ItemId, Light, RoomId, Settled, World};
use crate::world::trust::Trust;

#[cfg(kani)]
mod proofs;

/// What counts, when somebody asks who sees whom, of what a player has and a god sets.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rank {
    /// No monster has any, whoever is in it: `TRUST`.
    pub trust: Trust,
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
///
/// A view always asks its world who is still there and who has died.
/// The server that runs programs cannot supply another answer of its own.
///
/// ```compile_fail,E0119
/// use game::moment::Holds;
/// use game::sight::View;
/// use game::world::live::{CharacterId, RoomId, World};
/// struct Also(World);
/// impl View for Also {
///     fn world(&self) -> &World { &self.0 }
///     fn night(&self, _: RoomId) -> bool { false }
/// }
/// impl Holds<CharacterId> for Also {
///     fn holds(&self, _: CharacterId) -> bool { true }
/// }
/// ```
pub trait View {
    fn world(&self) -> &World;
    /// Neither sun nor moon reaches the room now.
    fn night(&self, room: RoomId) -> bool;

    fn light(&self, room: RoomId) -> Light {
        self.world().light(room, self.night(room))
    }

    /// The room in which somebody sees and is seen. It is the one in which they are, but for whoever
    /// looks into another one, or does something there from here.
    fn stands(&self, who: CharacterId) -> Option<RoomId> {
        self.world().room_of(who)
    }
}

impl<V: View + ?Sized> Holds<CharacterId> for V {
    fn holds(&self, who: CharacterId) -> bool {
        self.world().holds(who)
    }
}

impl<V: View + ?Sized> Holds<ItemId> for V {
    fn holds(&self, item: ItemId) -> bool {
        self.world().holds(item)
    }
}

impl<V: View + ?Sized> Deaths<CharacterId> for V {
    type Death = Settled;

    fn who_died(&self, death: &Settled) -> CharacterId {
        self.world().who_died(death)
    }

    fn is_dead(&self, who: CharacterId) -> bool {
        self.world().is_dead(who)
    }
}

impl World {
    /// Whoever has another shape is no god in it. The settings and the classes go along. Who sees a body
    /// and whom it sees belongs to that one alone.
    pub fn rank(&self, who: CharacterId) -> Rank {
        let Some(is) = self.character(who) else {
            return Rank::default();
        };
        let own = is.player().map(|player| &player.rank);
        let has = |flag| self.has_chosen(who, flag);
        let classes = self.classes_of(who).unwrap_or_default();
        let is_purely = |class| classes.is_pure() && classes.set.has(class);
        Rank {
            trust: own
                .map(|own| Trust::from_number(own.trust))
                .unwrap_or_default(),
            sees_everybody: own.is_some_and(|own| Groups(own.god.commands.into()).has(Group::High)),
            unseen_below: self.unseen_below(who).into(),
            sees_unseen: is.sees_unseen(),
            masked: has(PlayerFlags::MASK),
            stealthy: has(PlayerFlags::STEALTH),
            brujah: has(PlayerFlags::BRUJAH),
            pure_thief: is_purely(Class::Thief),
            pure_psionicist: is_purely(Class::Psionicist),
        }
    }
}

/// Whether somebody sees another now.
pub fn can_see(view: &impl View, viewer: CharacterId, other: CharacterId) -> bool {
    let looks = |who| Looks::new(view, who);
    let light = |who| view.stands(who).map(|room| view.light(room));
    match (looks(viewer), looks(other)) {
        (Some(looks), Some(others)) => sees(&looks, light(viewer), &others, light(other)),
        _ => false,
    }
}

/// Whether somebody sees the room that they are in now, on the screen and on the map of their client.
pub fn can_see_room(view: &impl View, who: CharacterId) -> bool {
    let world = view.world();
    let (Some(is), Some(room)) = (world.character(who), view.stands(who)) else {
        return false;
    };
    let Some(looks) = Looks::new(view, who) else {
        return false;
    };
    sees_room(&looks, is.life().position().known(), view.light(room))
}

/// See [`Character::is_player`].
pub fn is_player(who: &Character) -> bool {
    who.is_player()
}

/// `IS_IMMORTAL`
pub fn is_immortal(who: &Character, rank: &Rank) -> bool {
    match is_player(who) {
        true => rank.trust.is_god(),
        false => who.is_immortal(),
    }
}

/// What a character is like, as far as seeing and being seen depends on it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Looks {
    /// Its trust is what they have over others: none for a monster, whoever is in it.
    pub rank: Rank,
    /// `IS_IMMORTAL`.
    pub immortal: bool,
    pub blind: bool,
    pub great_sight: bool,
    pub true_sight: bool,
    pub infravision: bool,
    pub hidden: bool,
    pub invisible: bool,
    pub detects_invisible: bool,
    /// The highest of their levels.
    pub level: i32,
}

impl Looks {
    /// None if they are gone.
    pub fn new(view: &impl View, id: CharacterId) -> Option<Looks> {
        let who = view.world().character(id)?;
        let flags = view.world().flags_of(id)?.affected;
        let is = |flag| flags.has(flag);
        let rank = view.world().rank(id);
        Some(Looks {
            rank,
            immortal: is_immortal(who, &rank),
            blind: is(AffectFlags::BLIND),
            great_sight: is(AffectFlags::GREAT_SIGHT),
            true_sight: is(AffectFlags::TRUE_SIGHT),
            infravision: is(AffectFlags::INFRAVISION),
            hidden: is(AffectFlags::HIDE),
            invisible: is(AffectFlags::INVISIBLE),
            detects_invisible: is(AffectFlags::DETECT_INVISIBLE),
            level: who.life().level().into(),
        })
    }
}

/// At the menu there is no body and no light from any room. What is
/// addressed to the player themselves may still be visible to a god.
pub(crate) fn sees_self_at_the_menu(rank: crate::session::Rank) -> bool {
    let trust = Trust::from_number(rank.trust as i8);
    let viewer = Looks {
        rank: Rank {
            trust,
            unseen_below: rank.unseen_below,
            ..Rank::default()
        },
        immortal: trust.is_god(),
        ..Looks::default()
    };
    sees(&viewer, None, &viewer, None)
}

/// Whether somebody sees another: `CAN_SEE`. The light is that of the room which each is in;
/// whoever is in none neither sees nor is seen, but by gods.
pub fn sees(viewer: &Looks, light: Option<Light>, other: &Looks, others: Option<Light>) -> bool {
    if viewer.rank.sees_everybody {
        return true;
    }
    let below = other.rank.unseen_below;
    if viewer.rank.trust < below && viewer.rank.sees_unseen < below {
        return false;
    }
    if viewer.immortal {
        return true;
    }
    let (Some(light), Some(others)) = (light, others) else {
        return false;
    };
    if other.rank.masked || viewer.blind {
        return false;
    }
    // Nobody finds a pure thief who hides, but a pure psionicist with great sight.
    if other.hidden && other.rank.pure_thief {
        return viewer.great_sight && viewer.rank.pure_psionicist;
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
    view.world()
        .item(item)
        .is_some_and(|item| visible_item(view, viewer, item.flags))
}

/// This also holds for a prototype shown before any item has been made.
pub(crate) fn visible_item(view: &impl View, viewer: CharacterId, flags: ItemFlags) -> bool {
    let Some(looks) = Looks::new(view, viewer) else {
        return false;
    };
    let light = view.stands(viewer).map(|room| view.light(room));
    sees_item(&looks, light, flags.has(ItemFlags::INVISIBLE))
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
