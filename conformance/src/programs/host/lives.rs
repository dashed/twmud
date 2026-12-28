//! The same handles and last words as the game, behind the calls of the programs.
//!
//! The trace names each person or item once. Keep the handle even when they go.
//! This world answers only whether they are there and who has died. The trace
//! comparison still checks all their other properties and what the programs do.

use std::collections::BTreeMap;

use game::moment::{Acting, Deaths, Holds, Moment};
use game::sight::View;
use game::world::live::{CharacterId, ItemId, Place, RoomId, Settled, Things, World};
use game::world::number::{ItemNumber, RoomNumber};

use super::{Id, What, Who};
use crate::places::{Lowest, MONSTER, blank, definitions};
use crate::world::NOW;

pub(super) enum LastWords {
    Standing,
    Killed,
}

pub(super) struct Lives {
    world: World,
    last_words: LastWords,
    room: RoomId,
    people: BTreeMap<Who, CharacterId>,
    items: BTreeMap<What, ItemId>,
    deaths: BTreeMap<Who, Settled>,
    // A replay of an unfinished program may end its last words without going on to a burial.
    told: Option<Who>,
}

impl View for Lives {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Lives {
    pub(super) fn new(last_words: LastWords) -> Lives {
        let world = World::new(definitions().clone());
        let room = world.find_room(RoomNumber(1)).expect("a room");
        Lives {
            world,
            last_words,
            room,
            people: BTreeMap::new(),
            items: BTreeMap::new(),
            deaths: BTreeMap::new(),
            told: None,
        }
    }

    pub(super) fn meet(&mut self, id: Id) {
        match id {
            Id::Character(n) => {
                let body = self.world.new_monster(MONSTER, NOW, &mut Lowest).unwrap();
                let _ = self.world.enter(body, self.room).unwrap();
                assert!(self.people.insert(Who(n), body).is_none());
            }
            Id::Item(n) => {
                let place = Place::Room(self.room);
                let item = self.world.add_item(blank(ItemNumber::NONE), place).unwrap();
                assert!(self.items.insert(What(n), item).is_none());
            }
            Id::Room(_) | Id::World => {}
        }
    }

    pub(super) fn there(&self, who: Who) -> bool {
        self.people.get(&who).is_some_and(|id| self.holds(*id))
    }

    pub(super) fn kept(&self, what: What) -> bool {
        self.items.get(&what).is_some_and(|id| self.holds(*id))
    }

    pub(super) fn dead(&self, who: Who) -> bool {
        self.people.get(&who).is_some_and(|id| self.is_dead(*id))
    }

    pub(super) fn dies(&mut self, who: Who) {
        if matches!(self.last_words, LastWords::Standing) {
            return;
        }
        let body = self.people[&who];
        let death = self.world.kill(body).expect("they lived").unrewarded();
        let mut now = Moment::begins();
        assert_eq!(self.who_died(&death), body);
        assert!(self.world.may_be_taken(body).is_err());
        assert!(now.acting(self, body, None).is_none());
        let chosen = now.acting(self, body, Some(&death));
        assert!(matches!(chosen, Some(Acting::Dies(d)) if d.id() == body));
        assert!(self.deaths.insert(who, death).is_none());
    }

    pub(super) fn told(&mut self, who: Who) {
        if self.deaths.contains_key(&who) {
            assert!(self.told.replace(who).is_none());
        }
    }

    pub(super) fn gone(&mut self, id: Id) {
        match id {
            Id::Character(n) => {
                let who = Who(n);
                let body = self.people[&who];
                match self.deaths.remove(&who) {
                    Some(death) if self.told == Some(who) => {
                        let corpse = blank(ItemNumber::NONE);
                        let _ = self.world.bury(death, corpse, &mut Lowest).unwrap();
                    }
                    Some(death) => {
                        let _ = self.world.vanish(&death, Things::Go).unwrap();
                    }
                    None => {
                        let _ = self.world.extract_character(body, Things::Go).unwrap();
                    }
                }
                assert!(!self.there(who));
            }
            Id::Item(n) => {
                let item = What(n);
                self.world.remove_item(self.items[&item]).unwrap();
                assert!(!self.kept(item));
            }
            Id::Room(_) | Id::World => {}
        }
    }

    /// The trace showed no burial. A replay ending in a command still needs
    /// the artificial lines that show whose turn it is and who they mean.
    pub(super) fn between_calls(&mut self) {
        if let Some(who) = self.told.take()
            && let Some(death) = self.deaths.remove(&who)
        {
            self.world.revive(death);
        }
    }
}
