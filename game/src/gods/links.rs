//! The connections to the server: `users` of act.info.c and `csocket` of act.wizard.c.

use super::admission::Doorkeeping;
use super::whom::{CloseSocket, may, trust, trust_of_player};
use crate::channels::log::all_gods_read;
use crate::commands::{number, whole};
use crate::fight::name_of;
use crate::session::{Rank, Seen};
use crate::telling::{Pages, Telling, padded};
use crate::world::live::{CharacterId, World};

/// Of whoever has this connection. If they play, who sees them is said by the body that they are in.
fn rank(world: &World, seen: &Seen) -> Rank {
    let of_the_body = || {
        let body = world.body_of(world.find_player(seen.name.as_ref()?)?);
        Some(Rank {
            trust: trust_of_player(world, body),
            unseen_below: world.unseen_below(body).into(),
        })
    };
    seen.rank.or_else(of_the_body).unwrap_or_default()
}

/// All connections, or only of those whose names begin like this, by the address from which they come:
/// `do_users`. Before each stands the number that `csocket` asks for.
pub fn users(game: &mut (impl Doorkeeping + Pages), who: CharacterId, argument: &[u8]) {
    let word = whole(argument);
    let mut all: Vec<Seen> = game.sessions().all().collect();
    let world = game.world();
    let own = trust(world, who);
    all.retain(|seen| {
        let name = seen.name.as_ref().map_or(&b""[..], |name| name.as_bytes());
        let start = name.get(..word.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(word))
            && rank(world, seen).unseen_below <= own
    });
    all.sort_by(|one, other| one.host.cmp(&other.host));
    let mut list = b"Connections:\n\r------------\n\r".to_vec();
    for seen in &all {
        let name = seen
            .name
            .as_ref()
            .map_or(&b"[UNKNOWN]"[..], |name| name.as_bytes());
        list.extend(format!("[{:2}] ", seen.number).bytes());
        padded(&mut list, name, 16);
        list.push(b' ');
        padded(&mut list, seen.stage.as_bytes(), 11);
        list.extend([b" : ", &seen.host[..], b"\n\r"].concat());
    }
    game.page(who, &list);
}

/// A connection ends, by its number: `do_csocket`. If somebody plays there, their body stays.
pub fn csocket(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let log = [
        &b"CSOCKET - a socket was closed by "[..],
        &name_of(world, who),
        b".",
    ]
    .concat();
    let Some(wanted) = number(argument) else {
        let text = "You must supply a number that's in the users list.\n\r";
        return game.tell(who, text);
    };
    if wanted <= 0 {
        return game.tell(who, "Number must be greater than 0.\n\r");
    }
    let seen = game.sessions().all().find(|seen| seen.number == wanted);
    let Some(seen) = seen else {
        return game.tell(who, "Sorry, I couldn't find that socket.\n\r");
    };
    let world = game.world();
    if !may::<CloseSocket>(world, who, rank(world, &seen).trust) {
        return game.tell(who, "No, that's violent.\n\r");
    }
    all_gods_read(game, &log);
    game.closes(seen.id);
}
