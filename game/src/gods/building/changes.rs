//! What the builders can change, including the text to which each new line belongs.

use super::edit::{Change, Passage, read};
use super::Site;
use crate::commands::{Group, has};
use crate::session::rooms::{Gone, Replaced, RoomText};
use crate::telling::{Attention, Stage, Telling};
use crate::world::code::Sector;
use crate::world::flags::RoomFlags;
use crate::world::live::room_text::Field;
use crate::world::live::{CharacterId, RoomId, World};
use crate::world::number::{Direction, RoomNumber};
use crate::world::template::{Exit, Extra, River, Room, RoomTraits};
use crate::world::text::Text;

impl Site {
    /// Keep a room already there, with everything and everybody in it.
    pub(in crate::gods) fn create(self, world: &mut World) -> RoomId {
        if let Some(id) = world.find_room(self.number) {
            return id;
        }
        world
            .makes_a_room(self.number)
            .unwrap_or_else(|there| there.0)
    }
}

pub trait Editing: Stage {
    fn writes_in_room(&mut self, who: CharacterId, on: RoomText);
    fn stops_writing_in(&mut self, what: &Replaced);
}

/// A room read back from a builder's file keeps its identity but all its
/// old texts end, including descriptions of exits and things in it.
pub(super) fn replace(game: &mut impl Editing, room: Room) {
    if let Some(id) = game.world().find_room(room.number()) {
        game.stops_writing_in(&Replaced {
            room: id,
            what: Gone::Room,
        });
    }
    game.world_mut().loads_room(room);
}

/// `purge room` has moved everybody and everything out.
pub(in crate::gods) fn remove(game: &mut impl Editing, room: RoomId) {
    let removed = game.world_mut().remove_room(room);
    debug_assert!(removed.is_ok(), "nobody and nothing is there any more");
    if removed.is_ok() {
        game.stops_writing_in(&Replaced {
            room,
            what: Gone::Room,
        });
    }
}

/// `do_edit`. Only the terrain is set in every room of a range. A valid
/// request for another field makes missing rooms and edits this one.
pub fn edit(game: &mut impl Editing, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if game.attention(who) == Attention::Away || !has(world, who, Group::Redit) {
        return;
    }
    let Some(here) = world.room_of(who) else {
        return;
    };
    let Some(room) = world.room(here) else { return };
    let request = match read(world, room, argument) {
        Ok(request) => request,
        Err(why) => return game.tell(who, why),
    };
    for site in request.sites.each() {
        let id = site.create(game.world_mut());
        if let Change::Terrain(sector, flags) = &request.change {
            let Some(room) = game.world_mut().room_mut(id) else {
                continue;
            };
            set_flags(room, *flags);
            room.sector = (*sector).into();
            if *sector == Sector::WaterNoSwim {
                room.river = Some(River {
                    speed: 0,
                    direction: 0,
                });
            }
        }
    }
    let Some(room) = game.world_mut().room_mut(here) else {
        return;
    };
    match request.change {
        Change::Terrain(Sector::WaterNoSwim, _) => {
            game.tell(who, "You need to do speed and flow for this river.\n\r");
            game.tell(who, "(Set to 0 by default)\n\r");
        }
        Change::Terrain(..) => {}
        Change::River(river) => room.river = Some(river),
        // An existing timer still fires once with these settings, even if
        // all four are zero. Only the file omits a cleared teleport.
        Change::Teleport(tele) => room.teleport = Some(tele),
        Change::Tunnel(limit) => {
            room.most_monsters = Some(limit);
            room.flags = room.flags.with(RoomFlags::TUNNEL);
        }
        Change::Text(field, text) => writes(game, who, here, field, text),
        Change::Exit(way, passage) => changes_exit(game, who, here, way, passage),
    }
}

/// Programs too can assign the flags of a tunnel before a builder
/// gives it a count. An existing count lasts as long as that room.
pub fn flags_of_room(world: &mut World, room: RoomId, flags: RoomFlags) {
    if let Some(here) = world.room_mut(room) {
        set_flags(here, flags);
    }
}

fn set_flags(room: &mut RoomTraits, flags: RoomFlags) {
    if flags.has(RoomFlags::TUNNEL) {
        room.most_monsters.get_or_insert(0);
    }
    room.flags = flags;
}

/// A program sets just the destination. Both texts stay.
pub fn leads_to(world: &mut World, room: RoomId, way: Direction, to: RoomNumber) {
    if let Some(exit) = world
        .room_mut(room)
        .and_then(|here| here.exits[way].as_mut())
    {
        exit.to = to;
    }
}

