//! What a god does for the game, and which commands they have for that: `do_wizset` with patch 0372
//! and `do_wizcomm` in act.wizard.c.

use crate::channels::log::all_gods_read;
use crate::commands::{Command, Group, Groups, begins, first_that_counts};
use crate::find::unseen::real_names;
use crate::find::{self, People, Wanted};
use crate::oneself;
use crate::player::saving::{Saving, save};
use crate::telling::{Act, Line, Pages, Telling, To};
use crate::world::live::{CharacterId, Kind, World};
use crate::world::trust;

/// What a god can be, by the bits of [`God::position`](savefile::record::God), and what a god is trusted with
/// who begins as one: `pos_list` in cmdtab.c.
const OFFICES: [(&str, Groups, i8); 14] = [
    ("project_manager", Groups::ALL, 10),
    ("assistant_manager", Groups::ALL, 10),
    ("head_builder", HEAD_BUILDER, 9),
    ("head_questor", HEAD_BUILDER.with(Group::Snoop), 9),
    ("coder", CODER, 7),
    ("builder", BUILDER, 5),
    ("ambassador", AMBASSADOR, 2),
    ("questor", QUESTOR, 4),
    ("newbie_helper", HELPER, 1),
    ("webmaster", HELPER, 3),
    ("senior_coder", SENIOR_CODER, 8),
    ("senior_builder", BUILDER.with(Group::Shutdown), 6),
    ("damned", GENERAL, 1),
    ("noposition", Groups(0), 0),
];

const GENERAL: Groups = Groups(0).with(Group::General);
const AMBASSADOR: Groups = GENERAL.with(Group::Slay);
const HELPER: Groups = AMBASSADOR
    .with(Group::Show)
    .with(Group::Reimb)
    .with(Group::Transfer)
    .with(Group::Purge);
const QUESTOR: Groups = HELPER
    .with(Group::Redit)
    .with(Group::Poof)
    .with(Group::Switch)
    .with(Group::String)
    .with(Group::Load)
    .with(Group::Restore)
    .with(Group::Judge);
const BUILDER: Groups = QUESTOR
    .with(Group::Echo)
    .with(Group::Freeze)
    .with(Group::Force)
    .with(Group::Noshout)
    .with(Group::Player);
const CODER: Groups = BUILDER.with(Group::Pload);
const SENIOR_CODER: Groups = CODER
    .with(Group::Advance)
    .with(Group::Set)
    .with(Group::Oload);
const HEAD_BUILDER: Groups = SENIOR_CODER
    .with(Group::Ban)
    .with(Group::Stealth)
    .with(Group::Absolve)
    .with(Group::System);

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
    theirs
        .map(|(_, (office, ..))| format!(" {office}"))
        .collect()
}

/// `wizset`: a god says what another one is, and which groups of commands they have. Only a player in their own
/// body can be a god.
pub fn wizset(game: &mut (impl Saving + Pages), who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.rank(who).trust < trust::IMPLEMENTOR {
        let name = called(world, who);
        let text = b" attempted to use a wizset command. The attempt is however laughable";
        game.tell(who, "Pft!");
        return all_gods_read(game, &[&name[..], text].concat());
    }
    let (word, behind) = first_that_counts(argument);
    if argument.is_empty() {
        return explains(game, who);
    }
    let (name, behind) = match behind {
        b"" => (None, behind),
        _ => {
            let (name, behind) = first_that_counts(behind);
            (Some(name), behind)
        }
    };
    let other = match name {
        None => None,
        Some(name) => {
            let found = find::person(game, who, Wanted::read(&name), People::HereOrInTheWorld);
            let Some(other) = found else {
                return explains(game, who);
            };
            if !game.world().is_themselves(other) {
                return game.tell(who, super::ONLY_PLAYERS);
            }
            Some(other)
        }
    };
    let office = || {
        let (word, _) = first_that_counts(behind);
        let mut all = OFFICES.iter().enumerate();
        all.find(|(_, (office, ..))| begins(&word, office))
    };
    match &word[..] {
        word if begins(word, "help") => explains(game, who),
        word if begins(word, "commands") => lists_groups(game, who),
        word if begins(word, "all") || begins(word, "off") => {
            let Some(other) = other else {
                return game.tell(who, "You need a player name.\n\r");
            };
            let (groups, text) = match begins(word, "all") {
                true => (Groups::ALL, ALL_ON),
                false => (Groups(0), "All commands set off.\n\r"),
            };
            game.world_mut().may_do(other, groups);
            game.tell(who, text);
        }
        word if begins(word, "init") => match other.zip(office()) {
            Some((other, (bit, office))) => begins_as(game, who, other, (bit, office)),
            None => lists_offices(game, who),
        },
        word if begins(word, "position") => {
            let Some((other, (bit, (office, ..)))) = other.zip(office()) else {
                return lists_offices(game, who);
            };
            let is = match game.world_mut().turns_office(other, 1 << bit) {
                true => "now",
                false => "no longer",
            };
            let name = real_names(game.world(), other).to_vec();
            let text = format!(" is {is} a {office}.\n\r");
            game.tell(who, &[&name[..], text.as_bytes()].concat());
        }
        word => {
            let Some(other) = other else {
                return game.tell(who, "Get a player.\n\r");
            };
            let mut all = GROUPS.iter();
            let Some((name, group)) = all.find(|(name, _)| begins(word, name)) else {
                return lists_groups(game, who);
            };
            let world = game.world_mut();
            let had = groups_of(world, other);
            let (groups, done) = match had.has(*group) {
                true => (had.without(*group), "removed"),
                false => (had.with(*group), "added"),
            };
            world.may_do(other, groups);
            game.tell(who, format!("{name} {done}.\n\r").as_bytes());
        }
    }
}

