//! What only monsters can type, and what their programs have them type: `mobcmd.c`.
//!
//! A program has no other way to do something to the game than its [`World`](super::World), and these
//! are lines like all others: they are heard, counted, and refused to whoever may not use them.
//!
//! What a monster reads of its mistakes nobody sees. What a program gets wrong is in the log.

use crate::channels::log::{self, Entry, Gods, Subject, all_gods_read};
use crate::commands::{Whose, first_that_counts, halves, whole, whole_number};
use crate::fight::{self, Blow, Strikes};
use crate::find::{self, People, Things, Wanted, unseen};
use crate::following::Obeying;
use crate::hunt::{self, Tracked};
use crate::leaving::{self, Leaver};
use crate::movement::{self, come_into};
use crate::newcomers::{self, Making};
use crate::slot::Slot;
use crate::telling::{Act, Line, Phrase, Telling, To};
use crate::world::flags::{AffectFlags, RoomFlags};
use crate::world::live::{self, CharacterId, Feeling, ItemId, Kind, Place, RoomId, Settled};
use crate::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber};
use rules::position::Position;

use super::Value;

/// Which of these commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// `mpat`: do something in another room, and be back.
    At,
    /// `mpforce`: have somebody do something.
    Force,
    /// `mpgoto`
    GoTo,
    /// `mpjunk`: something that they have is gone.
    Junk,
    /// `mpkill`
    Kill,
    /// `mpload`: a new monster, or a new item for the monster itself.
    Load,
    /// `mppurge`: somebody or something is gone, or everybody and everything in the room.
    Purge,
    /// `mpsend`: somebody, the room or the rooms around read a text.
    Send,
    /// `mpset` ends a fight or writes something for another program to read.
    Set,
    /// `mptrack` and `mpotrack`: follow a trail to somebody or something.
    Track(Tracked),
    /// `mptransfer`: somebody is brought here.
    Transfer,
}

/// What these commands need of the rest of the game.
pub trait Scene: movement::Scene + Obeying + Strikes + Making + crate::decay::Fading {
    /// They do what this line says. If they die, it is one of their last words.
    fn goes_on(&mut self, who: CharacterId, death: Option<&Settled>, line: &[u8]);

    /// Leave this with them for programs in either language, just as `SetVar` does.
    fn writes_variable(
        &mut self,
        who: CharacterId,
        name: &[u8],
        value: Value<CharacterId, ItemId, RoomId>,
    );
}

/// The home of a monster that has none.
const HOME: RoomNumber = RoomNumber(20);

const NOBODY: &str = "$CRNo such creature or object around.\n\r";

/// Whoever types one of these does it, if they are a monster and nobody else's. `death` is theirs, if
/// it is being told.
pub fn does(
    game: &mut impl Scene,
    deed: Deed,
    who: CharacterId,
    death: Option<&Settled>,
    argument: &[u8],
) {
    if !may(game, who) {
        return;
    }
    match deed {
        Deed::At => at(game, who, death, argument),
        Deed::Force => force(game, who, argument),
        Deed::GoTo => go_to(game, who, argument),
        Deed::Junk => junk(game, who, argument),
        Deed::Kill => kill(game, who, argument),
        Deed::Load => load(game, who, argument),
        Deed::Purge => purge(game, who, death, argument),
        Deed::Send => send(game, who, argument),
        Deed::Set => set(game, who, argument),
        Deed::Track(tracked) => hunt::track(game, who, tracked, argument),
        Deed::Transfer => transfer(game, who, argument),
    }
}

/// Whether they are somebody for whom there are these commands. Whoever is not reads why: `mpcando`.
pub fn may(game: &mut impl Telling, who: CharacterId) -> bool {
    let refusal = refusal(game.world(), who);
    if let Some(refusal) = refusal {
        game.tell(who, refusal);
    }
    refusal.is_none()
}

fn refusal(world: &live::World, who: CharacterId) -> Option<&'static str> {
    let is = world.character(who)?;
    if is.kind() == Kind::Player {
        Some("Huh?!?\r\n")
    } else if world.is_charmed(who) {
        Some("Sorry, you're not in control of your faculties....\n\r")
    } else if is.is_player() {
        Some("Uh oh... you can't do that... you're not a monster!\n\r")
    } else {
        None
    }
}

