//! Whom and what a name means, in the C++ server (`drive/find.c`) and in `game::find`.

use std::path::Path;

use game::find::{self, Among, Asked, Found, People, Things, Wanted, unseen};
use game::world::live;
use game::world::text::Text;
use serde_json::Value;

use crate::commands::{hex, unhex};
use crate::drive::Program;
use crate::land::{Land, Ours, request};
use crate::places::Place;

/// One function of find.c.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Search {
    // ---- Those with somebody who looks ----
    /// `get_char_room_vis`
    Here(usize),
    /// `get_char_vis_world`
    World(usize),
    /// `get_char_vis`
    HereOrInTheWorld(usize),
    /// `get_obj_in_list_vis`
    In(usize, Place),
    /// `get_obj_vis_accessible`
    AtHand(usize),
    /// `get_obj_in_equip_vis`
    Worn(usize),
    /// `get_obj_vis_world`
    AnyItem(usize),
    /// `get_obj_vis`
    Anywhere(usize),
    /// `generic_find`
    Either(usize, Bits),
    // ---- Those without ----
    /// `get_char_room`
    PersonIn(usize),
    /// `get_char`
    Person,
    /// `find_player_in_world`
    Player,
    /// `get_obj_in_list`
    ItemIn(Place),
    /// `get_obj`
    Item,
}

/// Where `generic_find` looks: `FIND_*` of find.h, those that anybody asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bits {
    /// `look at`
    PeopleWornAndAtHand,
    /// `look in`, `examine`
    WornAndAtHand,
    /// `open`, `lock`
    AtHand,
    /// `put`
    Carried,
    /// Some commands of gods.
    PeopleAnywhere,
}

impl Bits {
    pub const ALL: [Bits; 5] = [
        Bits::PeopleWornAndAtHand,
        Bits::WornAndAtHand,
        Bits::AtHand,
        Bits::Carried,
        Bits::PeopleAnywhere,
    ];

    fn number(self) -> i64 {
        const CHAR_ROOM: i64 = 1;
        const CHAR_WORLD: i64 = 2;
        const INV: i64 = 4;
        const ROOM: i64 = 8;
        const EQUIP: i64 = 32;
        match self {
            Bits::PeopleWornAndAtHand => CHAR_ROOM | EQUIP | INV | ROOM,
            Bits::WornAndAtHand => EQUIP | INV | ROOM,
            Bits::AtHand => INV | ROOM,
            Bits::Carried => INV,
            Bits::PeopleAnywhere => CHAR_WORLD,
        }
    }

    fn ours(self) -> Among {
        let nowhere = Among::default();
        let (worn, things) = (true, Some(Things::AtHand));
        match self {
            Bits::PeopleWornAndAtHand => Among {
                people: Some(People::Here),
                worn,
                things,
            },
            Bits::WornAndAtHand => Among {
                worn,
                things,
                ..nowhere
            },
            Bits::AtHand => Among { things, ..nowhere },
            Bits::Carried => Among {
                things: Some(Things::Carried),
                ..nowhere
            },
            Bits::PeopleAnywhere => Among {
                people: Some(People::HereOrInTheWorld),
                ..nowhere
            },
        }
    }
}

/// Who or what was found: the number in the land.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    Person(usize),
    Item(usize),
    /// `generic_find` says where it is, too: with the finder, or in their room.
    Carried(usize),
    OnTheFloor(usize),
    Worn(usize),
}

/// The driver, with a land laid out.
pub struct Server(Program);

impl Server {
    pub fn new(program: &Path) -> Server {
        Server(Program::new(program))
    }

    pub fn lay_out(&mut self, land: &Land) {
        self.0.tell_all(&land.requests());
    }

    fn ask(&mut self, request: &str) -> Value {
        let answer = self.0.ask(request);
        serde_json::from_str(&answer).unwrap_or_else(|_| panic!("{request}: {answer}"))
    }

    pub fn find(&mut self, search: Search, word: &[u8]) -> Answer {
        let word = hex(word);
        let place = |place| request(place).expect("somewhere");
        let (request, people) = match search {
            Search::Here(by) => (format!("get_char_room_vis {by} {word}"), true),
            Search::World(by) => (format!("get_char_vis_world {by} {word}"), true),
            Search::HereOrInTheWorld(by) => (format!("get_char_vis {by} {word}"), true),
            Search::In(by, at) => (
                format!("get_obj_in_list_vis {by} {word} {}", place(at)),
                false,
            ),
            Search::AtHand(by) => (format!("get_obj_vis_accessible {by} {word}"), false),
            Search::Worn(by) => (format!("get_obj_in_equip_vis {by} {word}"), false),
            Search::AnyItem(by) => (format!("get_obj_vis_world {by} {word}"), false),
            Search::Anywhere(by) => (format!("get_obj_vis {by} {word}"), false),
            Search::Either(by, bits) => return self.either(by, &word, bits),
            Search::PersonIn(room) => (format!("get_char_room {word} {room}"), true),
            Search::Person => (format!("get_char {word}"), true),
            Search::Player => (format!("find_player_in_world {word}"), true),
            Search::ItemIn(at) => (format!("get_obj_in_list {word} {}", place(at)), false),
            Search::Item => (format!("get_obj {word}"), false),
        };
        match (number(&self.ask(&request)), people) {
            (None, _) => Answer::Nothing,
            (Some(who), true) => Answer::Person(who),
            (Some(item), false) => Answer::Item(item),
        }
    }

