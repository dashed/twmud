//! What people choose for themselves with one word: `brief`, `color`, `more`, `mask` and the like, when they
//! flee, and what they have chosen. `do_plrtog`, `do_color`, `do_mask` and `do_flags` in act.other.c, and `do_more` in
//! act.comm.c.

use crate::commands::{CommandNumber, number};
use crate::telling::{Stage, Telling};
use crate::world::flags::{PlayerFlags, Worded};
use crate::world::live::{CharacterId, Poof};

/// Whoever types the command has it, and whoever types it again has it no more.
struct Switch {
    command: CommandNumber,
    flag: PlayerFlags,
    on: &'static str,
    off: &'static str,
}

const fn switch(command: CommandNumber, flag: PlayerFlags, [on, off]: [&'static str; 2]) -> Switch {
    Switch {
        command,
        flag,
        on,
        off,
    }
}

const SWITCHES: [Switch; 13] = [
    switch(
        CommandNumber::of("brief"),
        PlayerFlags::BRIEF,
        ["Brief mode on.\n\r", "Brief mode off.\n\r"],
    ),
    switch(
        CommandNumber::of("compact"),
        PlayerFlags::COMPACT,
        [
            "You are now in compact mode.\n\r",
            "You are now in the uncompacted mode.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("display"),
        PlayerFlags::DISPLAY,
        [
            "You will now always see your hitpoints, mana, and movement.\n\r",
            "You will now only see your hitpoints, mana, and movement when it is low.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("aggressive"),
        PlayerFlags::AGGR,
        [
            "You are now aggressive towards all aggressive monsters, and will attack first!\n\r",
            "You are not aggressive towards aggressive monsters anymore.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("color"),
        PlayerFlags::COLOR,
        [
            "ANSI \x1b[31mc\x1b[36mo\x1b[34ml\x1b[33mo\x1b[35mr\x1b[0m mode on.\n\r",
            "ANSI color mode off.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("notell"),
        PlayerFlags::NOTELL,
        [
            "You will not receive tells from now on.\n\r",
            "You will now receive tells once again.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("autoexit"),
        PlayerFlags::AUTOEXIT,
        [
            "Visible exits will now be automatically displayed.\n\r",
            "Visible exits will not be automatically displayed anymore.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("more"),
        PlayerFlags::CONTINUOUS,
        [
            "No output will be paged.\n\r",
            "Some output will now be paged.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("autoloot"),
        PlayerFlags::AUTOLOOT,
        [
            "You will now loot things you kill.\n\r",
            "You will no longer loot things you kill.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("autosplit"),
        PlayerFlags::AUTOSPLIT,
        [
            "You will now split any gold you get.\n\r",
            "You will no longer split gold you get.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("autogold"),
        PlayerFlags::AUTOGOLD,
        [
            "You will now loot gold from things you kill.\n\r",
            "You will no longer loot gold from things you kill.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("summon"),
        PlayerFlags::SUMMON,
        [
            "You will no longer be able to be summoned.\n\r",
            "You will now be able to be summoned.\n\r",
        ],
    ),
    switch(
        CommandNumber::of("autoassist"),
        PlayerFlags::AUTOASST,
        [
            "You will now assist the group leader automatically.\n\r",
            "You will no longer assist the group leader automatically.\n\r",
        ],
    ),
];

/// `do_wimp`. A number sets the threshold. Zero or a word lets the game choose. An empty
/// argument or a negative number toggles the setting.
pub fn wimpy(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let typed = (!argument.is_empty()).then(|| number(argument).unwrap_or(0));
    if !game.world_mut().set_wimpy(who, typed) {
        return;
    }
    match game.world().flees_at(who) {
        None => game.tell(who, "Ok, you are no longer a wimp...\n\r"),
        Some(0) => game.tell(who, "Ok, your now in default wimpy mode.\n\r"),
        Some(at) => {
            let text = format!("Ok, your wimpy level is set to {at} hit points.\n\r");
            game.tell(who, &*text);
        }
    }
}

/// Somebody types one of these. Any other command changes nothing.
pub fn turns(game: &mut impl Stage, who: CharacterId, command: CommandNumber) {
    let is_it = |switch: &&Switch| switch.command == command;
    let Some(switch) = SWITCHES.iter().find(is_it) else {
        return;
    };
    let on = !game.world().has_chosen(who, switch.flag);
    game.world_mut().choose(who, switch.flag, on);
    game.tell(who, if on { switch.on } else { switch.off });
}

/// A god types `mask`, and no mortal sees them. That others read the text there which the god has chosen for
/// coming into a room was meant, and is switched off in C++ (`POOFIN`).
pub fn mask(game: &mut impl Stage, who: CharacterId) {
    let is_masked = game.world().has_chosen(who, PlayerFlags::MASK);
    let text: &[&str] = match is_masked {
        true => &["You are no longer in mask mode.\n\r"],
        false if game.world().has_set(who, Poof::Arrival) => &[
            "You are now in mask mode, this is a very FUN command.\n\r",
            "Mortals cannot see you now.\n\r",
        ],
        false => {
            return game.tell(who, "You must have a POOFIN before you can MASK.\n\r");
        }
    };
    game.world_mut().choose(who, PlayerFlags::MASK, !is_masked);
    for line in text {
        game.tell(who, *line);
    }
}

/// Somebody types `flags`. That a god has all logged that they type is not among them.
pub fn flags(game: &mut impl Stage, who: CharacterId) {
    let chosen = game.world().chosen(who).without(PlayerFlags::LOGALL);
    for line in [
        "Player selected flags currently affecting your character:\n\r",
        &chosen.names(),
        "\n\r",
    ] {
        game.tell(who, line);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// The switch table used by turns, against the numbers in cmdtab.c
    /// and the bits of do_plrtog, do_more and do_color in structs.h.
    fn word_and_bit(flag: impl Fn(&Switch) -> PlayerFlags) {
        let number = CommandNumber(kani::any());
        kani::cover!(number.0 == 454, "sharing gold");
        kani::cover!(number.0 == 455, "taking gold");
        kani::cover!(number.0 == u16::MAX, "no switch");
        let expected = match number.0 {
            199 => Some(1 << 0),
            213 => Some(1 << 2),
            337 => Some(1 << 10),
            338 => Some(1 << 11),
            341 => Some(1 << 12),
            347 => Some(1 << 16),
            350 => Some(1 << 17),
            378 => Some(1 << 1),
            444 => Some(1 << 21),
            454 => Some(1 << 22),
            455 => Some(1 << 23),
            558 => Some(1 << 28),
            560 => Some(1 << 29),
            _ => None,
        };
        let mut found = None;
        for switch in &SWITCHES {
            if switch.command == number {
                assert!(found.is_none());
                found = Some(flag(switch).0);
            }
        }
        assert!(found == expected);
    }

    #[kani::proof]
    #[kani::unwind(15)]
    fn each_setting_has_its_bit() {
        word_and_bit(|switch| switch.flag);
    }

    #[kani::proof]
    #[kani::should_panic]
    #[kani::unwind(15)]
    fn taking_gold_instead_of_sharing_is_noticed() {
        word_and_bit(|switch| match switch.command.0 {
            454 => PlayerFlags::AUTOGOLD,
            455 => PlayerFlags::AUTOSPLIT,
            _ => switch.flag,
        });
    }
}
