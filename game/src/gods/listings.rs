//! The programs of a kind of monster, as a god reads them: `mpstat`. `do_mpstat` in mobcmd.c, and
//! `show_function` in mobprog2.c.

use crate::color::as_written;
use crate::commands::{number, whole};
use crate::find::is_named;
use crate::sight::is_immortal;
use crate::telling::{Line, Pages, Telling, padded};
use crate::world::live::{CharacterId, World};
use crate::world::number::MonsterNumber;
use crate::world::template::{Function, OldProgram};

/// Both languages, for the monsters with this number or for the first kind with these names. Whoever is no
/// god reads nothing at all.
pub fn of_a_monster(game: &mut impl Pages, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    let is = world.character(who);
    if !is.is_some_and(|is| is_immortal(is, &world.rank(who))) {
        return;
    }
    match shown(world, argument) {
        Some(text) => game.page(who, &text),
        None => {
            let text = "$CRThere is no such monster.\n\r";
            game.tell(who, Line::Colored(text.as_bytes()));
        }
    }
}

/// What a god reads for this argument, before it is [colored](crate::color::colored). None if there is no
/// such kind.
pub fn shown(world: &World, argument: &[u8]) -> Option<Vec<u8>> {
    let word = whole(argument);
    let is_number = word.first().is_some_and(u8::is_ascii_digit);
    let kinds = world.monster_kinds();
    let place = match number(word) {
        Some(number) if is_number && number >= 0 => kinds.place(MonsterNumber(number)),
        _ => {
            let mut names = kinds.iter().map(|kind| kind.name.as_bytes());
            names.position(|names| is_named(word, names))
        }
    }?;
    let kind = kinds.iter().nth(place)?;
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
    let script = programs.monsters.get(&kind.number);
    let functions = script.into_iter().flat_map(|script| &script.functions);
    let functions: Vec<u8> = functions.flat_map(function).collect();
    if functions.is_empty() {
        text.extend(b"Has no mobprograms2 attached to it\n\r\n\r");
        text.extend(line(38));
    } else {
        text.extend(b"Mobprogs2:\n\r\n\r");
        text.extend(functions);
    }
    Some(text)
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
