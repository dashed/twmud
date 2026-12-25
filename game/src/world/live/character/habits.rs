//! What a monster does by itself: its flags, `ACT_`.

use super::super::super::flags::MonsterFlags;
use super::{CharacterId, World};

/// Flags of a monster that a program can give it or take from it: all but those that say something
/// of somebody else, or of what it is. These change only with what they say, and a program has no
/// way to them:
///
/// ```
/// use game::world::flags::MonsterFlags;
/// use game::world::live::{CharacterId, Habits, World};
/// fn roams(world: &mut World, who: CharacterId) {
///     let (habits, owned) = Habits::split(MonsterFlags::ROAM);
///     assert_eq!(owned, MonsterFlags::default());
///     world.has_only(who, habits);
/// }
/// ```
/// ```compile_fail,E0308
/// use game::world::flags::MonsterFlags;
/// use game::world::live::{CharacterId, World};
/// fn hates(world: &mut World, who: CharacterId) {
///     world.has_only(who, MonsterFlags::HATEFUL);
/// }
/// ```
/// ```compile_fail,E0423
/// use game::world::{flags::MonsterFlags, live::Habits};
/// fn any(flags: MonsterFlags) -> Habits {
///     Habits(flags)
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Habits(MonsterFlags);

impl Habits {
    /// The others: that it is no player, and the shape of one, that it hates or fears somebody, and
    /// that it has attacked a player.
    pub const OWNED: [(MonsterFlags, &'static str); 5] = [
        (MonsterFlags::ISNPC, "isnpc"),
        (MonsterFlags::POLYSELF, "polyself"),
        (MonsterFlags::HATEFUL, "hateful"),
        (MonsterFlags::AFRAID, "afraid"),
        (MonsterFlags::PATTACK, "pattack"),
    ];

    /// Those that a program can set, and which there are of the others.
    #[must_use]
    pub fn split(flags: MonsterFlags) -> (Habits, MonsterFlags) {
        let owned = Habits::OWNED.iter();
        let habits = owned.fold(flags, |rest, (flag, _)| rest.without(*flag));
        (Habits(habits), flags.without(habits))
    }
}

impl From<Habits> for MonsterFlags {
    fn from(Habits(habits): Habits) -> MonsterFlags {
        habits
    }
}

impl World {
    /// It has these habits from now on, and no others. What is no habit stays as it is.
    pub fn has_only(&mut self, id: CharacterId, Habits(habits): Habits) {
        if let Some(who) = self.characters.get_mut(id) {
            let (_, owned) = Habits::split(who.traits.flags);
            who.traits.flags = habits.with(owned);
        }
    }

    /// A monster behaves in these ways as well from now on. False if they are gone. That it is the
    /// shape of a player is no such way: only [`World::take_shape`] makes one.
    pub(crate) fn takes_on(&mut self, id: CharacterId, ways: MonsterFlags) -> bool {
        let ways = ways.without(MonsterFlags::POLYSELF);
        let who = self.characters.get_mut(id);
        who.map(|who| who.traits.flags = who.traits.flags.with(ways))
            .is_some()
    }

    /// A monster behaves in these ways no more.
    pub(crate) fn leaves_off(&mut self, id: CharacterId, ways: MonsterFlags) {
        if let Some(who) = self.characters.get_mut(id) {
            who.traits.flags = who.traits.flags.without(ways);
        }
    }
}