const ALL_ON: &str = "All commands set on.\n\r";

/// Somebody is a god, with what comes with their office.
fn begins_as(
    game: &mut impl Saving,
    who: CharacterId,
    other: CharacterId,
    (bit, (office, groups, trust)): (usize, &(&'static str, Groups, i8)),
) {
    let world = game.world_mut();
    if !world.is_trusted(other, *trust) {
        return;
    }
    world.has_office(other, 1 << bit);
    world.may_do(other, *groups);
    let name = real_names(world, other).to_vec();
    if *groups == Groups::ALL {
        game.tell(who, ALL_ON);
    }
    let text = format!(" is now a {office} with default god commands.\n\r");
    game.tell(who, &[&name[..], text.as_bytes()].concat());
    let text = "You eat Ambrosia that $Cg$n$CB has given you!";
    game.act(&Act::new(text, who).towards(other), To::Other);
    let now = game.now();
    oneself::score(game, other, now);
    // The original calls do_restore with command number zero, which returns at once.
    game.tell(who, "You restore them.\n\r");
    game.tell(who, "You make them save.\n\r");
    save(game, other, false);
}

fn explains(game: &mut impl Telling, who: CharacterId) {
    for line in [
        "wizset <command> <name>\n\r",
        "wizset commands -- List of all commands.\n\r",
        "wizset all <name> -- Set all available commands.\n\r",
        "wizset init <name> <position> -- Sets default values.\n\r",
        "wizset position <name> <position> -- Sets or removes the postion.\n\r",
    ] {
        game.tell(who, line);
    }
}

fn lists_groups(game: &mut impl Pages, who: CharacterId) {
    game.tell(who, "The following commands can be set:\n\r");
    let all = in_columns(GROUPS.iter().map(|(word, _)| *word), 12, 6);
    game.page(who, (all + "\n\r").as_bytes());
}

fn lists_offices(game: &mut impl Pages, who: CharacterId) {
    game.tell(who, "Please specify one of the following positions:\n\r");
    let all = in_columns(OFFICES.iter().map(|(office, ..)| *office), 20, 3);
    game.page(who, (all + "\n\r").as_bytes());
}

fn called(world: &World, who: CharacterId) -> Vec<u8> {
    let is = world.character(who).map(|is| &is.about().short_description);
    is.map(|name| name.as_bytes().to_vec()).unwrap_or_default()
}

/// The groups that they have.
fn groups_of(world: &World, who: CharacterId) -> Groups {
    let player = world.character(who).and_then(|is| is.player());
    player.map_or(Groups(0), |player| Groups(player.rank.god.commands.into()))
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
        &in_columns(commands, 12, 6),
        "\n\r\n\rAnd has the following bits set...\n\r",
        &in_columns(theirs.map(|(word, _)| *word), 12, 5),
        "\n\r",
    ];
    game.page(who, text.concat().as_bytes());
}

/// So many in a line, each at least so wide.
fn in_columns(words: impl Iterator<Item = &'static str>, width: usize, columns: usize) -> String {
    let mut text = String::new();
    for (count, word) in (1..).zip(words) {
        text += &format!("{word:<width$}");
        if count % columns == 0 {
            text += "\n\r";
        }
    }
    text
}
