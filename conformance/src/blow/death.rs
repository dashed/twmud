//! What comes of a death: what the dead leave behind, and what `game::fight::dies` asks of the rest of
//! the game.

use std::sync::OnceLock;

use game::calendar::{Clock, UnixTime};
use game::channels::Blocked;
use game::decay::{self, How};
use game::fight::{Dying, Most};
use game::moment::WhileDying;
use game::newcomers::{Making, Parts};
use game::player::ToWrite;
use game::player::saving::Saving;
use game::random::Random;
use game::save::{InFile, Installed};
use game::session::Account;
use game::sight::is_immortal;
use game::world::live::money::Purse;
use game::world::live::{CharacterId, Condition, ItemId, Place, RoomId};
use game::world::number::ItemNumber;
use game::world::text::Text;

use super::{NOW, Ours, ROOMS, Who, in_the_driver, numbered};
use crate::combat::{Seen, Server};
use crate::disk::Files;
use crate::mail::{save_of, whose};
use crate::save::Save;
use crate::world::parts;
use crate::{repo, scratch_for_process};

/// What a program of the zone makes of a death in an arena there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Verdict {
    #[default]
    Nothing,
    /// They have been seen to.
    Done,
    /// It takes them out of the game.
    Taken,
}

/// What of somebody counts only when they die.
#[derive(Clone, Debug, Default)]
pub struct Estate {
    pub gold: i32,
    /// For players only, as all below it but for what they carry.
    pub in_bank: i32,
    pub experience: i32,
    pub weight: u8,
    pub conditions: [i8; 3],
    /// What it costs to keep each thing that they carry. With less than 0 nobody can keep it.
    pub carried: Vec<i32>,
    /// The last of these is inside the one before it, if there is one.
    pub is_packed: bool,
    /// What the programs of the zone say to their death, and to one in an arena.
    pub spares: bool,
    pub sees_to: Verdict,
    /// How good they are, or below 0 how bad.
    pub alignment: i32,
    /// Nobody can write their file.
    pub is_unsaved: bool,
    /// They do not listen to shouts, and hear nothing of the deaths of others.
    pub hears_no_shouts: bool,
}

pub(super) const CONDITIONS: [Condition; 3] =
    [Condition::Drunk, Condition::Full, Condition::Quenched];

impl Estate {
    /// The place among [`carried`](Estate::carried) of what has this one in it.
    pub(super) fn holds(&self, place: usize) -> Option<usize> {
        let is_last = place + 1 == self.carried.len();
        place.checked_sub(1).filter(|_| self.is_packed && is_last)
    }
}

/// Something that lies in a room, and all that is in it, the first thing first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lying {
    pub kind: i64,
    pub beat: i64,
    /// `ITEM_*`
    pub is: i64,
    pub values: Vec<i64>,
    pub wear: i64,
    pub flags: i64,
    pub weight: i64,
    pub rent: i64,
    pub hours: i64,
    /// The words that mean it, what it is, and how it lies there.
    pub names: [String; 3],
    /// Whose corpse it is: their name, their kind and their level.
    pub remains: (String, [i64; 2]),
    pub within: Vec<Lying>,
}

/// The kinds of a head and of a corpse, as the game has them.
pub(super) fn kinds() -> &'static str {
    static KINDS: OnceLock<String> = OnceLock::new();
    KINDS.get_or_init(|| {
        let all = std::fs::read(repo().join("lib/tinyworld.obj")).unwrap();
        let all = String::from_utf8_lossy(&all).replace('\r', "");
        let kind = |number: u32| {
            let begins = all.find(&format!("\n#{number}\n")).expect("the kind") + 1;
            let ends = all[begins..].find("\n#").expect("one more");
            &all[begins..=begins + ends]
        };
        [15, 21].map(kind).concat()
    })
}

/// From now on, whoever dies in this server does it to the end.
pub fn plays_deaths(server: &mut Server) {
    static FILE: OnceLock<std::path::PathBuf> = OnceLock::new();
    let file = FILE.get_or_init(|| {
        let file = scratch_for_process("kinds").join("kinds.obj");
        std::fs::write(&file, format!("{}$~\n", kinds())).unwrap();
        file
    });
    server.set(format_args!("deaths {}", file.display()));
}

