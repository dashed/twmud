//! The copy of the last corpse on the side of `game`. Each corpse is one that the C++ server has made: it
//! comes out of the file that it wrote.

use std::fmt::Debug;

use game::last_corpse::{Back, Corpses, comes_back, keep, settle};
use game::pulse::Heart;
use game::random::generators::Generators;
use game::world::code::ItemKind;
use game::world::live::{Item, ItemId, Place, Remains, Rent, Timer, World};
use game::world::making;
use game::world::template::Definitions;

use crate::disk::{Files, New};
use crate::world::{FIRST_ROOM, NOW, room_number, small};

/// Its file.
pub const COPY: &str = "corpsedata.dat";

impl Corpses for Files {
    fn corpse(&mut self) -> Result<Option<Vec<u8>>, &'static str> {
        Ok(self.all.get(COPY).cloned())
    }

    fn new_corpse(&mut self) -> New<'_> {
        self.new_file(COPY.to_owned())
    }
}

/// An item, and all that is in it, by name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Within {
    pub short: String,
    /// Whose corpse it is.
    pub of: String,
    pub rent: i64,
    /// From the first to the last.
    pub items: Vec<Within>,
}

impl Within {
    /// Those that are together lie in the order of their names. A server that starts turns their order
    /// round.
    pub fn sorted(mut self) -> Within {
        self.items = self.items.into_iter().map(Within::sorted).collect();
        self.items.sort_by(|one, other| one.short.cmp(&other.short));
        self
    }
}

/// A server that starts, and starts again.
pub struct Ours {
    fresh: Definitions,
    pub world: World,
    heart: Heart<Timer>,
    random: Generators,
    pub files: Files,
}

impl Default for Ours {
    fn default() -> Ours {
        let fresh = small("");
        Ours {
            world: World::new(fresh.clone()),
            fresh,
            heart: Heart::start(NOW),
            random: Generators::at(NOW),
            files: Files::default(),
        }
    }
}

impl Ours {
    /// Somebody has left this corpse, of which the C++ server has made this copy. All lies in it as it does
    /// there, and a copy of it is made here, too.
    pub fn dies(&mut self, copy: &[u8]) -> ItemId {
        let mut theirs = Files::default();
        theirs.all.insert(COPY.to_owned(), copy.to_vec());
        let corpse = told(comes_back(
            &mut self.world,
            &mut theirs,
            &self.heart,
            &mut self.random,
        ));
        let corpse = corpse.expect("there is a copy");
        for around in self.world.with_all_inside(corpse) {
            let inside: Vec<_> = self.world.items_in(Place::Inside(around)).collect();
            for item in inside {
                self.world.put(item, Place::Inside(around)).unwrap();
            }
        }
        self.is_kept(corpse).expect("there is room");
        corpse
    }

    /// Whoever has left this corpse died where it lies.
    pub fn is_kept(&mut self, corpse: ItemId) -> Result<(), String> {
        let Some(Place::Room(room)) = self.world.place(corpse) else {
            panic!("a corpse is in no room");
        };
        let kept = keep(&mut self.world, &mut self.files, corpse, Some(room));
        kept.map_err(|why| format!("{why:?}"))
    }

    /// A corpse with one thing in it, and nothing else: whose it is, and what the thing is called.
    pub fn new_corpse(&mut self, room: usize, of: &str, thing: &str) -> ItemId {
        let mut corpse = making::corpse(self.world.item_kinds(), &mut self.random);
        corpse.kind = ItemKind::Container.into();
        corpse.rent = Rent::NONE;
        corpse.short_description = format!("the corpse of {of}").as_str().into();
        corpse.remains = Some(Remains {
            name: Some(of.into()),
            kind: None,
            level: 1,
        });
        let corpse = self.world.add_item(corpse, self.room(room)).unwrap();
        let mut inside = making::corpse(self.world.item_kinds(), &mut self.random);
        inside.short_description = thing.into();
        let inside = self.world.add_item(inside, Place::Inside(corpse));
        assert!(inside.is_ok());
        corpse
    }

    /// The rooms count from 0, as in the C++ driver.
    pub fn room(&self, nth: usize) -> Place {
        Place::Room(self.world.find_room(room_number(nth)).unwrap())
    }

    /// The one that is called so.
    pub fn one(&self, short: &str) -> ItemId {
        let is_it = |(_, item): &(_, &Item)| item.short_description.as_bytes() == short.as_bytes();
        let mut all = self.world.items().filter(is_it);
        let (one, _) = all.next().unwrap_or_else(|| panic!("no {short}"));
        assert_eq!(all.count(), 0, "one {short}");
        one
    }

    /// It is somewhere else, and with it all that is in it. What was in its place is not.
    pub fn takes(&mut self, item: ItemId, to: Place) {
        self.world.put(item, to).unwrap();
        self.settles();
    }

    /// All that is in it falls to the ground, and then it is gone.
    pub fn dissolves(&mut self, corpse: ItemId) {
        let floor = self.world.place(corpse).unwrap();
        let inside: Vec<_> = self.world.items_in(Place::Inside(corpse)).collect();
        for item in inside {
            self.world.put(item, floor).unwrap();
        }
        self.ends(corpse);
    }

    /// With all that is in it.
    pub fn ends(&mut self, item: ItemId) {
        self.world.remove_item(item).unwrap();
        self.settles();
    }

    fn settles(&mut self) {
        let _ = settle(&mut self.world, &mut self.files);
        assert_eq!(self.world.check(), Vec::<String>::new());
    }

    /// It was killed, and starts again: what lies there, and in which room.
    pub fn restarts(&mut self) -> Option<(usize, ItemId)> {
        self.world = World::new(self.fresh.clone());
        let came = comes_back(
            &mut self.world,
            &mut self.files,
            &self.heart,
            &mut self.random,
        );
        let corpse = told(came)?;
        let Some(Place::Room(room)) = self.world.place(corpse) else {
            panic!("a corpse comes back into a room");
        };
        let room = self.world.room(room).unwrap().number().0;
        Some((room as usize - FIRST_ROOM, corpse))
    }

    /// What a start makes of the file. The corpse is there, or why not.
    pub fn comes_back(&mut self) -> Result<Option<ItemId>, String> {
        let came = comes_back(
            &mut self.world,
            &mut self.files,
            &self.heart,
            &mut self.random,
        );
        let came = came.map_err(|why| why.to_string())?;
        Ok(came.map(|back| back.corpse))
    }

    pub fn within(&self, item: ItemId) -> Within {
        let is = self.world.item(item).unwrap();
        let text = |text: &[u8]| String::from_utf8(text.to_vec()).unwrap();
        let of = is.remains.as_ref().and_then(|of| of.name.as_ref());
        let of = of.map_or_else(String::new, |of| text(of.as_bytes()));
        let items = self.world.items_in(Place::Inside(item));
        let items = items.map(|item| self.within(item)).collect();
        let short = text(is.short_description.as_bytes());
        Within {
            short,
            of,
            rent: is.rent.number().into(),
            items,
        }
    }

    /// The bytes of the copy.
    pub fn copy(&self) -> Option<&Vec<u8>> {
        self.files.all.get(COPY)
    }
}

/// The corpse that came, of a file with nothing unusual.
fn told<E: Debug>(came: Result<Option<Back>, E>) -> Option<ItemId> {
    let Back { corpse, notes } = came.expect("the copy can be read")?;
    assert!(notes.is_empty(), "{notes:?}");
    Some(corpse)
}