    fn either(&mut self, by: usize, word: &str, bits: Bits) -> Answer {
        const FIND_OBJ_INV: i64 = 4;
        const FIND_OBJ_ROOM: i64 = 8;
        const FIND_OBJ_EQUIP: i64 = 32;
        let answer = self.ask(&format!("generic_find {by} {word} {}", bits.number()));
        let (person, item) = (number(&answer[1]), number(&answer[2]));
        match (answer[0].as_i64().unwrap(), person, item) {
            (0, None, None) => Answer::Nothing,
            (1 | 2, Some(who), None) => Answer::Person(who),
            (FIND_OBJ_INV, None, Some(item)) => Answer::Carried(item),
            (FIND_OBJ_ROOM, None, Some(item)) => Answer::OnTheFloor(item),
            (FIND_OBJ_EQUIP, None, Some(item)) => Answer::Worn(item),
            _ => panic!("generic_find: {answer}"),
        }
    }

    /// `which_number_mobile`
    pub fn number_of(&mut self, who: usize) -> i64 {
        let answer = self.ask(&format!("which_number_mobile {who}"));
        answer.as_i64().unwrap()
    }

    /// `isname`
    pub fn is_named(&mut self, name: &[u8], names: &[u8]) -> bool {
        self.ask(&format!("named {} {}", hex(name), hex(names))) == 1
    }

    /// `fname`
    pub fn first_letters(&mut self, names: &[u8]) -> Text {
        text(&self.ask(&format!("first {}", hex(names))))
    }

    /// `get_number`, and what it leaves of the word.
    pub fn number(&mut self, word: &[u8]) -> (i64, Text) {
        let answer = self.ask(&format!("number {}", hex(word)));
        (answer[0].as_i64().unwrap(), text(&answer[1]))
    }

    /// `all`, `getall` and `getabunch`, as the commands ask them.
    pub fn asked(&mut self, word: &[u8]) -> (String, Text) {
        let answer = self.ask(&format!("asked {}", hex(word)));
        let how = match &answer[0] {
            Value::String(how) => how.clone(),
            count => count.to_string(),
        };
        (how, text(&answer[1]))
    }
}

fn text(value: &Value) -> Text {
    unhex(value.as_str().unwrap()).into()
}

fn number(value: &Value) -> Option<usize> {
    match value.as_i64().unwrap() {
        -1 => None,
        number => Some(usize::try_from(number).expect("one of the land")),
    }
}

/// The same as [`Server::asked`].
pub fn asked(word: &[u8]) -> (String, Text) {
    match Asked::read(word) {
        Asked::Everything => ("all".to_string(), Text::default()),
        Asked::Every(wanted) => ("every".to_string(), wanted.typed().into()),
        Asked::Some(count, wanted) => (count.to_string(), wanted.typed().into()),
        Asked::One(wanted) => ("one".to_string(), wanted.typed().into()),
    }
}

/// The same as [`Server::find`].
pub fn found(ours: &Ours, search: Search, word: &[u8]) -> Answer {
    let wanted = Wanted::read(word);
    let by = |who: usize| ours.characters[who];
    let place = |place| ours.place(place).expect("somewhere");
    let person = |who, among| {
        let found = find::person(ours, by(who), wanted, among);
        found.map(|who| Answer::Person(ours.number(who)))
    };
    let item = |who, among| {
        let found = find::item(ours, by(who), wanted, among);
        found.map(|item| Answer::Item(ours.item_number(item)))
    };
    let answer = match search {
        Search::Here(who) => person(who, People::Here),
        Search::World(who) => person(who, People::World),
        Search::HereOrInTheWorld(who) => person(who, People::HereOrInTheWorld),
        Search::In(who, Place::Carried(whose)) if who == whose => item(who, Things::Carried),
        Search::In(who, Place::Room(room)) if ours.land.characters[who].room == Some(room) => {
            item(who, Things::OnTheFloor)
        }
        Search::In(who, at) => item(who, Things::In(place(at))),
        Search::AtHand(who) => item(who, Things::AtHand),
        Search::Worn(who) => item(who, Things::Worn),
        Search::AnyItem(who) => item(who, Things::World),
        Search::Anywhere(who) => item(who, Things::Anywhere),
        Search::Either(who, bits) => {
            let found = find::person_or_item(ours, by(who), word, bits.ours());
            found.map(|found| match found {
                Found::Person(who) => Answer::Person(ours.number(who)),
                Found::Item(item) => {
                    let is = ours.item_number(item);
                    match ours.world.place(item) {
                        Some(live::Place::Carried(whose)) if whose == by(who) => {
                            Answer::Carried(is)
                        }
                        Some(live::Place::Worn(whose, _)) if whose == by(who) => Answer::Worn(is),
                        Some(live::Place::Room(room))
                            if ours.world.room_of(by(who)) == Some(room) =>
                        {
                            Answer::OnTheFloor(is)
                        }
                        place => panic!("found {place:?}"),
                    }
                }
            })
        }
        Search::PersonIn(room) => unseen::person_in(ours, ours.rooms[room], wanted)
            .map(|who| Answer::Person(ours.number(who))),
        Search::Person => {
            unseen::person(&ours.world, wanted).map(|who| Answer::Person(ours.number(who)))
        }
        Search::Player => unseen::player(ours, word).map(|who| Answer::Person(ours.number(who))),
        Search::ItemIn(at) => unseen::item_in(&ours.world, place(at), wanted)
            .map(|item| Answer::Item(ours.item_number(item))),
        Search::Item => {
            unseen::item(&ours.world, wanted).map(|item| Answer::Item(ours.item_number(item)))
        }
    };
    answer.unwrap_or(Answer::Nothing)
}

/// The same as [`Server::number_of`].
pub fn number_of(ours: &Ours, who: usize) -> i64 {
    unseen::number_of(ours, ours.characters[who]).map_or(0, i64::from)
}