/// A mistake, for whoever wrote the program: `mob_log`.
fn complain(game: &mut impl Scene, who: CharacterId, what: &str) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    let Kind::Monster(number) = is.kind() else {
        return;
    };
    let name = is.about().short_description.as_bytes();
    let place = format!(", VNum {number}): {what}");
    let mut text = [b"Mob (", name, place.as_bytes()].concat();
    text.truncate(1024 + 100 - 1); // MAX_INPUT_LENGTH + 100 with a final zero
    all_gods_read(game, &text);
}

fn is_short_for(word: &[u8], whole: &str) -> bool {
    let whole = whole.as_bytes().get(..word.len());
    !word.is_empty() && whole.is_some_and(|whole| whole.eq_ignore_ascii_case(word))
}

/// The number of a room, if that is what the word is, and not `2.sword`.
fn number_of_room(word: &[u8]) -> Option<RoomNumber> {
    let begins = word.first().is_some_and(u8::is_ascii_digit);
    let digits = word.split(|c| !c.is_ascii_digit()).next()?;
    let is_number = begins && !word.contains(&b'.');
    is_number.then(|| RoomNumber(whole_number(digits).unwrap_or(-1).into()))
}

fn is_only_for_lords(world: &live::World, room: RoomId) -> bool {
    let room = world.room(room);
    room.is_some_and(|room| room.flags.has(RoomFlags::GOD_RM))
}

fn at(game: &mut impl Scene, who: CharacterId, death: Option<&Settled>, argument: &[u8]) {
    let (place, line) = halves(argument);
    if place.is_empty() {
        let text = "$CRYou must supply a room number of a name.\n\r";
        return game.tell(who, Line::Colored(text.as_bytes()));
    }
    let world = game.world();
    let wanted = Wanted::read(place);
    let somebody = |among| find::person(game, who, wanted, among);
    let there = if let Some(number) = number_of_room(place) {
        world
            .find_room(number)
            .ok_or("$CRNo room exists with that number.\n\r")
    } else if let Some(one) = somebody(People::HereOrInTheWorld) {
        world.room_of(one).ok_or(NOBODY)
    } else if let Some(item) = find::item(game, who, wanted, Things::World) {
        match world.place(item) {
            Some(Place::Room(room)) => Ok(room),
            _ => Err("$CRThe object is not available.\n\r"),
        }
    } else {
        Err(NOBODY)
    };
    let there = there.and_then(|room| match is_only_for_lords(world, room) {
        true => {
            Err("$CRIf they wanted you nosing around it wouldn't be GOD_ROOM, now would it?\n\r")
        }
        false => Ok(room),
    });
    let there = match there {
        Ok(room) => room,
        Err(why) => return game.tell(who, Line::Colored(why.as_bytes())),
    };
    let before = world.room_of(who);
    if come_into(game, who, there).is_err() {
        return;
    }
    game.goes_on(who, death, line);
    // Whoever has gone on from there stays where they are.
    if let Some(before) = before
        && game.world().room_of(who) == Some(there)
    {
        // The room they came from takes them back.
        let _ = come_into(game, who, before);
    }
}

fn go_to(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let place = argument.trim_ascii_start();
    let world = game.world();
    let wanted = Wanted::read(place);
    let there: Result<RoomId, &[&str]> = if place.is_empty() {
        Err(&["$CRYou must supply a room number or a name or type goto home.\n\r"])
    } else if let Some(number) = number_of_room(place) {
        let room = world.find_room(number);
        room.ok_or(&["$CRNo room exists with that number.\n\r"])
    } else if is_short_for(place, "home") {
        let room = world.find_room(HOME);
        room.ok_or(&["$CRBetter create your home first bozo...\n\r"])
    } else if let Some(one) = find::person(game, who, wanted, People::World) {
        world.room_of(one).ok_or(&[])
    } else if let Some(item) = find::item(game, who, wanted, Things::World) {
        match world.place(item) {
            Some(Place::Room(room)) => Ok(room),
            _ => Err(&[
                "The object is not available.\n\r",
                "Try where #.object to nail its room number.\n\r",
            ]),
        }
    } else {
        Err(&["No such creature or object around.\n\r"])
    };
    let is_for_gods = |room| {
        let room = world.room(room);
        room.is_some_and(|room| room.flags.has(RoomFlags::IMMORT_RM))
    };
    let there = match there {
        Ok(room) if is_for_gods(room) => Err(&["Who do you think you are, an Immortal?\n\r"][..]),
        Ok(room) if is_only_for_lords(world, room) => {
            Err(&["Who do you think you are, a God?\n\r"][..])
        }
        there => there,
    };
    let there = match there {
        Ok(room) => room,
        Err(why) => {
            for line in why {
                game.tell(who, Line::Colored(line.as_bytes()));
            }
            return;
        }
    };
    let text = "$Cg$n$Cb steps into the shadows.";
    game.act(&Act::new(text, who), To::Room);
    // Whoever sits and fights nobody goes on sitting.
    if game.world().opponent(who).is_some() {
        fight::stop(game, who);
    }
    if come_into(game, who, there).is_err() {
        return;
    }
    let text = "$Cg$n$Cb slowly fades into existence.";
    game.act(&Act::new(text, who), To::Room);
    game.look(who);
}

