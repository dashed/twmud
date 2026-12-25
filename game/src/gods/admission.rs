//! Who may be here, and what they may do: `auth`, `wizlock`, `deny`, `freeze`, `logall` and `allow`, all of
//! them in act.wizard.c.

use super::whom::{Allow, Deny, Freeze, LogAll, Right, right, trust};
use crate::commands::{begins, first_that_counts, without_space};
use crate::find::{self, People, Wanted, unseen};
use crate::following::Obeying;
use crate::session::{Newcomers, Sent, Sessions, Verdict};
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, World};
use crate::world::trust::GOD;

/// What a god can do to the connections of others.
pub trait Doorkeeping: Obeying + Stage {
    fn sessions(&mut self) -> &mut Sessions;
    /// They wait for their clients from now on.
    fn sends(&mut self, sent: Vec<Sent>);
    /// Whoever plays in this body reads nothing more than this, and is gone. The body stays.
    fn turns_out(&mut self, who: CharacterId, word: &[u8]);
}

/// A god decides about newcomers who wait to be let in: `do_auth`.
pub fn auth(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let for_all = trust(world, who) >= GOD;
    let (name, behind) = first_that_counts(argument);
    let text = without_space(behind);
    if name.is_empty() {
        game.tell(who, "authorize <name> <yes|no|message>\n\r");
        game.tell(who, "authorize list\n\r");
        if for_all {
            game.tell(who, "authorize all <yes|no|ask>\n\r");
        }
        return;
    }
    if for_all && name == b"all" {
        return auth_all(game, who, text);
    }
    // The newest first, as they come.
    let mut waiting: Vec<_> = (game.sessions().waiting())
        .map(|(name, host)| (name.clone(), host.to_vec()))
        .collect();
    if begins(&name, b"list") {
        for (name, host) in &waiting {
            let name = String::from_utf8_lossy(name.as_bytes());
            let line = format!("{name:<20}: {}\n", String::from_utf8_lossy(host));
            game.tell(who, &line);
        }
    } else {
        waiting.retain(|(one, _)| one.as_bytes().eq_ignore_ascii_case(&name));
        waiting.truncate(1);
        let verdict = if begins(text, b"yes") {
            Verdict::Accepted
        } else if begins(text, b"no") {
            Verdict::Refused
        } else {
            Verdict::Told(text)
        };
        for (name, _) in &waiting {
            let sent = game.sessions().authorize(name, verdict);
            game.sends(sent.into_iter().collect());
            others_read(game, who, name.as_bytes(), verdict);
        }
    }
    if waiting.is_empty() {
        game.tell(who, "That player was not found.\n\r");
    }
}

/// Those who wait, and all who come from now on.
fn auth_all(game: &mut impl Doorkeeping, who: CharacterId, text: &[u8]) {
    let (word, _) = first_that_counts(text);
    let (newcomers, verdict, done) = if begins(&word, b"yes") {
        let done = "$n has authorized all new chars.";
        (Newcomers::Welcome, Verdict::Accepted, done)
    } else if begins(&word, b"no") {
        let done = "$n has denied all new chars.";
        (Newcomers::Refused, Verdict::Refused, done)
    } else if begins(&word, b"ask") {
        let done = "$n has turned on new character authorization.";
        game.act(&Act::new(done, who), To::Gods);
        let sent = game.sessions().authorize_all(Newcomers::Asked);
        return game.sends(sent);
    } else {
        return game.tell(who, "usage: auth all <yes|no|ask>\n\r");
    };
    game.act(&Act::new(done, who), To::Gods);
    let waiting: Vec<_> = (game.sessions().waiting())
        .map(|(name, _)| name.clone())
        .collect();
    let sent = game.sessions().authorize_all(newcomers);
    game.sends(sent);
    for name in &waiting {
        others_read(game, who, name.as_bytes(), verdict);
    }
    if waiting.is_empty() {
        game.tell(who, "That player was not found.\n\r");
    }
}

/// All gods read what one of them has decided, and the log has it.
fn others_read(game: &mut impl Telling, who: CharacterId, name: &[u8], verdict: Verdict<'_>) {
    let text = match verdict {
        Verdict::Accepted => Phrase::from("do_auth: $n allowed ").words(name),
        Verdict::Refused => Phrase::from("do_auth: $n denied ").words(name),
        Verdict::Told(text) => Phrase::from("do_auth: $n sent ")
            .words(name)
            .then(" '")
            .words(text)
            .then("'"),
    };
    game.act(&Act::new(text, who).hidden(), To::Gods);
}

