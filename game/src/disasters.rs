//! How an announced disaster strikes the people in the world. The hour and its three
//! announcements belong to the calendar. This is the walk between them and the programs
//! that see the same hour, in weather.c.

use crate::calendar::hour::Disaster;
use crate::fight::{WithoutKiller, name_of};
use crate::movement::{Arrives, anywhere, come_into};
use crate::random::Random;
use crate::sight::is_immortal;
use crate::telling::{Act, Attention, Audience, Line, Telling, To};
use crate::world::flags::RoomFlags;
use crate::world::live::CharacterId;

#[cfg(kani)]
mod proofs;

/// The body in the room matters, even when a god has borrowed it.
#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Exposed {
    connected: bool,
    outdoors: bool,
    level: u8,
    immortal: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Impact {
    Miss,
    Spared,
    Cloud(i32),
    Wind(i32),
    Quake(i32),
    Lava(i32),
    Lightning { hit: i32, mana: i32, moves: i32 },
}

fn impact(what: Disaster, on: Exposed, random: &mut impl Random) -> Impact {
    // Even a monster without a player, or somebody indoors, costs this first draw.
    if !what.strikes(random) || !on.connected || !on.outdoors {
        return Impact::Miss;
    }
    if on.level <= 15 {
        return Impact::Spared;
    }
    if on.immortal {
        return Impact::Miss;
    }
    match what {
        Disaster::DarkCloud => Impact::Cloud(random.number(100, 300)),
        Disaster::Volcano => Impact::Lava(random.number(50, 200)),
        Disaster::Earthquake => Impact::Quake(random.number(10, 45)),
        Disaster::LightningStorm => Impact::Lightning {
            hit: random.number(50, 150),
            mana: random.number(50, 150),
            moves: random.number(50, 150),
        },
        Disaster::Tornado => Impact::Wind(random.number(50, 200)),
    }
}

/// From the last who entered the game to the first. A death can take others with it, so
/// only ask for the next one after it is over. Whoever has just come has no turn.
pub fn strike(game: &mut (impl WithoutKiller + Arrives), what: Disaster) {
    let mut next = game.world().characters().next().map(|(who, _)| who);
    while let Some(who) = next {
        let world = game.world();
        let Some(is) = world.character(who) else {
            next = world.character_before(who);
            continue;
        };
        let on = Exposed {
            connected: game.attention(who) != Attention::Away,
            outdoors: world.outdoors(who),
            level: is.life().level(),
            immortal: is_immortal(is, &world.rank(who)),
        };
        let struck = impact(what, on, game.random());
        match struck {
            Impact::Miss => {}
            Impact::Spared => game.tell(who, spared(what)),
            Impact::Cloud(mana) => {
                game.world_mut().pay_mana(who, mana);
                game.world_mut().update_position(who);
            }
            Impact::Wind(moves) => {
                game.world_mut().pay_movement(who, moves);
                game.world_mut().update_position(who);
                carried(game, who);
            }
            Impact::Quake(hit) => hurt(game, who, hit, "killed in the earthquake"),
            Impact::Lava(hit) => hurt(game, who, hit, "killed by the volcano"),
            Impact::Lightning { hit, mana, moves } => {
                game.world_mut().pay_mana(who, mana);
                game.world_mut().pay_movement(who, moves);
                hurt(game, who, hit, "zapped by lightning");
            }
        }
        next = game.world().character_before(who);
    }
}

fn spared(what: Disaster) -> &'static str {
    match what {
        Disaster::DarkCloud => "Someone inhales the dark cloud to save your precious mana.\n\r",
        Disaster::Volcano => "Someone diverts the lava flow.\n\r",
        Disaster::Earthquake => {
            "God pulls the heavy debris off your body, and heals your wounds!\n\r"
        }
        Disaster::LightningStorm => "Someone diverts the lightning bolts.\n\r",
        Disaster::Tornado => "Someone keeps you rooted firmly to the ground.\n\r",
    }
}

/// This death leaves the usual remains. Lightning between hours has a separate rule.
fn hurt(game: &mut impl WithoutKiller, who: CharacterId, hit: i32, end: &str) {
    let Some(death) = game.world_mut().hurt(who, hit) else {
        return;
    };
    let mut text = b"$CR### ".to_vec();
    text.extend(name_of(game.world(), who));
    text.extend_from_slice(format!(" was just {end}!$CN\n\r").as_bytes());
    game.dies(death.unrewarded());
    game.tell_all(Line::Colored(&text), Audience::Everybody);
}

/// The tornado ignores restrictions on leaving, just as a trap does.
fn carried(game: &mut impl Arrives, who: CharacterId) {
    let Some(room) = anywhere(game, who) else {
        return;
    };
    let says = |text: &'static str| Act::new(text, who).hidden();
    game.act(&says("$n is sucked away by the tornado!"), To::Room);
    if come_into(game, who, room).is_err() || game.world().room_of(who) != Some(room) {
        return;
    }
    game.act(&says("$n smashes to the ground."), To::Room);
    game.look(who);
    let world = game.world();
    let kills = world
        .room(room)
        .is_some_and(|r| r.flags.has(RoomFlags::DEATH));
    if world.room_of(who) == Some(room) && kills {
        game.die(who);
    }
}
