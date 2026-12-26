//! Which numbers no room, item or monster has, for whoever builds something new: `do_qfunction` in
//! act.wizard.c.

use super::whom::trust;
use crate::commands::{begins, first_that_counts, long_number, without_blanks};
use crate::telling::Telling;
use crate::world::live::{CharacterId, World};

/// Numbers that nobody has, between two that somebody has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Gap {
    first: i64,
    last: i64,
}

impl Gap {
    fn long(self) -> i64 {
        self.last - self.first + 1
    }
}

/// Those of at least this length, each with what comes right after it. The numbers are in their order.
fn gaps<T>(
    numbers: impl Iterator<Item = (i64, T)>,
    from: i64,
    least: i64,
) -> impl Iterator<Item = (Gap, T)> {
    let mut next = from;
    let gaps = numbers.map(move |(number, what)| {
        let first = std::mem::replace(&mut next, number + 1);
        let last = number - 1;
        (Gap { first, last }, what)
    });
    gaps.filter(move |(gap, _)| gap.long() >= least)
}

/// `qfunc rooms|items|mobs NUMBER`: all gaps of so many numbers and more.
pub fn qfunc(game: &mut impl Telling, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if trust(world, who) < 1 {
        let text = "Silly Mortal. Quilan's Debug functions are for gods.\n\r";
        return game.tell(who, text);
    }
    let argument = without_blanks(argument);
    if argument.is_empty() {
        return game.tell(who, "Format is qfunc <room|mob|item> <num>\n\r");
    }
    let (what, behind) = first_that_counts(argument);
    let Some(least) = long_number(behind).filter(|least| *least > 0) else {
        let text = "You must specify atleast a 1 room range\n\r";
        return game.tell(who, text);
    };
    let lines = lines(world, &what, least);
    game.tell(who, "\n\r");
    for line in lines {
        game.tell(who, &line);
    }
}

fn lines(world: &World, what: &[u8], least: i64) -> Vec<String> {
    let mut lines = Vec::new();
    if begins(what, "rooms") {
        lines.push("Rooms:\n\r".to_owned());
        lines.push("Start   End   (Range) Zone #\n\r".to_owned());
        let rooms = { world.rooms() }.map(|(_, room)| (room.number().0, room.zone.0));
        for (gap, zone) in gaps(rooms, 0, least) {
            lines.push(format!("{}  {zone:4}\n\r", shown(gap)));
        }
    } else if begins(what, "items") {
        let numbers = { world.item_kinds().iter() }.map(|kind| kind.number.0.into());
        of_kinds(&mut lines, "Items:\n\r", numbers, least);
    } else if begins(what, "mobs") {
        let numbers = { world.monster_kinds().iter() }.map(|kind| kind.number.0.into());
        of_kinds(&mut lines, "Mobs:\n\r", numbers, least);
    }
    lines
}

/// What is before the first kind is no gap.
fn of_kinds(
    lines: &mut Vec<String>,
    head: &str,
    mut numbers: impl Iterator<Item = i64>,
    least: i64,
) {
    lines.push(head.to_owned());
    lines.push("Start   End   (Range)\n\r".to_owned());
    let Some(first) = numbers.next() else {
        return;
    };
    let gaps = gaps(numbers.map(|number| (number, ())), first + 1, least);
    lines.extend(gaps.map(|(gap, ())| shown(gap) + "\n\r"));
}

fn shown(gap: Gap) -> String {
    format!("{:5} - {:5} ({:5})", gap.first, gap.last, gap.long())
}