/// Only gods come in from now on, or everybody again: `do_wizlock`.
pub fn wizlock(game: &mut impl Doorkeeping, who: CharacterId) {
    let locked = !game.sessions().door().locked;
    game.sessions().lock(locked);
    let (text, logged): (_, &[u8]) = match locked {
        true => ("WizLock is now on\n\r", b"WizLock is now on."),
        false => ("WizLock is now off\n\r", b"Wizlock is now off."),
    };
    game.tell(who, text);
    game.log(logged);
}

/// Somebody may not play any more, or may again: `do_deny`.
pub fn deny(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let wanted = Wanted::read(without_space(argument));
    let found = find::person(game, who, wanted, People::HereOrInTheWorld);
    let Some(other) = found else {
        return game.tell(who, "I don't see that person here...\n\r");
    };
    let Ok(right) = right::<Deny>(game.world(), who, other) else {
        return game.tell(who, "I Don't think so .. idiot..\n\r");
    };
    if turns(game.world_mut(), &right, PlayerFlags::DENY) {
        game.tell(who, "Character Denied.\n\r");
        game.turns_out(right.to(), b"You have been Denied Access. Bye.\n\r");
    } else {
        game.tell(who, "Character UnDenied.\n\r");
    }
}

/// On, or off if it was on. Says which.
fn turns<D: super::whom::Deed>(world: &mut World, right: &Right<D>, flag: PlayerFlags) -> bool {
    let on = !world.has_chosen(right.to(), flag);
    world.choose(right.to(), flag, on);
    on
}

/// Somebody can do nothing any more, or can again: `do_freeze`.
pub fn freeze(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    let found = find::person(game, who, Wanted::read(&name), People::HereOrInTheWorld);
    let Some(other) = found else {
        return game.tell(who, "You can't seem to find anyone by that name!\n\r");
    };
    let Ok(right) = right::<Freeze>(game.world(), who, other) else {
        return game.tell(who, "I don't think so!\n\r");
    };
    let frozen = !game.world().is_frozen(right.to());
    game.world_mut().freezes(right.to(), frozen);
    game.tell(
        who,
        match frozen {
            true => "Frozen. (freeze again to unfreeze)\n\r",
            false => "Unfrozen.\n\r",
        },
    );
}

/// The log has each line that somebody types, or no longer: `do_logall`.
pub fn logall(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "logall who?\n\r");
    }
    let found = unseen::person(game.world(), Wanted::read(&name));
    let right = found.map(|other| right::<LogAll>(game.world(), who, other));
    let Some(Ok(right)) = right else {
        return game.tell(who, "can't find 'em\n\r");
    };
    let text = match turns(game.world_mut(), &right, PlayerFlags::LOGALL) {
        true => "They will be logged now.\n\r",
        false => "They won't be logged anymore.\n\r",
    };
    game.tell(who, text);
}

/// Each word with what it changes, and what somebody is then.
const ALLOWED: [(&[u8], PlayerFlags, bool, &str); 4] = [
    (b"build", PlayerFlags::BUILDER, true, "a builder"),
    (b"nobuild", PlayerFlags::BUILDER, false, "not a builder"),
    (
        b"sitelock",
        PlayerFlags::SITE_OK,
        true,
        "able to login from wizlock sites",
    ),
    (
        b"nositelock",
        PlayerFlags::SITE_OK,
        false,
        "not able to login from wizlock sites",
    ),
];

/// Somebody may build, or come from a site that is banned: `do_allow`.
pub fn allow(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let (name, behind) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "Who do you wish to allow?\n\r");
    }
    let found = unseen::person(game.world(), Wanted::read(&name));
    let right = found.map(|other| right::<Allow>(game.world(), who, other));
    let Some(Ok(right)) = right else {
        return game.tell(who, "Can't find that person.\n\r");
    };
    let other = right.to();
    let is_player = |is: &crate::world::live::Character| is.is_player();
    if !game.world().character(other).is_some_and(is_player) {
        return game.tell(who, "That's just a foolish mob!\n\r");
    }
    let (word, _) = first_that_counts(behind);
    let meant = ALLOWED.iter().find(|(name, ..)| begins(&word, name));
    let Some((_, flag, on, are)) = meant else {
        let text = "Allow them to what?  build, nobuild, site, nosite\n\r";
        return game.tell(who, text);
    };
    game.world_mut().choose(other, *flag, *on);
    game.tell(who, &format!("You have made them {are}\n\r"));
    game.tell(other, &format!("You are now {are}\n\r"));
    game.does(other, b"save");
}
