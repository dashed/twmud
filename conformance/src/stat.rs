//! What a god can inspect through the original stat command.

use game::effects::change::Change;
use game::world::number::Direction;

use crate::land::or_none;
use crate::telling::{Scene, Server};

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
