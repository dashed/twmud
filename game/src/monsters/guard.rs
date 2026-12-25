//! Somebody is told to look after whom they follow: `do_guard` in act.other.c.

use crate::commands::without_space;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::flags::MonsterFlags;
use crate::world::live::CharacterId;

/// A monster is ordered `guard`, and strikes from then on whomever its master fights. With `on` or `off`
/// behind it nothing happens if it is so already, and with any other word nothing at all.
pub fn guard(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let Some(is) = world.character(who) else {
        return;
    };
    if world.player_of(who).is_some() {
        let text = "Sorry. you can't just put your brain on autopilot!\n\r";
        return game.tell(who, text);
    }
    let watches = is.traits().flags.has(MonsterFlags::GUARDIAN);
    let will = match without_space(argument) {
        [] => !watches,
        word if word.eq_ignore_ascii_case(b"on") => true,
        word if word.eq_ignore_ascii_case(b"off") => false,
        _ => return,
    };
    if will == watches {
        return;
    }
    if !will {
        game.world_mut().leaves_off(who, MonsterFlags::GUARDIAN);
        game.act(&Act::new("$n relaxes.", who), To::Room);
        return game.tell(who, "You relax.\n\r");
    }
    let master = game.world().leader(who);
    game.world_mut().takes_on(who, MonsterFlags::GUARDIAN);
    // With nobody to follow, the others read of a `$N`.
    let about = |text: &'static str| match master {
        Some(master) => Act::new(text, who).towards(master),
        None => Act::new(text, who),
    };
    game.act(&about("$n alertly watches you."), To::Other);
    game.act(&about("$n alertly watches $N."), To::Room);
    game.tell(who, "You snap to attention\n\r");
}
