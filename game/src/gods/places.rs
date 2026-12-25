//! Where somebody is, by the will of a god: `goto`, `at` and `transfer`, all of them in act.wizard.c.

use super::whom::{Above, Deed, Right, Transfer, TransferAll, right, trust};
use crate::commands::{halves, number, without_space};
use crate::fight;
use crate::find::{self, People, Things, Wanted};
use crate::following::Obeying;
use crate::movement::{self, come_into};
use crate::telling::{Act, Line, Phrase, Telling, To};
use crate::world::flags::{PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, ItemId, Place, Poof, RoomId, World};
use crate::world::number::RoomNumber;
use crate::world::trust::{CREATOR, LORD};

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
    is_seen(game, who, Poof::Departure);
    if game.world().opponent(who).is_some() {
        fight::stop(game, who);
    }
    if come_into(game, who, to).is_err() {
        return;
    }
    is_seen(game, who, Poof::Arrival);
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

/// Those in the room read that a god comes or goes. Of one who is unseen and in `stealth`, only those
/// read it who see them.
fn is_seen(game: &mut impl Scene, who: CharacterId, which: Poof) {
    let world = game.world();
    let below = i32::from(world.unseen_below(who));
    let is_secret = world.has_chosen(who, PlayerFlags::STEALTH) && below != 0;
    let text = match (world.poof(who, which), which) {
        (Some(own), _) => Phrase::from(&own),
        (None, Poof::Departure) if is_secret => "$n steps into the shadows.".into(),
        (None, Poof::Departure) => "$Cg$n$Cb steps into the shadows.".into(),
        (None, Poof::Arrival) => "$Cg$n$Cb slowly fades into existence.".into(),
    };
    let act = Act::new(text, who);
    if !is_secret {
        return game.act(&act, To::Room);
    }
    let Some(room) = world.room_of(who) else {
        return;
    };
    let sees = |other: &CharacterId| *other != who && trust(world, *other) >= below;
    let others: Vec<_> = world.people(room).filter(sees).collect();
    for other in others {
        game.act(&act.clone().towards(other), To::Other);
    }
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
