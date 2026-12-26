//! Hours in the game between a login and a save. What goes on in them is written into the file, and
//! goes on from there after the next login: in the C++ server and in `game`, byte for byte.

use conformance::playable::character;
use conformance::recovery::an_hour;
use game::calendar::{Clock, EPOCH, UnixTime};
use game::channels::log::LogLine;
use game::decay::{self, How};
use game::pulse::Heart;
use game::random::{Chances, Random};
use game::recovery;
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Stage};
use game::world::code::Sector;
use game::world::flags::RoomFlags;
use game::world::live::{ItemId, RoomId, Timer};

use super::*;

const LIGHT: u8 = 1;
const ARMOR: u8 = 9;
const CONTAINER: u8 = 15;

/// A player for themselves in a street, and nobody reads what happens there.
pub(super) struct Street<'a> {
    pub world: &'a mut World,
    pub now: i64,
    pub random: Lowest,
}

impl View for Street<'_> {
    fn world(&self) -> &World {
        self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Street<'_> {
    fn attention(&self, _: CharacterId) -> Attention {
        Attention::Away
    }

    fn playing(&self) -> Vec<CharacterId> {
        Vec::new()
    }

    fn send(&mut self, _: CharacterId, _: &[u8]) {
        unreachable!("nobody is connected")
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {}

    fn keep(&mut self, _: LogLine<'_>) {}
}

impl Chances for Street<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Street<'_> {
    fn world_mut(&mut self) -> &mut World {
        self.world
    }
}

impl Clock for Street<'_> {
    fn now(&self) -> UnixTime {
        UnixTime(self.now)
    }
}

/// Nobody sells anything here.
impl game::decay::Fading for Street<'_> {
    fn removed_from_sale(&mut self, _: ItemId) -> bool {
        false
    }
}

impl recovery::Scene for Street<'_> {
    fn idles(&mut self, _: CharacterId) {}
}

/// Somebody comes from a file, plays for some hours, is saved, and comes back from there.
#[derive(Clone, Debug)]
struct Days {
    save: Save,
    /// These of their items are gone after some hours, from the first login on.
    rot: Vec<(usize, How, i32)>,
    /// So many hours are they in the game each time.
    hours: Vec<usize>,
}

fn some_days(g: &mut Source) -> Days {
    let mut save = named(character(g), NAME);
    // What a spell does in an hour is compared in effects/.
    save.affects.clear();
    let mut slots = vec![1, 2, 3, 5, 6];
    for (n, item) in save.objects.iter_mut().enumerate() {
        item.name = format!("thing{n}").into_bytes();
        item.timer = *g.pick(&[-1, 0, 0, 1, 2, 3, 4, 5, 9, i32::MAX, i32::MIN]);
        if item.owner == 0 && g.bool() && !slots.is_empty() {
            item.position = slots.swap_remove(g.index(slots.len()));
            if item.type_flag != CONTAINER {
                item.type_flag = ARMOR;
            }
        }
    }
    let light = save.objects.iter_mut().find(|item| item.position == -1);
    if let Some(light) = light.filter(|light| light.type_flag != CONTAINER && light.owner == 0) {
        (light.type_flag, light.position) = (LIGHT, 0);
        light.value[2] = g.int(-1..=5);
    }
    let mut rot = Vec::new();
    for n in 0..save.objects.len() {
        let is_empty = save
            .objects
            .iter()
            .all(|other| other.owner != save.objects[n].ident);
        // What is in it would be left in the street.
        if is_empty && g.bool_with(0.2) {
            let how = [How::Rots, How::RotsAsPlayer, How::FallsApart, How::Fades];
            rot.push((n, *g.pick(&how), g.int(-1..=9)));
        }
    }
    let hours = (0..g.int(1..=3)).map(|_| g.int(1..=3)).collect();
    Days { save, rot, hours }
}

const OUTCOMES: [&str; 5] = [
    "the hours of a file go on",
    "a light burns down",
    "something is gone",
    "a file has something that rots",
    "what rotted does not any more after a login",
];

