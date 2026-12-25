//! Somebody gives a word a line of their own, or takes it back: `do_alias` and `do_unalias` in act.other.c.
//! [`interpret`](crate::commands::interpret) then takes the line when they type the word.

use crate::commands::without_blanks;
use crate::save::{Alias, Aliases, ShortText};
use crate::telling::{Stage, Telling};
use crate::world::live::CharacterId;

/// What the server has as the word of a place that is free. So no word begins with it.
const MARK: u8 = b'!';

/// Somebody types `alias` and this behind it: `alias gg get all`. With nothing behind it they read all that
/// they have.
pub fn alias(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    if game.world().player_of(who).is_none() {
        return game.tell(who, "Alias can not be used by monsters.\n\r");
    }
    let (word, line) = first(argument);
    if word.is_empty() {
        return list(game, who);
    }
    if word.starts_with(&[MARK]) {
        return game.tell(who, "Aliases cannot begin with an !\n\r");
    }
    let [word, line] = [word, line].map(|text| ShortText::cut(text).0);
    let Some(alias) = Alias::new(word, line) else {
        return game.tell(who, "Use unalias <alias> to remove an alias.\n\r");
    };
    let own = game.world_mut().settings_mut(who);
    if !own.is_some_and(|own| own.aliases.give(alias)) {
        game.tell(who, "Sorry, you have to remove another alias !\n\r");
    }
}

fn list(game: &mut impl Stage, who: CharacterId) {
    let own = game.world().player_of(who).map(|player| &player.settings);
    let aliases = own.into_iter().flat_map(|own| own.aliases.iter());
    // An old save can have some that begin with the mark. They count nowhere.
    let shown = aliases.filter(|alias| !alias.word().as_bytes().starts_with(&[MARK]));
    let line = |alias: &Alias| {
        let [word, line] = [alias.word(), alias.line()].map(ShortText::as_bytes);
        [word, b": ", line, b"\n\r"].concat()
    };
    let lines: Vec<_> = shown.map(line).collect();
    game.tell(who, "Your aliases:\n\r");
    for line in &lines {
        game.tell(who, line);
    }
    let count = format!("({}/{})\n\r", lines.len(), Aliases::MOST);
    game.tell(who, count.as_bytes());
}

/// Somebody types `unalias` and this behind it.
pub fn unalias(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let (word, _) = first(argument);
    if game.world().player_of(who).is_none() {
        return game.tell(who, "Unalias can not be used by monsters.\n\r");
    }
    if word.is_empty() || word.starts_with(&[MARK]) {
        return;
    }
    let own = game.world_mut().settings_mut(who);
    if !own.is_some_and(|own| own.aliases.take(word)) {
        game.tell(who, "You don't have that alias defined !\n\r");
    }
}

/// The first word, and what follows it. Only a space parts them here.
fn first(argument: &[u8]) -> (&[u8], &[u8]) {
    let line = without_blanks(argument);
    let end = line.iter().position(|byte| *byte == b' ');
    let (word, rest) = line.split_at(end.unwrap_or(line.len()));
    (word, without_blanks(rest))
}
