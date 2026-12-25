//! What stands behind all that somebody in the game has read in a pulse, where they type the next
//! line: `player_prompt` in comm.c.

use crate::calendar::UnixTime;
use crate::recovery;
use crate::sight::is_immortal;
use crate::telling::Connections;
use crate::world::flags::PlayerFlags;
use crate::world::live::CharacterId;
use crate::world::number::RoomNumber;

const RED: &str = "\x1b[31m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const NORMAL: &str = "\x1b[0m";

pub fn prompt(game: &impl Connections, who: CharacterId, now: UnixTime) -> Vec<u8> {
    let world = game.world();
    let Some(is) = world.character(who) else {
        return Vec::new();
    };
    let (hit_points, energy) = (is.life().hit_points(), is.energy());
    let rank = game.rank(who);
    let flags = world.player_of(who).map(|player| player.settings.flags);
    let wants = |flag| flags.is_some_and(|flags| flags.has(flag));
    let colors = game.sees_colors(who);
    let shown = |color: &str, what: String| match colors {
        true => format!("{color}{what}{NORMAL} "),
        false => what + " ",
    };
    // Somebody who is nowhere only reads what they always want to read.
    let body = recovery::body(game, who, now);
    let is_hurt = body.is_some_and(|body| hit_points < body.most_hit_points());

    let mut prompt = String::new();
    if is_immortal(is, &rank) {
        if is_hurt {
            prompt += &shown(RED, format!("H:{hit_points}"));
        }
        let room = world.room_of(who).and_then(|room| world.room(room));
        let room = room.map_or(RoomNumber::NOWHERE, |room| room.number()).0;
        prompt += &shown(CYAN, format!("R:{room}"));
        let stealth = if rank.stealthy { 'S' } else { 's' };
        prompt += &format!("I:{} {stealth}> ", rank.unseen_below);
        return prompt.into_bytes();
    }
    let (mana, movement) = (energy.mana(), energy.movement());
    if !is.is_player() {
        return format!("*H:{hit_points} V:{movement}> ").into_bytes();
    }
    let always = wants(PlayerFlags::DISPLAY);
    if always || is_hurt {
        prompt += &shown(RED, format!("H:{hit_points}"));
    }
    if always || body.is_some_and(|body| mana < body.most_mana()) {
        prompt += &shown(MAGENTA, format!("M:{mana}"));
    }
    if always || body.is_some_and(|body| movement < body.most_movement()) {
        prompt += &shown(CYAN, format!("V:{movement}"));
    }
    (prompt + "> ").into_bytes()
}
