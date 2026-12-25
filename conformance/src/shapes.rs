//! Players in the shape of a monster, in the world of `game`. Only [`World::take_shape`] makes one, so
//! a test that wants one has to go that way, too.

use game::class::{Class, Levels};
use game::effects::Effects;
use game::effects::numbers::Numbers;
use game::world::live::{
    About, Causes, CharacterId, Conditions, Energy, Feelings, Life, Money, Newcomer, OwnFlags,
    Player, Traits, World,
};
use game::world::text::Text;
use rules::position::Position;

use crate::mail::unused_name;
use crate::session::login;
use crate::world::NOW;

/// All of it, for whoever wants less to pay the rest away.
const RESTED: i16 = 30_000;

/// Somebody new takes the shape of this monster, and is a warrior of this level. They have nothing
/// that would change it. Who they are.
pub fn somebody_in(world: &mut World, monster: CharacterId, levels: Levels) -> CharacterId {
    one_with_record_in(world, monster, levels, Player::default())
}

/// The same of somebody with this record.
pub fn one_with_record_in(
    world: &mut World,
    monster: CharacterId,
    levels: Levels,
    player: Player,
) -> CharacterId {
    let traits = world.character(monster).expect("it is there").traits();
    let traits = Traits {
        attacks: 1,
        default_position: Position::Standing.into(),
        ..traits.clone()
    };
    let name = unused_name(world);
    let own = somebody(world, &name, traits, levels, player);
    in_shape(world, own, monster);
    own
}

/// A player with this record, who has nothing and is in no room.
pub fn somebody(
    world: &mut World,
    name: &str,
    traits: Traits,
    levels: Levels,
    player: Player,
) -> CharacterId {
    let nothing = Text::default;
    let somebody = Newcomer {
        about: About {
            short_description: nothing(),
            long_description: nothing(),
            description: nothing(),
            sounds: None,
        },
        conditions: Conditions::new(0, 0, 0),
        traits,
        causes: Causes::new(Numbers::default(), OwnFlags::OfRace, Effects::default()),
        energy: Energy::new(RESTED, RESTED),
        life: Life::new(100, Position::Standing.into(), 0, levels),
        feelings: Feelings::default(),
        money: Money::default(),
    };
    world.enter_player(login(name), somebody, player)
}

/// The same of a warrior, who is what most tests want.
pub fn a_warrior_in(world: &mut World, monster: CharacterId, level: u8) -> CharacterId {
    somebody_in(world, monster, Levels::one(Class::Warrior, level))
}

/// A player takes the shape of this monster, which has all of its hit points then, and is in the
/// position in which it was. Their own body is nowhere, whatever this world has for a store: who it is
/// that waits somewhere, a test says itself.
pub fn in_shape(world: &mut World, own: CharacterId, monster: CharacterId) {
    let life = world.character(monster).expect("it is there").life();
    let (hit_points, position) = (life.hit_points(), life.position().known());
    // Nobody has an effect with a timer yet, and nobody sees them go.
    let _ = world.take_shape(own, monster, NOW).expect("both are free");
    world.leave(own);
    world.heal(monster, hit_points, hit_points);
    if let Some(position) = position {
        world.take_position(monster, position);
    }
}
