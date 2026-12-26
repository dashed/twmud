//! Who may be here, and what they may do: `auth`, `wizlock`, `deny`, `freeze`, `logall`, `allow` and `chpwd`,
//! all of them in act.wizard.c, and `ban` and `unban` of ban.c.

use super::whom::{Allow, Deny, Freeze, LogAll, Right, right, trust};
use crate::bans::{Ban, Banned, Bans, IsBanned};
use crate::calendar::{Dates, UnixTime};
use crate::channels::log::all_gods_read;
use crate::commands::{Whose, begins, first_that_counts, halves, whole};
use crate::fight::name_of;
use crate::find::{self, People, Wanted, unseen, unseen::real_names};
use crate::following::Obeying;
use crate::player::away::Deleted;
use crate::session::{
    Id, Name, Newcomers, NoPassword, Outside, Sent, Sessions, Verdict, give_password,
};
use crate::telling::{Act, Phrase, Stage, Telling, To, padded};
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, World};
use crate::world::trust::GOD;

/// What a god can do to the connections of others.
pub trait Doorkeeping: Obeying + Stage + Dates {
    fn sessions(&mut self) -> &mut Sessions;
    /// They wait for their clients from now on.
    fn sends(&mut self, sent: impl IntoIterator<Item = Sent>);
    /// Whoever plays in this body reads nothing more than this, and is gone. The body stays.
    fn turns_out(&mut self, who: CharacterId, word: &[u8]);
    /// This connection ends. If somebody plays there, their body stays.
    fn closes(&mut self, connection: Id);
    /// The saves of those who do not play.
    fn outside(&mut self) -> (&mut Sessions, &mut impl Outside);
    /// Once the files are gone, take the player out of the game before telling the gods of the deletion.
    /// False if the deletion failed. Then the log says why and the player stays.
    fn deletes(&mut self, player: &Name, trust: i32, gone: impl FnOnce(&mut Self, Deleted))
    -> bool;
    fn bans(&self) -> &Bans;
    /// These count from now on, also when the server starts again. False if they cannot be written, and
    /// then the others still count.
    #[must_use]
    fn keeps(&mut self, bans: Bans) -> bool;
}

/// A god decides about newcomers who wait to be let in: `do_auth`.
pub fn auth(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let for_all = trust(world, who) >= GOD;
    let (name, behind) = first_that_counts(argument);
    let text = whole(behind);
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
            game.sends(sent);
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
    let (text, logged) = match locked {
        true => ("WizLock is now on\n\r", "WizLock is now on."),
        false => ("WizLock is now off\n\r", "Wizlock is now off."),
    };
    game.tell(who, text);
    all_gods_read(game, logged);
}

/// Nobody comes from a site any more, or nobody new: `do_ban`. Without a word it shows them all.
pub fn ban(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    if argument.is_empty() {
        let list = list_of_bans(game);
        return game.tell(who, &list);
    }
    let (kind, behind) = first_that_counts(argument);
    let (site, _) = first_that_counts(behind);
    if site.is_empty() {
        let usage = "Usage: ban {all | select | new} site_name\r\n";
        return game.tell(who, usage);
    }
    let Some(kind) = Banned::called(&kind) else {
        return game.tell(who, "Flag must be ALL, SELECT, or NEW.\r\n");
    };
    let god = real_names(game.world(), who);
    let ban = Ban::new(&site, kind, game.now(), god);
    let site = ban.site().to_vec();
    let mut bans = game.bans().clone();
    if let Err(IsBanned) = bans.add(ban) {
        let text = "That site has already been banned -- unban it to change the ban type.\r\n";
        return game.tell(who, text);
    }
    if !game.keeps(bans) {
        return game.tell(who, NOT_WRITTEN);
    }
    let name = name_of(game.world(), who);
    let kind = format!(" for {} players.", kind.name());
    let line = [&name[..], b" has banned ", &site, kind.as_bytes()].concat();
    all_gods_read(game, &line);
    game.tell(who, "Site banned.\r\n");
}

fn list_of_bans(game: &impl Doorkeeping) -> Vec<u8> {
    let bans = game.bans().all();
    if bans.is_empty() {
        return b"No sites are banned.\r\n".to_vec();
    }
    let mut list = Vec::new();
    let mut line = |columns: [&[u8]; 4]| {
        for (column, width) in columns.into_iter().zip([25, 8, 10, 16]) {
            if width != 25 {
                list.extend(b"  ");
            }
            padded(&mut list, &column[..column.len().min(width)], width);
        }
        list.extend(b"\r\n");
    };
    line([b"Banned Site Name", b"Ban Type", b"Banned On", b"Banned By"]);
    line([&[b'-'; 33]; 4]);
    for ban in bans {
        let since = match ban.since {
            UnixTime(0) => b"Unknown".to_vec(),
            since => game.ctime(since),
        };
        line([ban.site(), ban.kind.name().as_bytes(), &since, ban.by()]);
    }
    list
}

/// They may come from there again: `do_unban`.
pub fn unban(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let (site, _) = first_that_counts(argument);
    if site.is_empty() {
        return game.tell(who, "A site to unban might help.\r\n");
    }
    let mut bans = game.bans().clone();
    let Some(ban) = bans.remove(&site) else {
        return game.tell(who, "That site is not currently banned.\r\n");
    };
    if !game.keeps(bans) {
        return game.tell(who, NOT_WRITTEN);
    }
    game.tell(who, "Site unbanned.\r\n");
    let name = name_of(game.world(), who);
    let kind = format!(" removed the {}-player ban on ", ban.kind.name());
    let line = [&name[..], kind.as_bytes(), ban.site(), b"."].concat();
    all_gods_read(game, &line);
}

const NOT_WRITTEN: &str = "The list of bans cannot be written, so nothing has changed.\r\n";

/// Somebody may not play any more, or may again: `do_deny`.
pub fn deny(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let wanted = Wanted::read(whole(argument));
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
    game.does(other, b"save", Whose::HANDED_ON);
}

/// Somebody who does not play gets another password: `do_passwd`. The god reads something only if it fails.
pub fn chpwd(game: &mut impl Doorkeeping, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let (name, behind) = first_that_counts(argument);
    let (typed, more) = halves(behind);
    if name.is_empty() || typed.is_empty() || !more.is_empty() {
        return game.tell(who, "usage: chpwd <name> <passwd>\n\r");
    }
    let name = Name::saved(name);
    if world.find_player(&name).is_some() {
        return game.tell(who, "They're in the game.  Chomp them first...\n\r");
    }
    let (sessions, outside) = game.outside();
    let result = give_password(sessions, outside, &name, typed);
    match result {
        Ok(()) => {}
        Err(NoPassword::Nobody) => game.tell(who, "No such player\n\r"),
        Err(NoPassword::Illegal) => game.tell(who, "Illegal password\n\r"),
        Err(NoPassword::NotSaved) => game.tell(who, "The password could not be changed.\n\r"),
    }
}