#[test]
fn hours_go_on_from_save_to_save() {
    let mut both = Both::start();
    // A mortal can go there: no zone sleeps around them.
    let is_open = |zone| both.world.is_open(zone);
    let street = both.world.rooms().find(|(_, room)| is_open(room.zone));
    let street = street.unwrap().0;
    let room = both.world.room_mut(street).unwrap();
    (room.sector, room.flags) = (Sector::City.into(), RoomFlags::default());
    let mut heart = Heart::start(EPOCH);
    reaches(&OUTCOMES, 300, some_days, |days| {
        both.days_go_by(&days, street, &mut heart)
    });
    both.stop();
}

impl Both {
    /// The item of this name.
    fn item(&self, name: &str) -> Option<ItemId> {
        let mut all = self.world.items();
        let found = all.find(|(_, item)| item.name.as_bytes() == name.as_bytes());
        found.map(|(id, _)| id)
    }

    fn days_go_by(&mut self, days: &Days, street: RoomId, heart: &mut Heart<Timer>) {
        let mut bytes = days.save.encode();
        fs::write(self.files.save_path(NAME), &bytes).unwrap();
        let mut at = LEFT.1;
        for (day, &hours) in days.hours.iter().enumerate() {
            let before = Save::decode(&bytes).unwrap();
            let file = game::save::read(&bytes).unwrap().accept_losses().0;
            let entered = enter(
                &mut parts(&mut self.world, &mut Lowest),
                arrival(NAME.as_bytes()),
                file,
            );
            let Entered { who, room, .. } = entered;
            let there = self.server.login(NAME).unwrap();
            self.is_same(there, (who, room), &format!("login {day}"));
            for (n, how, left) in days.rot.iter().filter(|_| day == 0) {
                let name = format!("thing{n}");
                let there = self.server.rots(&name, *how, *left).unwrap();
                let item = self.item(&name).unwrap();
                assert!(decay::begin(item, *how, *left, &mut self.world));
                // It has one timer already, and nothing else may get in its way.
                assert!(!decay::begin(item, How::Rots, 1, &mut self.world));
                self.is_same(there, (who, room), &format!("{name} rots"));
            }
            for hour in 0..hours {
                at += 1_800;
                let there = self.server.pass(at).unwrap();
                // Nothing here has a magic light or darkness that could fade.
                let _ = self.world.enter(who, street).unwrap();
                let mut game = Street {
                    world: &mut self.world,
                    now: at.into(),
                    random: Lowest,
                };
                an_hour(&mut game, heart);
                self.world.leave(who);
                self.is_same(there, (who, room), &format!("day {day}, hour {hour}"));
            }
            assert_eq!(self.server.leave(LEFT.0, at).unwrap(), ["left"]);
            let gone = leaves(&mut self.world, who, LEFT.0, at.into());
            self.is_written(&gone.saved.save, &format!("the save of day {day}"));
            assert_eq!(self.world.items().count(), 0);
            bytes = fs::read(self.files.save_path(NAME)).unwrap();
            days.note(day, &before, &Save::decode(&bytes).unwrap());
        }
    }
}

impl Days {
    /// What there was to see on one of the days.
    fn note(&self, day: usize, before: &Save, after: &Save) {
        let find = |save: &Save, n: usize| {
            let name = format!("thing{n}").into_bytes();
            save.objects.iter().find(|item| item.name == name).cloned()
        };
        for n in 0..self.save.objects.len() {
            let Some(was) = find(before, n) else { continue };
            let rots = self.rot.iter().find(|(which, ..)| *which == n);
            let Some(is) = find(after, n) else {
                cover(true, OUTCOMES[2]);
                continue;
            };
            let less = is.timer < was.timer;
            cover(less && rots.is_none(), OUTCOMES[0]);
            cover(
                is.type_flag == LIGHT && is.value[2] < was.value[2],
                OUTCOMES[1],
            );
            cover(rots.is_some() && is.timer > 0, OUTCOMES[3]);
            cover(rots.is_some() && day > 0 && is.timer <= 0, OUTCOMES[4]);
        }
    }
}