fn transfer(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let name = argument.trim_ascii_start();
    if name.is_empty() {
        return game.tell(who, "Who do you wish to transfer?\n\r");
    }
    let Some(whom) = find::person(game, who, Wanted::read(name), People::World) else {
        return game.tell(who, "No-one by that name around.\n\r");
    };
    let text = "$Cg$n$CB disapears with a loud bang!";
    game.act(&Act::new(text, whom), To::Room);
    if let Some(here) = game.world().room_of(who)
        && come_into(game, whom, here).is_err()
    {
        return;
    }
    let text = "$Cg$n$CB arrives with a blinding flash of green light.";
    game.act(&Act::new(text, whom), To::Room);
    let text = "$Cg$n$CB has transferred you!";
    game.act(&Act::new(text, who).towards(whom), To::Other);
    game.look(whom);
    game.tell(who, "Ok.\n\r");
}

fn force(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (name, line) = halves(argument);
    if name.is_empty() || line.is_empty() {
        return game.tell(who, "Who do you wish to force to do what?\n\r");
    }
    if line.starts_with(b"!") {
        return game.tell(who, "You can't force someone to do that!\n\r");
    }
    let is_told = |game: &mut _, whom| {
        let text = Phrase::from("$n has forced you to '")
            .words(line)
            .then("'.");
        Telling::act(game, &Act::new(text, who).towards(whom), To::Other);
    };
    let trust = |world: &live::World, whom| world.player_of(whom).map_or(0, |is| is.rank.trust);
    if name.eq_ignore_ascii_case(b"all") {
        for whom in game.playing() {
            let world = game.world();
            let is_here = world.room_of(whom) == world.room_of(who);
            // A god in the shape of a monster is taken for one of us.
            let own = world.character(whom).and_then(|is| is.player());
            if whom != who && is_here && own.is_none_or(|own| own.rank.trust == 0) {
                is_told(game, whom);
                game.does(whom, line, Whose::HANDED_ON);
            }
        }
        return game.tell(who, "Ok.\n\r");
    }
    let Some(whom) = find::person(game, who, Wanted::read(name), People::HereOrInTheWorld) else {
        return game.tell(who, "No-one by that name here..\n\r");
    };
    if trust(game.world(), whom) != 0 {
        return game.tell(who, "Oh no you don't!!\n\r");
    }
    is_told(game, whom);
    game.tell(who, "Ok.\n\r");
    game.does(whom, line, Whose::HANDED_ON);
}

/// `key` is one that they have on or else carry, `all.key` every one of these, and `all` is all that
/// they have.
fn junk(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    if word.is_empty() {
        return complain(game, who, "mjunk called with no argument");
    }
    let of_all = word.strip_prefix(b"all.");
    if of_all.is_none() && word != b"all" {
        let find = |among| find::item(game, who, Wanted::read(&word), among);
        if let Some(item) = find(Things::Worn).or_else(|| find(Things::Carried)) {
            game.world_mut().remove_item(item);
        }
        return;
    }
    let world = game.world();
    let is_meant = |item: &ItemId| {
        let names = world.item(*item).map(|item| item.name.as_bytes());
        of_all.is_none_or(|name| names.is_some_and(|names| find::is_named(name, names)))
    };
    let worn = Slot::ALL.iter().map(|slot| Place::Worn(who, *slot));
    let places = worn.chain([Place::Carried(who)]);
    let things = places.flat_map(|place| world.items_in(place));
    let all: Vec<ItemId> = things.filter(is_meant).collect();
    for item in all {
        game.world_mut().remove_item(item);
    }
}

