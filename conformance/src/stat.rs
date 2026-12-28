//! What only `stat` shows of a land, in the C++ server (`drive/stat.h`) and in the world of `game`.

use game::effects::change::Change;
use game::effects::lasting::{Effect, Form, Lasts};
use game::gods::stat;
use game::program::{Owner, Value};
use game::world::flags::{TeleportFlags, WearFlags};
use game::world::live::{CharacterId, HowItPerishes, ItemId, RoomId};
use game::world::number::{Direction, ItemNumber, RoomNumber};
use game::world::template::Teleport;

use crate::land::or_none;
use crate::telling::{Ours, Scene, Server};

#[derive(Clone, Debug, Default)]
pub struct More {
    /// Whether the only kind that there is of things has a special procedure.
    pub is_special: bool,
    /// The first is the oldest.
    pub effects: Vec<Lasting>,
    /// One for each thing of the scene.
    pub worn: Vec<Wear>,
    /// One for each room.
    pub grounds: Vec<Ground>,
}

/// Somebody is under this.
#[derive(Clone, Copy, Debug)]
pub struct Lasting {
    pub who: usize,
    pub of: i16,
    pub left: i16,
    pub change: Change,
    pub mana: i32,
    pub caster: Option<usize>,
    pub bonus: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Wear {
    /// `ITEM_WEAR_*`
    pub on: i32,
    /// Below 1 it stays.
    pub hours: i32,
    pub durability: i64,
    pub encumbrance: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Ground {
    pub is_special: bool,
    /// How long until it sends on whoever is there, and how.
    pub time: i8,
    pub flags: i8,
    /// What opens each of its doors.
    pub keys: Vec<(Direction, i32)>,
}

impl Server {
    /// The same nine variables on the same body in both games.
    pub fn notes_on(&mut self, ours: &mut Ours<'_>, who: usize) {
        self.0.tell(&format!("notes {who}"));
        let land = &mut ours.land;
        let id = land.characters[who];
        let with = Owner::Character(id);
        for (name, value) in [
            ("empty", Value::None),
            ("distance", Value::Number(-19)),
            ("colour", Value::text(&b"a blue flag"[..])),
            ("who", Value::Character(Some(id))),
            ("where", Value::Room(Some(land.rooms[0]))),
            ("what", Value::Item(Some(land.items[0]))),
            ("missing", Value::Character(None)),
            ("missingitem", Value::Item(None)),
            ("missingroom", Value::Room(None)),
        ] {
            land.world.leaves_variable(with, name.as_bytes(), value);
        }
    }

    pub fn shows(&mut self, scene: &Scene, more: &More) {
        let characters = &scene.land.characters;
        let kinds = characters.iter().enumerate().map(|(n, is)| {
            let kind = is.is_monster().then(|| is.like.unwrap_or(n));
            or_none(kind).to_string()
        });
        let kinds: Vec<_> = kinds.collect();
        let special = i32::from(more.is_special);
        let mut requests = vec![format!("kinds {special} {}", kinds.join(" "))];
        for (n, is) in characters.iter().enumerate() {
            let own = is.own.as_ref().filter(|_| !is.is_monster());
            let (rule, practices, deletion) =
                own.map_or((0, 0, 0), |own| (own.rule, own.practices, own.deletion));
            // The server knows it of whoever comes back from a save.
            let version = if is.is_monster() {
                0
            } else {
                savefile::VERSION
            };
            requests.push(format!(
                "learner {n} {rule} {practices} {deletion} {version} {}",
                is.role
            ));
        }
        requests.extend(more.effects.iter().map(|is| {
            let Change { on, by, flags } = is.change;
            let (caster, bonus) = (or_none(is.caster), is.bonus);
            format!(
                "lasts {} {} {} {on} {by} {flags} {} {caster} {bonus}",
                is.who, is.of, is.left, is.mana
            )
        }));
        requests.extend(more.worn.iter().enumerate().map(|(n, is)| {
            let (durability, encumbrance) = (is.durability, is.encumbrance);
            format!(
                "wears {n} {} {} {durability} {encumbrance}",
                is.on, is.hours
            )
        }));
        for (n, is) in more.grounds.iter().enumerate() {
            let special = i32::from(is.is_special);
            requests.push(format!("ground {n} {special} {} {}", is.time, is.flags));
            let keys = is.keys.iter();
            requests.extend(keys.map(|(way, key)| format!("key {n} {} {key}", way.number())));
        }
        self.0.tell_all(&requests);
    }
}

impl<'a> Ours<'a> {
    pub fn shows(&mut self, more: &'a More) {
        self.more = Some(more);
        let land = &mut self.land;
        for is in &more.effects {
            let lasts = match is.mana {
                0 => Lasts::Hours,
                cost => Lasts::Mana {
                    cost,
                    form: Form::Unchanged,
                },
            };
            let effect = Effect {
                of: is.of,
                left: is.left,
                change: is.change,
                lasts,
                bonus: is.bonus,
                caster: is.caster.map(|caster| land.characters[caster]),
            };
            let mut effects = land.world.effects_mut(land.characters[is.who]).unwrap();
            effects.begin(effect);
        }
        for (id, is) in land.items.iter().zip(&more.worn) {
            let item = land.world.item_mut(*id).unwrap();
            item.wear = WearFlags(is.on);
            (item.durability, item.encumbrance) = (is.durability, is.encumbrance);
            if is.hours > 0 {
                let perishes = land.world.perishes_in(*id, HowItPerishes::Fades, is.hours);
                assert!(perishes.is_some(), "it stayed until now");
            }
        }
        for (id, is) in land.rooms.iter().zip(&more.grounds) {
            let room = land.world.room_mut(*id).unwrap();
            room.teleport = Some(Teleport {
                time: is.time,
                to: RoomNumber::NOWHERE,
                flags: TeleportFlags(is.flags),
                count: 0,
            });
            for (way, key) in &is.keys {
                let exit = room.exits[*way].as_mut().expect("a way with a key");
                exit.key = ItemNumber(*key);
            }
        }
    }
}

impl stat::Scene for Ours<'_> {
    fn has_procedure(&self, of: Owner<CharacterId, ItemId, RoomId>) -> bool {
        let more = self.more.expect("what else there is to show");
        match of {
            Owner::Character(who) => self.scene.special.contains(&self.land.number(who)),
            Owner::Item(item) => {
                let is = self.land.world.item(item);
                more.is_special && is.is_some_and(|is| is.number() == ItemNumber(1))
            }
            Owner::Room(room) => more.grounds[self.land.room_number(room)].is_special,
        }
    }
}
