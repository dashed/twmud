//! `pkill`: who may be attacked by other players, as they say themselves and as the gods allow it for
//! all, and which items nobody may loot. [`World::may_attack`](crate::world::live::World::may_attack)
//! has the rules.

use crate::commands::{first_that_counts, without_space};
use crate::find::unseen::real_names;
use crate::find::{self, People, Things, Wanted};
use crate::sight;
use crate::telling::{Audience, Line, Stage, Telling};
use crate::world::live::{CharacterId, Duels, Kind};

/// `TRUST_GRGOD`
const TRUST_GRGOD: i32 = 7;

/// How far somebody is trusted who types `pkill`: the player that they are, and the body in which they
/// type it. A shape has no trust of its own, and is asked for some of this all the same.
#[derive(Clone, Copy, Debug)]
struct Trust {
    own: i32,
    shown: i32,
}

/// What the command can do besides showing something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Right {
    /// Say that others may attack them.
    Agree,
    /// Take back what somebody else has said.
    TakeBack,
    /// Say which players may attack each other.
    Set(Duels),
    /// Say which items nobody may loot.
    Spare,
}

impl Trust {
    fn may(self, right: Right) -> bool {
        match right {
            Right::Agree => self.own == 0,
            Right::TakeBack | Right::Set(Duels::Guilds) => self.shown >= TRUST_GRGOD,
            Right::Set(Duels::Off | Duels::Everybody) => self.own >= TRUST_GRGOD,
            Right::Spare => self.own != 0,
        }
    }
}

/// What a god sets for all, and what everybody reads then.
struct Setting {
    word: &'static str,
    duels: Duels,
    read: &'static str,
    logged: &'static str,
    told: &'static str,
}

const SETTINGS: [Setting; 3] = [
    Setting {
        word: "clan",
        duels: Duels::Guilds,
        read: "Pkill is now turned on for players.\n\r",
        logged: "Pkill turned on.",
        told: "$CWClan Pkill turned on. Enjoy.$CN",
    },
    Setting {
        word: "arena",
        duels: Duels::Everybody,
        read: "Arena Pkill is now turned on for players.\n\r",
        logged: "Arena Pkill turned on.",
        told: "$CWArena Pkill turned on. GO HOUSE!$CN",
    },
    Setting {
        word: "none",
        duels: Duels::Off,
        read: "Pkill is now turned off.\n\r",
        logged: "Pkill turned off.",
        told: "$CWPkill has been turned off.$CN",
    },
];

/// Whether this is the beginning of the word, however it is written: `is_abbrev`.
fn begins(typed: &[u8], word: &str) -> bool {
    let start = word.as_bytes().get(..typed.len());
    !typed.is_empty() && start.is_some_and(|start| start.eq_ignore_ascii_case(typed))
}

/// Somebody types `pkill` and this behind it: `do_pkill`. More than one of its words can begin with
/// what they typed. Whoever has another shape is still the player that they are, but as a god they are
/// asked in both ways.
pub fn pkill(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let all = without_space(argument);
    let (first, behind) = first_that_counts(argument);
    let Some(is) = game.world().character(who) else {
        return;
    };
    let trust = Trust {
        shown: sight::trust(is, &game.world().rank(who)),
        own: match game.world().player_of(who) {
            Some(player) => player.rank.trust.into(),
            None => 0,
        },
    };
    let mut is_done = false;
    if begins(all, "on") {
        if !trust.may(Right::Agree) {
            let text = "God's aren't supposed to go around killing players\n\r";
            return game.tell(who, text);
        }
        if game.world_mut().agree(who).is_err() {
            return game.tell(who, "You must be in a clan to put on pkill\n\r");
        }
        let text = "Your pkill flag has now been set on.\n\r\
                    You must get a god to remove your flag.\n\r";
        game.tell(who, text);
        is_done = true;
    }
    if begins(&first, "off") && trust.may(Right::TakeBack) {
        return take_back(game, who, behind);
    }
    if begins(all, "stat") {
        show(game, who);
        is_done = true;
    }
    for setting in SETTINGS {
        if begins(all, setting.word) && trust.may(Right::Set(setting.duels)) {
            game.world_mut().allow_duels(setting.duels);
            game.tell(who, setting.read);
            game.log(setting.logged.as_bytes());
            tell_everybody(game, who, setting.told);
            is_done = true;
        }
    }
    if begins(&first, "noloot") && trust.may(Right::Spare) {
        return spare(game, who, behind);
    }
    if !is_done || begins(all, "help") {
        help(game, who, trust);
    }
}

/// A god takes back what somebody has agreed to.
fn take_back(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (name, _) = first_that_counts(argument);
    if name.is_empty() {
        return game.tell(who, "You must pick a target\n\r");
    }
    let wanted = Wanted::read(&name);
    let Some(other) = find::person(game, who, wanted, People::HereOrInTheWorld) else {
        return game.tell(who, "I don't see that person here \n\r");
    };
    game.world_mut().disagree(other);
    game.tell(other, "Your pkill flag has been set off.\n\r");
    if other != who {
        let name = real_names(game.world(), other).to_vec();
        game.tell(who, "You have set ");
        game.tell(who, &name);
        game.tell(who, "'s pkill flag off.\n\r");
    }
}