/// SetName changes just the name. End any editor of that name.
pub fn name_room(game: &mut impl Editing, room: RoomId, name: &[u8]) {
    let Some(here) = game.world_mut().room_mut(room) else {
        return;
    };
    here.name = Text::from(name);
    game.stops_writing_in(&Replaced {
        room,
        what: Gone::Field(Field::Name),
    });
}

/// Replace the whole exit. A description or keyword being written for the old
/// one has no place on its successor, even if it goes the same way.
pub fn replace_exit(game: &mut impl Editing, room: RoomId, way: Direction, exit: Option<Exit>) {
    let Some(here) = game.world_mut().room_mut(room) else {
        return;
    };
    here.exits[way] = exit;
    game.stops_writing_in(&Replaced {
        room,
        what: Gone::Exit(way),
    });
}

fn changes_exit(
    game: &mut impl Editing,
    who: CharacterId,
    here: RoomId,
    way: Direction,
    passage: Option<Passage>,
) {
    let Some(room) = game.world_mut().room_mut(here) else {
        return;
    };
    let slot = &mut room.exits[way];
    let told = if slot.is_some() {
        "Modifying exit.\n\r"
    } else {
        "New exit.\n\r"
    };
    let Some(Passage { to, flags, key }) = passage else {
        game.tell(who, told);
        game.tell(who, "Deleting exit.\n\r");
        replace_exit(game, here, way, None);
        return;
    };
    if let Some(exit) = slot {
        exit.to = to;
        exit.flags = flags;
        exit.key = key;
    } else {
        let exit = Exit {
            description: Default::default(),
            keyword: Default::default(),
            to,
            flags,
            key,
        };
        replace_exit(game, here, way, Some(exit));
    }
    game.tell(who, told);
    if flags.0 > 0 {
        game.tell(who, "Enter keywords.  Use only 1 line.\n\r");
        game.tell(who, "Terminate with an @ on the same line.\n\r");
        writes(game, who, here, Field::Keyword(way), b"");
    }
}

fn writes(game: &mut impl Editing, who: CharacterId, room: RoomId, field: Field, text: &[u8]) {
    let on = RoomText {
        by: who,
        room,
        field,
        written: !text.is_empty(),
    };
    let answer = match &on.field {
        Field::Extra(keywords) => {
            let Some(here) = game.world_mut().room_mut(room) else {
                return;
            };
            if on.field.text(here).is_some() {
                Some("Modifying description.\n\r")
            } else {
                here.extras.insert(
                    0,
                    Extra {
                        keywords: keywords.clone(),
                        description: Text::default(),
                    },
                );
                Some("New field.\n\r")
            }
        }
        Field::Way(_) => {
            game.tell(who, "Enter text, terminate with '@' on a blank line\n\r");
            None
        }
        _ => None,
    };
    let most = on.most();
    if text.len() > most {
        game.tell(who, "String too long - truncated.\n\r");
    }
    if text.is_empty() && answer.is_none() {
        game.tell(who, "Enter string. terminate with '@'.\n\r");
    }
    game.stops_writing_in(&Replaced {
        room,
        what: Gone::Field(on.field.clone()),
    });
    if !on.put(game.world_mut(), who, &text[..text.len().min(most)]) {
        return;
    }
    if text.is_empty() {
        game.writes_in_room(who, on);
        if let Some(text) = answer {
            game.tell(who, text);
        }
    } else {
        game.tell(who, "Ok.\n\r");
    }
}

#[cfg(kani)]
mod proofs {
    use super::{Direction, Field, Gone};

    #[kani::proof]
    #[kani::should_panic]
    fn letting_the_description_go_on_is_noticed() {
        let way = Direction::North;
        let required = Gone::Exit(way);
        let wrong = Gone::Field(Field::Keyword(way));
        let lost = Field::Way(way);
        kani::cover!(required.includes(&lost), "the exit went");
        assert_eq!(required.includes(&lost), wrong.includes(&lost));
    }

    #[kani::proof]
    fn a_door_has_two_texts_and_no_others() {
        let first = Direction::from_number(kani::any());
        let next = Direction::from_number(kani::any());
        let (Some(a), Some(b)) = (first, next) else {
            return;
        };
        let gone = Gone::Exit(a);
        assert_eq!(gone.includes(&Field::Way(b)), a == b);
        assert_eq!(gone.includes(&Field::Keyword(b)), a == b);
        assert!(!gone.includes(&Field::Description));
        let key = Gone::Field(Field::Keyword(a));
        assert_eq!(key.includes(&Field::Keyword(b)), a == b);
        assert!(!key.includes(&Field::Way(b)));
        assert!(!key.includes(&Field::Name));
        assert!(Gone::Room.includes(&Field::Keyword(a)));
        kani::cover!(a == b, "the same door");
        kani::cover!(a != b, "different doors");
    }
}
