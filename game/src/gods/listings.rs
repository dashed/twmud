//! The programs of a kind of monster, of a kind of item or of a room, as a god reads them: `do_mpstat` in
//! mobcmd.c, `do_opstat` and `do_rpstat` in act.info.c, and `show_function` in mobprog2.c.

use crate::color::as_written;
use crate::commands::{whole, without_sign};
use crate::find::is_named;
use crate::sight::is_immortal;
use crate::telling::{Line, Pages, Telling, padded};
use crate::world::live::{CharacterId, World};
use crate::world::number::{ItemNumber, MonsterNumber, RoomNumber};
use crate::world::template::{Function, Numbered, OldProgram, Script, Table};

/// Whose programs somebody asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    /// Those with this number, or the first kind with these names.
    Monsters,
    /// The same.
    Items,
    /// It has to be a number.
    Room,
}

/// What a god reads, before it is [colored](crate::color::colored).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listing {
    /// Page by page.
    Programs(Vec<u8>),
    /// There are none, and these lines say why.
    Nothing(&'static [&'static str]),
}

use Listing::{Nothing, Programs};

/// `mpstat`, `opstat` and `rpstat`. Whoever is no god reads nothing at all.
pub fn list(game: &mut impl Pages, who: CharacterId, of: Of, argument: &[u8]) {
    let world = game.world();
    let is = world.character(who);
    if !is.is_some_and(|is| is_immortal(is, &world.rank(who))) {
        return;
    }
    match shown(world, of, argument) {
        Programs(text) => game.page(who, &text),
        Nothing(why) => {
            for line in why {
                game.tell(who, Line::Colored(line.as_bytes()));
            }
        }
    }
}

/// What a god reads for this argument.
pub fn shown(world: &World, of: Of, argument: &[u8]) -> Listing {
    let word = whole(argument);
    match of {
        Of::Monsters => of_monsters(world, word),
        Of::Items => of_items(world, word),
        Of::Room => of_a_room(world, word),
    }
}

/// The place of the kind that is meant, by its number or as the first one with these names.
pub(super) fn place<K: Numbered>(
    kinds: &Table<K>,
    word: &[u8],
    numbered: impl Fn(i32) -> K::Number,
    names: impl Fn(&K) -> &[u8],
) -> Option<usize> {
    let number = without_sign(word).map(|number| number as i32);
    match number.filter(|number| *number >= 0) {
        Some(number) => kinds.place(numbered(number)),
        None => kinds.iter().position(|kind| is_named(word, names(kind))),
    }
}

/// Only the newer language is for items.
fn of_items(world: &World, word: &[u8]) -> Listing {
    let kinds = world.item_kinds();
    let place = place(kinds, word, ItemNumber, |kind| kind.name.as_bytes());
    let Some(kind) = place.and_then(|place| kinds.iter().nth(place)) else {
        return Nothing(&["$CRThere is no such object.\n\r"]);
    };
    match functions(world.programs().items.get(&kind.number)) {
        Some(functions) => Programs([b"Objprogs2:\n\r\n\r".to_vec(), functions].concat()),
        None => Nothing(&[
            "Has no objprogams2 attached to it.\n\r",
            "----------------------------------\n\r",
        ]),
    }
}

/// And for rooms.
fn of_a_room(world: &World, word: &[u8]) -> Listing {
    let Some(number) = without_sign(word) else {
        return Nothing(&["Room supplied must be a number.\n\r"]);
    };
    let number = RoomNumber(number);
    if world.find_room(number).is_none() {
        return Nothing(&["$CRThere is no such room.\n\r"]);
    }
    match functions(world.programs().rooms.get(&number)) {
        Some(functions) => Programs([b"Roomprogs2:\n\r\n\r".to_vec(), functions].concat()),
        None => Nothing(&[
            "Has no roomprogams2 attached to it.\n\r",
            "-----------------------------------\n\r",
        ]),
    }
}

/// Both languages are for monsters.
fn of_monsters(world: &World, word: &[u8]) -> Listing {
    let kinds = world.monster_kinds();
    let place = place(kinds, word, MonsterNumber, |kind| kind.name.as_bytes());
    let found = place.and_then(|place| Some((place, kinds.iter().nth(place)?)));
    let Some((place, kind)) = found else {
        return Nothing(&["$CRThere is no such monster.\n\r"]);
    };
    let programs = world.programs();

    let mut text = line(61);
    let number = format!("]  vnum: [{}] realnum:[{place}]\n\r", kind.number.0);
    text.extend([b"Mob: [", kind.name.as_bytes(), number.as_bytes()].concat());
    text.extend(line(65));
    let old = programs.old.get(&kind.number).into_iter().flatten();
    let old: Vec<u8> = old.flat_map(old_program).collect();
    if old.is_empty() {
        text.extend(b"Has no mobprograms attached to it\n\r\n\r");
        text.extend(line(65));
    }
    text.extend(old);
    match functions(programs.monsters.get(&kind.number)) {
        Some(functions) => text.extend([b"Mobprogs2:\n\r\n\r".to_vec(), functions].concat()),
        None => {
            text.extend(b"Has no mobprograms2 attached to it\n\r\n\r");
            text.extend(line(38));
        }
    }
    Programs(text)
}

/// All functions of a script, if it has any.
fn functions(script: Option<&Script>) -> Option<Vec<u8>> {
    let functions = &script?.functions;
    (!functions.is_empty()).then(|| functions.iter().flat_map(function).collect())
}

fn line(dashes: usize) -> Vec<u8> {
    let mut line = vec![b'-'; dashes];
    line.extend(b"\n\r");
    line
}

fn old_program(program: &OldProgram) -> Vec<u8> {
    let argument = program.argument.as_bytes();
    let head = format!("Type: [{}]  Arguments: [", program.trigger.name());
    let commands = as_written(program.commands.as_bytes());
    let mut text = line(61);
    text.extend([head.as_bytes(), argument, b"]\n\r"].concat());
    text.extend([line(48), commands, b"\r".to_vec(), line(65)].concat());
    text
}

/// A function of the newer language: `show_function`.
fn function(function: &Function) -> Vec<u8> {
    let mut text = b"Name: [".to_vec();
    padded(&mut text, function.name.as_bytes(), 20);
    let count = function.each_parameter().count();
    text.extend(format!("], Num Args: [{count:<2}], Args: [").bytes());
    text.extend([function.parameters.as_bytes(), b"]\n\r"].concat());
    let code = as_written(function.code.as_bytes());
    text.extend([line(50), code, b"\n\r".to_vec(), line(50)].concat());
    text
}