/// `pkill stat`
fn show(game: &mut impl Stage, who: CharacterId) {
    let has_agreed = game.world_mut().still_agrees(who);
    let kills = game.world().player_of(who).map(|player| &player.kills);
    let (count, killed) = kills.map_or((0, 0), |kills| (kills.count, kills.killed));
    let flag = if has_agreed { "ON" } else { "OFF" };
    let text = format!(
        "Your pkill score is $CW{count}$CN.\n\r\
         You have been killed $CW{killed}$CN times.\n\r\
         Your pkill flag is $CW{flag}$CN\n\r"
    );
    game.tell(who, Line::Colored(text.as_bytes()));
}

/// A god tells everybody something, also those who write: `do_system`. In another shape they are a
/// monster, and tell nobody.
fn tell_everybody(game: &mut impl Stage, who: CharacterId, words: &str) {
    let is = game.world().character(who);
    if is.is_some_and(|is| is.kind() == Kind::Player) {
        let text = format!("\n\r$CR{words}$CN\n\r");
        game.tell_all(Line::Colored(text.as_bytes()), Audience::EvenWriters);
    }
}

/// A god says whether an item can be looted: `pkill noloot`.
fn spare(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    enum Choice {
        Spare,
        Allow,
        Ask,
    }
    let (name, behind) = first_that_counts(argument);
    let word = without_space(behind);
    // An "o" can begin both, and then the second one counts.
    let choices = [
        ("stat", Choice::Ask),
        ("off", Choice::Allow),
        ("on", Choice::Spare),
    ];
    let choice = choices.into_iter().find(|(whole, _)| begins(word, whole));
    let (false, Some((_, choice))) = (name.is_empty(), choice) else {
        let text = "Syntax for nolooting items is: pkill noloot <name> <on|off|stat>\n\r";
        return game.tell(who, text);
    };
    let Some(item) = find::item(game, who, Wanted::read(&name), Things::Anywhere) else {
        return game.tell(who, "No object exists with that name.\n\r");
    };
    let Some(is) = game.world_mut().item_mut(item) else {
        return;
    };
    let name = is.short_description.clone();
    let text = match choice {
        Choice::Spare => {
            is.no_loot = 1;
            " has been nolooted.\n\r"
        }
        Choice::Allow => {
            is.no_loot = 0;
            " may now be looted.\n\r"
        }
        Choice::Ask if is.no_loot != 0 => " can not be looted.\n\r",
        Choice::Ask => " can be looted.\n\r",
    };
    game.tell(who, name.as_bytes());
    game.tell(who, text);
}

fn help(game: &mut impl Stage, who: CharacterId, trust: Trust) {
    if game.world().guild_of(who).is_some() {
        let text = "pkill on:      Changes your pkill flag so that you may kill\n\r";
        game.tell(who, text);
    }
    let text = "pkill stat:    Shows your current pkill statistics\n\r";
    game.tell(who, text);
    if !trust.may(Right::Spare) {
        return;
    }
    if trust.may(Right::TakeBack) {
        for text in [
            "pkill off:     Changes your pkill flag so that you can't kill\n\r",
            "pkill clan:    Turns on clan pkill\n\r",
            "pkill arena:   Turns on arena pkill\n\r",
            "pkill none:    Turns off all pkill\n\r",
        ] {
            game.tell(who, text);
        }
    }
    let text = "pkill noloot <item> <on|off|stat>: makes an item noloot\n\r";
    game.tell(who, text);
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Whoever decides for others is a god, and for all a great one, also in another shape. A great god in
    /// their own body may do all of it. No god agrees to be attacked, and every mortal can.
    #[kani::proof]
    fn only_gods_decide_for_others() {
        let (own, is_shape) = (kani::any(), kani::any());
        let trust = Trust {
            own,
            shown: if is_shape { 0 } else { own },
        };
        let right: Right = kani::any();
        let may = trust.may(right);
        kani::cover!(may && right == Right::TakeBack, "another agreement");
        kani::cover!(may && right == Right::Set(Duels::Guilds), "for guilds");
        kani::cover!(may && right == Right::Set(Duels::Off), "for nobody");
        kani::cover!(may && right == Right::Spare && own < TRUST_GRGOD, "an item");
        kani::cover!(may && is_shape && right != Right::Agree, "as a shape");
        match right {
            Right::Agree => assert_eq!(may, own == 0),
            Right::Spare => assert!(!may || own != 0),
            Right::TakeBack | Right::Set(_) => assert!(!may || own >= TRUST_GRGOD),
        }
        assert!(may || right == Right::Agree || is_shape || own < TRUST_GRGOD);
    }
}
