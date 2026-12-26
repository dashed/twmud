//! What a god does for the game, and which commands they have for that: `do_wizcomm` in act.wizard.c.

use crate::commands::{Command, Group, Groups, begins, first_that_counts};
use crate::find::{self, People, Wanted};
use crate::telling::{Line, Pages, Telling};
use crate::world::live::{CharacterId, Kind};

/// What a god can be, by the bits of [`God::position`](savefile::record::God): `pos_list` in
/// cmdtab.c.
const OFFICES: [&str; 14] = [
    "project_manager",
    "assistant_manager",
    "head_builder",
    "head_questor",
    "coder",
    "builder",
    "ambassador",
    "questor",
    "newbie_helper",
    "webmaster",
    "senior_coder",
    "senior_builder",
    "damned",
    "noposition",
];

/// What a god reads of the groups, in this order: `gcmd_list` in cmdtab.c.
const GROUPS: [(&str, Group); 32] = [
    ("wizset", Group::Wizset),
    ("general", Group::General),
    ("redit", Group::Redit),
    ("restore", Group::Restore),
    ("snoop", Group::Snoop),
    ("noshout", Group::Noshout),
    ("poof", Group::Poof),
    ("force", Group::Force),
    ("chpwd", Group::Chpwd),
    ("set", Group::Set),
    ("slay", Group::Slay),
    ("load", Group::Load),
    ("pload", Group::Pload),
    ("oload", Group::Oload),
    ("transfer", Group::Transfer),
    ("purge", Group::Purge),
    ("shutdown", Group::Shutdown),
    ("string", Group::String),
    ("switch", Group::Switch),
    ("system", Group::System),
    ("freeze", Group::Freeze),
    ("absolve", Group::Absolve),
    ("stealth", Group::Stealth),
    ("show", Group::Show),
    ("player", Group::Player),
    ("ban", Group::Ban),
    ("stat", Group::Stat),
    ("advance", Group::Advance),
    ("judge", Group::Judge),
    ("echo", Group::Echo),
    ("high", Group::High),
    ("reimb", Group::Reimb),
];

/// All that somebody with this position is, each with a space before it.
pub(crate) fn offices(position: i32) -> String {
    let all = OFFICES.iter().enumerate();
    let theirs = all.filter(|(bit, _)| position >> bit & 1 != 0);
    theirs.map(|(_, office)| format!(" {office}")).collect()
}

/// `wizcomm`: a god reads what another one is, and which commands and groups they have. It says so of
/// anybody, and most have none.
pub fn show(game: &mut impl Pages, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let is = world.character(who);
    if is.is_none_or(|is| is.kind() != Kind::Player) {
        return;
    }
    let (name, _) = first_that_counts(argument);
    let asks = begins(&name, "help") || begins(&name, "list");
    let named = || find::person(game, who, Wanted::read(&name), People::HereOrInTheWorld);
    let other = (!asks).then(named).flatten();
    let Some(is) = other.and_then(|other| world.character(other)) else {
        return game.tell(who, "wizcomm <player>\n\r");
    };
    let god = is.player().map(|player| player.rank.god.clone());
    let (position, groups) = god.map_or((0, Groups::default()), |god| {
        (god.position, Groups(god.commands.into()))
    });
    let called = is.about().short_description.as_bytes().to_vec();
    let offices = offices(position);
    let title = [
        b"$Cy",
        called.as_slice(),
        b"$CN is a",
        offices.as_bytes(),
        b".\n\r",
    ];
    game.tell(who, Line::Colored(&title.concat()));
    let title = [b"$Cr", &called[..], b" has the following commands:$CN\n\r"];
    game.tell(who, Line::Colored(&title.concat()));

    let has = |command: &Command| command.needs().group.is_some_and(|group| groups.has(group));
    let commands = Command::all().filter(has).map(Command::name);
    let theirs = GROUPS.iter().filter(|(_, group)| groups.has(*group));
    let text = [
        &in_columns(commands, 6),
        "\n\r\n\rAnd has the following bits set...\n\r",
        &in_columns(theirs.map(|(word, _)| *word), 5),
        "\n\r",
    ];
    game.page(who, text.concat().as_bytes());
}

fn in_columns(words: impl Iterator<Item = &'static str>, columns: usize) -> String {
    let mut text = String::new();
    for (count, word) in (1..).zip(words) {
        text += &format!("{word:<12}");
        if count % columns == 0 {
            text += "\n\r";
        }
    }
    text
}
