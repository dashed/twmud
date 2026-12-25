//! Where somebody is, by the will of a god: `goto`, `home`, `at`, `transfer`, `teleport` and `scatter`, all
//! of them in act.wizard.c, and `find_target_room` of utility.c.

use super::seen::comes_or_goes;
use super::whom::{Above, Deed, Right, Scatter, Teleport, Transfer, TransferAll, right, trust};
use crate::commands::{first_that_counts, halves, number, without_space};
use crate::fight;
use crate::find::{self, People, Things, Wanted, is_named, unseen::real_names};
use crate::following::Obeying;
use crate::movement::{self, come_into};
use crate::random::Random;
use crate::sight::is_player;
use crate::telling::{Act, Line, Telling, To};
use crate::world::flags::{PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, Place, Poof, RoomId, World};
use crate::world::number::RoomNumber;
use crate::world::trust::{CREATOR, GREAT_GOD, LORD};

/// `WORLD_SIZE`: the numbers of rooms end in front of it.
const NUMBERS: i32 = 50_000;

/// Where a god is at home who has not said so.
const FIRST_HOME: RoomNumber = RoomNumber(20);

/// What is done here takes both.
pub trait Scene: movement::Scene + Obeying {}

impl<T: movement::Scene + Obeying> Scene for T {}

/// Whether this is the beginning of the word, however it is written: `is_abbrev`.
fn begins(typed: &[u8], word: &[u8]) -> bool {
    let start = word.get(..typed.len());
    !typed.is_empty() && start.is_some_and(|start| start.eq_ignore_ascii_case(typed))
}

/// The number of a room that somebody typed. A name can begin with a number and a dot.
fn is_a_number(typed: &[u8]) -> Option<i32> {
    let is_one = typed.first().is_some_and(u8::is_ascii_digit) && !typed.contains(&b'.');
    is_one.then(|| number(typed)).flatten()
}

fn has(world: &World, room: RoomId, flag: RoomFlags) -> bool {
    world.room(room).is_some_and(|room| room.flags.has(flag))
}

/// In a shape and in a borrowed monster a god does none of this.
fn is_a_monster(world: &World, who: CharacterId) -> bool {
    world.character(who).is_none_or(|is| is.player().is_none())
}

fn find_room(world: &World, number: i32) -> Option<RoomId> {
    world.find_room(RoomNumber(number.into()))
}

/// Where the item lies that somebody means, if it is on the floor.
fn floor_under(world: &World, found: ItemId) -> Option<RoomId> {
    match world.place(found) {
        Some(Place::Room(room)) => Some(room),
        _ => None,
    }
}

/// A god goes anywhere: `do_goto`.
pub fn goto(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let Some(to) = where_to(game, who, without_space(argument)) else {
        return;
    };
    let (world, own) = (game.world(), trust(game.world(), who));
    let refused = if has(world, to, RoomFlags::IMMORT_RM) && own == 0 {
        Some("Who do you think you are, an Immortal?\n\r")
    } else if has(world, to, RoomFlags::BRUJAH_RM) && !world.has_chosen(who, PlayerFlags::BRUJAH) {
        Some("It takes real magic to go there.\n\r")
    } else if has(world, to, RoomFlags::GOD_RM) && own < LORD {
        Some("Who do you think you are, a God?\n\r")
    } else {
        None
    };
    if let Some(text) = refused {
        return game.tell(who, text);
    }
    comes_or_goes(game, who, Poof::Departure);
    if game.world().opponent(who).is_some() {
        fight::stop(game, who);
    }
    if come_into(game, who, to).is_err() {
        return;
    }
    comes_or_goes(game, who, Poof::Arrival);
    game.look(who);
}

