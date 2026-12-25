//! What people choose for themselves with one word: `brief`, `color`, `more`, `mask` and the like, and what
//! they have chosen. `do_plrtog`, `do_color`, `do_mask` and `do_flags` in act.other.c, and `do_more` in
//! act.comm.c.

use crate::commands::CommandNumber;
use crate::telling::{Stage, Telling};
use crate::world::flags::{PlayerFlags, Worded};
use crate::world::live::CharacterId;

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

/// A god wants to look like something in the room, and types `mask`. What the others read there is what the
/// god has chosen for coming into a room.
pub fn mask(game: &mut impl Stage, who: CharacterId) {
    let is_masked = game.world().has_chosen(who, PlayerFlags::MASK);
    // What a god has chosen does not go along into another shape.
    let has_words = || {
        let player = game.world().character(who).and_then(|is| is.player());
        player.is_some_and(|player| player.rank.poofs.set & COMES != 0)
    };
    let text: &[&str] = match is_masked {
        true => &["You are no longer in mask mode.\n\r"],
        false if has_words() => &IN_A_MASK,
        false => {
            return game.tell(who, "You must have a POOFIN before you can MASK.\n\r");
        }
    };
    game.world_mut().choose(who, PlayerFlags::MASK, !is_masked);
    for line in text {
        game.tell(who, *line);
    }
}

/// `BIT_POOF_IN`: the god has chosen what others read when they come.
const COMES: i8 = 1;

const IN_A_MASK: [&str; 11] = [
    "You are now in mask mode, this is a very FUN command.\n\r",
    "Your POOFIN is used to MASK you in a room.\n\r",
    "When someone types look in a room and if\n\r",
    "your poofin is: A piece of bread lies here, then\n\r",
    "when people walk into the room, this is what they will\n\r",
    "see! You can mask yourself as ANYTHING, kind of like snooping\n\r",
    "but much more fun!  Remember to be silent while in the room, or it will say\n\r",
    "your name!  Also, you will NOT appear on the who god list to mortals\n\r",
    "while in masked mode!\n\r",
    "Do not go wizinvis while masked, or people will not be able to see\n\r",
    "you in masked mode.  Besides, you DO NOT show up on WHO GOD while masked!\n\r",
];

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