fn kill(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    if word.is_empty() {
        return complain(game, who, "mkill called with no argument");
    }
    let Some(whom) = find::person(game, who, Wanted::read(&word), People::Here) else {
        return complain(game, who, "mkill: victim no in room");
    };
    if whom == who {
        return complain(game, who, "mkill: victim is self");
    }
    let is = game.world().character(who);
    if is.is_some_and(|is| is.life().position().known() == Some(Position::Fighting)) {
        return complain(game, who, "mkill: already fighting");
    }
    // Nothing follows it here for whoever is gone.
    let _ = game.strikes(who, whom, Blow::Plain);
}

fn load(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (what, rest) = first_that_counts(argument);
    let (number, _) = first_that_counts(rest);
    let digits = number.split(|c| !c.is_ascii_digit()).next();
    let is_number = !number.is_empty() && number.iter().all(|c| c.is_ascii_digit() || *c == b'.');
    let number = digits.filter(|_| is_number).and_then(whole_number);
    let Some(number) = number.filter(|_| !what.is_empty()) else {
        return complain(game, who, "mpload: bad syntax");
    };
    if is_short_for(&what, "mobile") {
        let Ok(one) = newcomers::monster(MonsterNumber(number), &mut game.parts()) else {
            return complain(game, who, "mmload: bad mob vnum");
        };
        if let Some(room) = game.world().room_of(who) {
            // It stays nowhere if nobody can come here.
            let _ = come_into(game, one, room);
        }
    } else if is_short_for(&what, "object") {
        let number = ItemNumber(number);
        let Some(count) = game.world().item_count(number) else {
            return complain(game, who, "mpload: bad object vnum");
        };
        // One that no zone brings has a limit of -1.
        if count.all() >= count.limit {
            return complain(game, who, "mpload: tried to create a restricted object!");
        }
        // Only somebody who is gone already gets nothing.
        let _ = newcomers::item(number, Place::Carried(who), &mut game.parts());
    } else {
        complain(game, who, "mload: bad type");
    }
}

fn purge(game: &mut impl Scene, who: CharacterId, death: Option<&Settled>, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    let world = game.world();
    if word.is_empty() {
        let Some(room) = world.room_of(who) else {
            return;
        };
        let is_other = |one: &CharacterId| {
            *one != who && world.character(*one).is_some_and(|is| !is.is_player())
        };
        let people: Vec<CharacterId> = world.people(room).filter(is_other).collect();
        for one in people {
            goes(game, one, None);
        }
        let things: Vec<ItemId> = game.world().items_in(Place::Room(room)).collect();
        for item in things {
            game.world_mut().remove_item(item);
        }
        return;
    }
    let wanted = Wanted::read(&word);
    if let Some(one) = find::person(game, who, wanted, People::Here) {
        if world.character(one).is_some_and(|is| is.is_player()) {
            return complain(game, who, "mpurge: purging a PC");
        }
        goes(game, one, death.filter(|_| one == who));
    } else if let Some(item) = find::item(game, who, wanted, Things::Anywhere) {
        // get_obj_vis searches the whole world, including the item for sale.
        if !game.removed_from_sale(item) {
            game.world_mut().remove_item(item);
        }
    } else {
        complain(game, who, "mpurge: bad argument");
    }
}

/// A monster leaves the game with all that it has: `purge_char`. One that dies does so only by itself:
/// somebody else who is dead has a corpse.
fn goes(game: &mut impl Scene, one: CharacterId, death: Option<&Settled>) {
    // Whoever may not go stays, and the program is not told.
    let _ = leaving::leaves(game, death.map_or(Leaver::Monster(one), Leaver::Dying));
}

/// The codes in the text are read, as in what the game itself says.
fn send(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if argument.is_empty() {
        return all_gods_read(game, "MPSEND with no arguments");
    }
    let (way, rest) = first_that_counts(argument);
    let text = rest.trim_ascii_start();
    if is_short_for(&way, "here") {
        let act = Act::new(Phrase::of_a_program(text), who).hidden();
        return game.act(&act, To::Room);
    }
    if is_short_for(&way, "around") {
        return send_around(game, who, text);
    }
    if rest.is_empty() {
        return all_gods_read(game, "mpsend called with too few arguments");
    }
    let (name, rest) = first_that_counts(rest);
    if rest.is_empty() {
        return all_gods_read(game, "mpsend called with too few arguments");
    }
    let world = game.world();
    let room = world.room_of(who);
    let whom = room.and_then(|room| unseen::person_in(world, room, Wanted::read(&name)));
    let Some(whom) = whom else {
        return all_gods_read(game, "mprog: not a valid target");
    };
    let text = Phrase::of_a_program(rest.trim_ascii_start());
    let act = Act::new(text, who).towards(whom).hidden();
    if is_short_for(&way, "char") {
        game.act(&act, To::Other);
    } else if is_short_for(&way, "room") {
        game.act(&act, To::Room);
    }
}