/// The room that `goto` means. Whoever reads why there is none goes nowhere.
fn where_to(game: &mut impl Scene, who: CharacterId, typed: &[u8]) -> Option<RoomId> {
    let colored = |text: &'static str| Line::Colored(text.as_bytes());
    if typed.is_empty() {
        let text = "$CRYou must supply a room number or a name or type goto home.\n\r";
        game.tell(who, colored(text));
        return None;
    }
    if let Some(number) = is_a_number(typed) {
        if let Some(room) = find_room(game.world(), number) {
            return Some(room);
        }
        if trust(game.world(), who) < CREATOR || number < 0 {
            let text = "$CRNo room exists with that number.\n\r";
            game.tell(who, colored(text));
            return None;
        }
        if number >= NUMBERS {
            game.tell(who, colored("$CRSorry, that room # is too large.\n\r"));
            return None;
        }
        game.tell(who, colored("$CRYou form order out of chaos.\n\r"));
        let made = game.world_mut().makes_a_room(RoomNumber(number.into()));
        return made.ok();
    }
    if begins(typed, b"home") {
        let home = game.world().home_of(who).unwrap_or_else(|| {
            game.world_mut().is_at_home(who, FIRST_HOME);
            FIRST_HOME
        });
        let room = game.world().find_room(home);
        if room.is_none() {
            let text = "$CRBetter create your home first bozo...\n\r";
            game.tell(who, colored(text));
        }
        return room;
    }
    let wanted = Wanted::read(typed);
    if let Some(other) = find::person(game, who, wanted, People::World) {
        let room = game.world().room_of(other);
        if room.is_none() {
            game.log(b"Massive error in do_goto. Everyone Off NOW.");
        }
        return room;
    }
    let Some(item) = find::item(game, who, wanted, Things::World) else {
        game.tell(who, "No such creature or object around.\n\r");
        return None;
    };
    let room = floor_under(game.world(), item);
    if room.is_none() {
        let text = "The object is not available.\n\r\
                    Try where #.object to nail its room number.\n\r";
        game.tell(who, text);
    }
    room
}

/// A god does something in another room, and is back: `do_at`.
pub fn at(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let (typed, line) = halves(argument);
    let there = match place_of(game, who, typed) {
        Ok(there) => there,
        Err(text) => return game.tell(who, Line::Colored(text.as_bytes())),
    };
    if has(game.world(), there, RoomFlags::GOD_RM) && trust(game.world(), who) < LORD {
        let text = "$CRIf they wanted you nosing around it wouldn't be GOD_ROOM, now would it?\n\r";
        return game.tell(who, Line::Colored(text.as_bytes()));
    }
    let before = game.world().room_of(who);
    if come_into(game, who, there).is_err() {
        return;
    }
    game.does(who, line);
    if let Some(before) = before
        && game.world().room_of(who) == Some(there)
    {
        // Whoever was there may be gone, and then the god is there still.
        let _ = come_into(game, who, before);
    }
}

/// The room that `at` means, or what they read who mean none.
fn place_of(game: &impl Scene, who: CharacterId, typed: &[u8]) -> Result<RoomId, &'static str> {
    if typed.is_empty() {
        return Err("$CRYou must supply a room number or a name.\n\r");
    }
    let world = game.world();
    if let Some(number) = is_a_number(typed) {
        return find_room(world, number).ok_or("$CRNo room exists with that number.\n\r");
    }
    let wanted = Wanted::read(typed);
    if let Some(other) = find::person(game, who, wanted, People::HereOrInTheWorld) {
        return (world.room_of(other)).ok_or("$CRNo such creature or object around.\n\r");
    }
    match find::item(game, who, wanted, Things::World) {
        Some(item) => floor_under(world, item).ok_or("$CRThe object is not available.\n\r"),
        None => Err("$CRNo such creature or object around.\n\r"),
    }
}

/// Somebody whom a god means, wherever they are.
fn anybody(game: &impl Scene, who: CharacterId, typed: &[u8]) -> Option<CharacterId> {
    find::person(game, who, Wanted::read(typed), People::World)
}

/// Somebody comes to the god, or all who play and may be brought: `do_trans`.
pub fn transfer(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let typed = without_space(argument);
    if typed.is_empty() {
        return game.tell(who, "Who do you wish to transfer?\n\r");
    }
    if typed.eq_ignore_ascii_case(b"all") {
        for other in game.playing() {
            if other == who {
                continue;
            }
            if let Ok(right) = right::<TransferAll>(game.world(), who, other) {
                brings(game, right);
            }
        }
        return game.tell(who, "Ok.\n\r");
    }
    let Some(other) = anybody(game, who, typed) else {
        return game.tell(who, "No-one by that name around.\n\r");
    };
    match right::<Transfer>(game.world(), who, other) {
        Ok(right) => {
            brings(game, right);
            game.tell(who, "Ok.\n\r");
        }
        Err(Above) => game.tell(who, Line::Colored(b"$CGI think $CRNOT$CN!\n\r")),
    }
}