/// All that lies in each room, but for the empty ones.
pub(super) fn lies_there(seen: &Seen) -> Vec<(usize, Vec<Lying>)> {
    let rooms = seen.rooms.iter().enumerate();
    let rooms = rooms.filter(|(_, room)| !room.items.is_empty());
    rooms
        .map(|(room, is)| {
            (
                room,
                is.items.iter().map(|item| lies(seen, *item)).collect(),
            )
        })
        .collect()
}

fn lies(seen: &Seen, item: usize) -> Lying {
    let is = seen.thing(item);
    Lying {
        kind: is.kind,
        beat: is.beat,
        is: is.is,
        values: is.values.clone(),
        wear: is.wear,
        flags: is.flags,
        weight: is.weight,
        rent: is.rent,
        hours: is.hours,
        names: [&is.name, &is.short, &is.long].map(String::clone),
        remains: (is.of.clone(), is.remains),
        within: is.items.iter().map(|item| lies(seen, *item)).collect(),
    }
}

impl Ours<'_> {
    pub(super) fn lies_there(&self) -> Vec<(usize, Vec<Lying>)> {
        let rooms = (0..ROOMS).map(|room| {
            let is = self.world.find_room(numbered(room));
            let items = self.world.items_in(Place::Room(is.unwrap()));
            (room, items.map(|item| self.lies(item)).collect())
        });
        rooms
            .filter(|(_, items): &(_, Vec<_>)| !items.is_empty())
            .collect()
    }

    fn lies(&self, item: ItemId) -> Lying {
        let is = self.world.item(item).unwrap();
        let text = |text: &Text| String::from_utf8(text.as_bytes().to_vec()).unwrap();
        let ItemNumber(kind) = is.number();
        let remains = is.remains.as_ref();
        let within = self.world.items_in(Place::Inside(item));
        let mut values = is.values.map(i64::from).to_vec();
        if let Some(coins) = self.world.gold_in(Purse::Pile(item)) {
            // The coins are not in the item itself.
            values[0] = coins;
        }
        Lying {
            kind: kind.into(),
            beat: is.beat.into(),
            is: is.kind.number().into(),
            values,
            wear: is.wear.0.into(),
            flags: is.flags.0.cast_signed(),
            weight: is.weight().into(),
            rent: is.rent.number().into(),
            hours: is.hours().into(),
            names: [
                text(&is.name),
                text(&is.short_description),
                is.description.as_ref().map(text).unwrap_or_default(),
            ],
            remains: remains.map_or_else(Default::default, |of| {
                let name = of.name.as_ref().map_or_else(String::new, text);
                let kind = of.kind.map_or(0, |kind| kind.0);
                (name, [kind.into(), of.level.into()])
            }),
            within: within.map(|item| self.lies(item)).collect(),
        }
    }

    fn estate(&self, who: CharacterId) -> &Estate {
        &self.setting.people[self.place(who)].estate
    }

    pub(super) fn gold(&self, who: CharacterId) -> [i64; 2] {
        [Purse::Hand(who), Purse::Bank(who)].map(|purse| self.world.gold_in(purse).unwrap())
    }

    pub(super) fn conditions(&self, who: CharacterId) -> [i64; 3] {
        let conditions = self.world.character(who).unwrap().conditions();
        CONDITIONS.map(|which| conditions.of(which).into())
    }
}

impl Clock for Ours<'_> {
    fn now(&self) -> UnixTime {
        NOW
    }
}

impl Saving for Ours<'_> {
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        let owner = whose(&self.world, &save);
        let who = self.world.body_of(owner);
        let is = self.world.character(who).unwrap();
        let (life, energy) = (is.life(), is.energy());
        let mut about = vec![
            self.number(who),
            life.hit_points().into(),
            energy.mana().into(),
            energy.movement().into(),
        ];
        about.extend(self.gold(who));
        let points = life.experience();
        about.push(points);
        about.extend(self.conditions(who));
        about.push(is.traits().alignment.into());
        about.push((!is.causes().effects().list().is_empty()).into());
        self.part("saved", about);
        if self.estate(who).is_unsaved {
            return Err(InFile::Last);
        }
        // Use the points compared with told_save. SwitchStuff gives the
        // player's own body those of a shape. A borrowed monster keeps its own.
        let points = if self.world.is_borrowed(who) {
            self.world.character(owner).unwrap().life().experience()
        } else {
            points
        };
        let mut files = Files::default();
        let installed = files.save(&mut self.world, save)?;
        let file = save_of(installed.of().as_str());
        let saved = Save::decode(&files.all[&file]).unwrap();
        assert_eq!(saved.points.exp as u32, points as u32);
        Ok(installed)
    }
}