fn send_around(game: &mut impl Scene, who: CharacterId, text: &[u8]) {
    let world = game.world();
    let Some(room) = world.room_of(who).and_then(|room| world.room(room)) else {
        return;
    };
    let exits = Direction::ALL
        .iter()
        .map(|direction| &room.exits[*direction]);
    let rooms = exits.flatten().filter_map(|exit| world.find_room(exit.to));
    let reads = |one: &CharacterId| {
        let Some(is) = world.character(*one) else {
            return false;
        };
        let affected = world.flags_of(*one).unwrap_or_default().affected;
        is.is_player() && !affected.has(AffectFlags::SILENCE) && world.is_awake(*one)
    };
    let all: Vec<CharacterId> = rooms
        .flat_map(|room| world.people(room))
        .filter(reads)
        .collect();
    for one in all {
        game.tell(one, Line::Colored(text));
    }
}

/// Only the first sign in `state` means to add or subtract. The operand and the quest
/// number both keep a sign of their own and stop at the first non-digit.
fn state(value: &[u8]) -> live::Note {
    use super::text::small_number;
    use live::Note::*;
    match value {
        [b'+', by @ ..] => Add(small_number(by)),
        [b'-', by @ ..] => Subtract(small_number(by)),
        [b'*', by @ ..] => Multiply(small_number(by)),
        [b'/', by @ ..] => Divide(small_number(by)),
        _ => State(small_number(value)),
    }
}

/// These two mistakes go to the log of programs, under the monster's short description.
fn set_problem(game: &mut impl Scene, who: CharacterId, what: &[u8]) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    let mut text = [is.about().short_description.as_bytes(), b" ", what].concat();
    text.truncate(1023);
    log::logs(game, Entry::new(Subject::Programs, Gods::All, &text));
}

fn set(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if argument.iter().all(|byte| *byte == b' ') {
        return set_problem(game, who, b"had no argument in mpset");
    }
    let (what, rest) = first_that_counts(argument);
    let (name, value) = first_that_counts(rest);
    let Some(whom) = find::person(game, who, Wanted::read(&name), People::HereOrInTheWorld) else {
        let what = [b"couldn't find ".as_slice(), &name, b" in mpset"].concat();
        return set_problem(game, who, &what);
    };
    let value = whole(value);
    match &what[..] {
        b"fighting" => {}
        b"state" => return game.world_mut().writes_number(whom, state(value)),
        b"qnum" => {
            let note = live::Note::Quest(super::text::small_number(value));
            return game.world_mut().writes_number(whom, note);
        }
        b"var" => return variable(game, who, whom, value),
        _ => return,
    }
    let enemy = game.world().opponent(whom);
    game.world_mut().nobody_feels(Feeling::Hate, whom);
    if let Some(enemy) = enemy {
        fight::stop(game, enemy);
        game.world_mut().nobody_feels(Feeling::Hate, enemy);
        fight::stop(game, whom);
    }
}

/// Only the first space behind a variable name goes away. A second one belongs
/// to the text, even if a number follows it. A doubled percent sign gives one.
fn variable(game: &mut impl Scene, who: CharacterId, whom: CharacterId, words: &[u8]) {
    let (name, rest) = first_that_counts(words);
    let Some(name) = name.strip_prefix(b"~") else {
        return all_gods_read(game, "Illegal name format in mpset: no ~ at variable name");
    };
    let value = match rest.get(1..).unwrap_or_default() {
        [b'%', rest @ ..] if rest.starts_with(b"%") => Value::text(rest),
        [b'%', expr @ ..] if !expr.is_empty() => {
            Value::Number(crate::asking::evaluated(game, who, expr) as i64)
        }
        digits if super::is_number(digits) => {
            Value::Number(super::text::number(digits).unwrap_or(0))
        }
        text => Value::text(text),
    };
    game.writes_variable(whom, name, value);
}