/// They are here now.
fn brings(game: &mut impl Scene, right: Right<impl Deed>) {
    let (who, other) = (right.by(), right.to());
    let Some(here) = game.world().room_of(who) else {
        return;
    };
    let text = "$Cg$n$CB disappears with a loud bang!";
    game.act(&Act::new(text, other), To::Room);
    if come_into(game, other, here).is_err() {
        return;
    }
    let text = "$Cg$n$CB arrives with a blinding flash of green light.";
    game.act(&Act::new(text, other), To::Room);
    let text = "$Cg$n$CB has transferred you!";
    game.act(&Act::new(text, who).towards(other), To::Other);
    game.look(other);
}

/// Somebody is sent to a room: `do_teleport`.
pub fn teleport(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (name, behind) = first_that_counts(argument);
    let (place, _) = first_that_counts(behind);
    if name.is_empty() {
        return game.tell(who, "Whom do you wish to teleport?\r\n");
    }
    let Some(other) = anybody(game, who, &name) else {
        return game.tell(who, "No-one by that name around.\n\r");
    };
    if other == who {
        return game.tell(who, "Use 'goto' to teleport yourself.\r\n");
    }
    let Ok(right) = right::<Teleport>(game.world(), who, other) else {
        return game.tell(who, "Maybe you shouldn't do that.\r\n");
    };
    if place.is_empty() {
        return game.tell(who, "Where do you wish to send this person?\r\n");
    }
    let to = match target(game, who, &place) {
        Ok(to) => to,
        Err(text) => return game.tell(who, text),
    };
    let world = game.world();
    if has(world, to, RoomFlags::IMMORT_RM) && trust(world, other) == 0 {
        let text = "Trying to send a mortal to an Immortal room?  I think not!\n\r";
        return game.tell(who, text);
    }
    if has(world, to, RoomFlags::GOD_RM) && trust(world, who) < LORD {
        return game.tell(who, "Who do you think you are, a God?\n\r");
    }
    game.tell(who, "Ok.\n\r");
    sends(game, right, to);
}

fn sends(game: &mut impl Scene, right: Right<Teleport>, to: RoomId) {
    let (who, other) = (right.by(), right.to());
    let text = "$n disappears in a puff of smoke.";
    game.act(&Act::new(text, other), To::Room);
    if come_into(game, other, to).is_err() {
        return;
    }
    let text = "$n arrives from a puff of smoke.";
    game.act(&Act::new(text, other), To::Room);
    let text = "$n has teleported you!";
    game.act(&Act::new(text, who).towards(other), To::Other);
    game.look(other);
}

/// The room that somebody means where another one is sent: `find_target_room`. Otherwise what they read
/// of it.
pub fn target(game: &impl Scene, who: CharacterId, typed: &[u8]) -> Result<RoomId, &'static str> {
    let (typed, _) = first_that_counts(typed);
    if typed.is_empty() {
        return Err("You must supply a room number or name.\r\n");
    }
    let world = game.world();
    let nobody = "No such creature or object around.\r\n";
    let wanted = Wanted::read(&typed);
    let to = if let Some(number) = is_a_number(&typed) {
        find_room(world, number).ok_or("No room exists with that number.\r\n")?
    } else if let Some(other) = find::person(game, who, wanted, People::HereOrInTheWorld) {
        world.room_of(other).ok_or(nobody)?
    } else if let Some(item) = find::item(game, who, wanted, Things::Anywhere) {
        floor_under(world, item).ok_or("That object is not available.\r\n")?
    } else {
        return Err(nobody);
    };
    if trust(world, who) < GREAT_GOD {
        if has(world, to, RoomFlags::GOD_RM) {
            return Err("You are not godly enough to use that room!\r\n");
        }
        if has(world, to, RoomFlags::IMMORT_RM) && world.people(to).count() > 1 {
            return Err("There's a private conversation going on in that room.\r\n");
        }
    }
    Ok(to)
}