impl Making for Ours<'_> {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.world, &mut self.random)
    }
}

// This driver compares the fight. The two servers compare the spell file in the stories.
impl game::actions::FileLog for Ours<'_> {
    fn file_log(&mut self, _: game::actions::Action<'_>) {}
}

impl Dying for Ours<'_> {
    fn parts_during(&mut self, body: CharacterId, _: &WhileDying<'_>) {
        game::following::part(self, body);
    }

    fn spares(&mut self, during: &WhileDying<'_>) -> bool {
        let who = during.death.who();
        self.part("zone_death", vec![self.number(who)]);
        self.estate(who).spares
    }

    fn sees_to(&mut self, who: CharacterId) -> bool {
        self.part("arena", vec![self.number(who)]);
        let verdict = self.estate(who).sees_to;
        if verdict == Verdict::Taken {
            self.leaves(who);
        }
        verdict == Verdict::Done
    }

    // Whoever looks around here has just been taken somewhere.
    fn looks(&mut self, who: CharacterId) {
        let is = self.world.character(who).unwrap();
        let is_mortal = is.is_player() && !is_immortal(is, &self.world.rank(who));
        let has_woken = self.woken.take().is_some();
        assert_eq!(has_woken, is_mortal, "a zone wakes for mortal players");
        self.part("look", vec![self.number(who)]);
    }

    fn most(&self, who: CharacterId) -> Most {
        self.most[self.place(who)]
    }

    fn hears_of_it(&mut self, who: CharacterId) {
        self.part("died", vec![self.number(who)]);
    }

    fn has_left(&mut self, who: CharacterId, _: Option<Account>) {
        self.part("left", vec![self.number(who)]);
    }

    fn rots(&mut self, item: ItemId, origin: decay::Origin, hours: i32) {
        let of_a_player = i64::from(origin.how() == How::RotsAsPlayer);
        self.part("timer", vec![of_a_player, hours.into()]);
        let begins = decay::begin(item, origin, hours, &mut self.world);
        assert!(begins, "it is new");
    }

    fn keeps_a_copy(&mut self, _who: CharacterId, corpse: ItemId, died_in: Option<RoomId>) {
        let hours = self.world.item(corpse).unwrap().hours();
        let room = died_in.and_then(|room| self.world.room(room)).unwrap();
        let room = in_the_driver(room.number()).try_into().unwrap();
        self.part("corpse_saved", vec![room, hours.into()]);
    }
}

/// Of the driver: how it says the same as [`Dying`] does here. It counts the items, which nobody does
/// in Rust.
pub(super) fn as_ours(name: &str, about: &mut Vec<i64>) {
    if ["timer", "corpse_saved"].contains(&name) {
        about.remove(0);
    }
}

/// Of the driver: what it says of a death besides, for other tests.
pub(super) const FOR_OTHERS: [&str; 4] = ["make", "forgets", "dead", "raised_with"];

/// Of channels.h.
const COM_SHOUT: i32 = 0x4;

/// What somebody does not listen to.
pub(super) fn shouts(estate: &Estate) -> Blocked {
    Blocked::from_bits(if estate.hears_no_shouts { COM_SHOUT } else { 0 })
}

/// What of somebody the server has to be told before they die.
pub(super) fn be(estate: &Estate, mut be: impl FnMut(&str, i64)) {
    let verdict = |verdict: Verdict| verdict as i64;
    be("dies", estate.spares.into());
    be("survives", verdict(estate.sees_to));
    be("unsaved", estate.is_unsaved.into());
    be("channels", shouts(estate).bits().into());
}

/// They have died, and are about to be told so.
pub(super) fn has_died(server: &mut Server, who: Who, hit_points: i64, is_murdered: bool) {
    server.set(format_args!("be {who} hit {hit_points}"));
    server.set(format_args!("be {who} position 0"));
    let is_murdered = i64::from(is_murdered);
    server.set(format_args!("be {who} murdered {is_murdered}"));
}