/// All that lies here and all monsters, or only what this names, fall to anywhere: `do_scatter`. A
/// player falls whom it names.
pub fn scatter(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let spaces = argument.iter().take_while(|byte| **byte == b' ').count();
    let named = &argument[spaces..];
    let Some(here) = game.world().room_of(who) else {
        let text = "You have apparently fallen off the mud!\r\n\
                    This is a serious bug *cringe*\r\n";
        return game.tell(who, text);
    };
    let falls = |name: &[u8]| {
        let start = b"A crack opens up in the mud and ";
        [start, name, b" falls through.\r\n"].concat()
    };
    let closed = RoomFlags::DEATH
        .with(RoomFlags::IMMORT_RM)
        .with(RoomFlags::GOD_RM);
    let items: Vec<_> = game.world().items_in(Place::Room(here)).collect();
    for id in items {
        let Some(item) = game.world().item(id) else {
            continue;
        };
        if !named.is_empty() && !is_named(named, item.name.as_bytes()) {
            continue;
        }
        let text = falls(item.short_description.as_bytes());
        let Some(to) = any_room(game, closed.with(RoomFlags::BRUJAH_RM)) else {
            return;
        };
        game.tell_room(here, &text, &[]);
        // There is room for it on any floor.
        if game.world_mut().put(id, Place::Room(to)).is_ok() {
            game.tell_room(to, &text, &[]);
        }
    }
    let people: Vec<_> = game.world().people(here).collect();
    for other in people {
        let world = game.world();
        let Some(is) = world.character(other) else {
            continue;
        };
        let is_meant = named.is_empty() && !is_player(is);
        if !is_meant && !is_named(named, real_names(world, other)) {
            continue;
        }
        let text = falls(is.about().short_description.as_bytes());
        let Some(to) = any_room(game, closed) else {
            return;
        };
        if let Ok(right) = right::<Scatter>(game.world(), who, other) {
            game.tell_room(here, &text, &[]);
            drops(game, right, to);
            game.tell_room(to, &text, &[]);
        }
    }
}

fn drops(game: &mut impl Scene, right: Right<Scatter>, to: RoomId) {
    // If the zone does not wake, they are where they were, which the log says.
    let _ = come_into(game, right.to(), to);
}

/// A room by chance that has none of these flags, and not the first one.
fn any_room(game: &mut impl Scene, closed: RoomFlags) -> Option<RoomId> {
    let highest = i32::try_from(game.world().highest_room()?.0).ok()?;
    let is_open = |world: &World, room| {
        world
            .room(room)
            .is_some_and(|room| room.flags.0 & closed.0 == 0)
    };
    if !game
        .world()
        .rooms()
        .any(|(id, room)| room.number() != RoomNumber(0) && is_open(game.world(), id))
    {
        return None;
    }
    loop {
        let number = game.random().number_range(0, highest);
        let found = find_room(game.world(), number).filter(|room| is_open(game.world(), *room));
        if let (Some(room), true) = (found, number != 0) {
            return Some(room);
        }
    }
}

/// A god says where they are at home: `do_home`.
pub fn home(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) {
        return;
    }
    let (typed, _) = first_that_counts(argument);
    let is_number = !typed.is_empty() && is_a_decimal(&typed);
    if typed == b"here" {
        let here = game
            .world()
            .room_of(who)
            .and_then(|id| game.world().room(id));
        if let Some(number) = here.map(|room| room.number()) {
            game.world_mut().is_at_home(who, number);
        }
    } else if is_number || typed.is_empty() && !argument.is_empty() {
        let number = number(&typed).unwrap_or(0);
        if find_room(game.world(), number).is_none() {
            return game.tell(who, "No room exists with that number.\n\r");
        }
        let number = RoomNumber(number.into());
        game.world_mut().is_at_home(who, number);
    }
    let home = game.world().home_of(who).unwrap_or(RoomNumber(0));
    game.tell(who, &format!("Home is: {}\n\r", home.0));
}

/// Digits with one dot at most: `is_number` in util_str.c.
fn is_a_decimal(typed: &[u8]) -> bool {
    let is_part = |byte: &u8| byte.is_ascii_digit() || *byte == b'.';
    typed.iter().all(is_part) && typed.iter().filter(|byte| **byte == b'.').count() < 2
}
