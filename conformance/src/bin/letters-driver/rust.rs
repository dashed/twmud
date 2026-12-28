//! The mail and the players of `game`, in the world of the files, and with files in memory.

use std::collections::BTreeMap;

use conformance::arrivals::arrival;
use conformance::disk::{self, Files};
use conformance::mail::{NO_ROOM, letters_of, save_of};
use conformance::playable::plain_character;
use conformance::save::Save;
use conformance::telling::seeded;
use conformance::world::{NOW, parts, shipped_items};
use conformance::zones::EmptyZones;
use game::calendar::{Clock, UnixTime};
use game::channels::log::LogLine;
use game::commands::CommandNumber;
use game::guilds;
use game::mail::{self, Letters, Mailing};
use game::newcomers::{Making, Parts};
use game::player::saving::{Saving, handing, save};
use game::player::{self, ToWrite, away};
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::save::{FileName, InFile, Installed};
use game::sight::View;
use game::telling::{Attention, Connections, Noticed, Pages, Stage, Telling};
use game::world::live::guilds::log::Log;
use game::world::live::money::{Outside, Purse};
use game::world::live::{CharacterId, Guild, ItemId, Place, Role, RoomId, World};
use game::world::making::exact_item;
use game::world::number::{ItemNumber, RoomNumber};
use game::world::template::Definitions;

use rules::install::install;

use super::{ENOUGH, Fault, File, LEVEL, ROOM, SILENT, Server, Sums, full};

/// `GUILD_ASSISTANT`
const ASSISTANT: i32 = 2;

pub struct Rust {
    /// As it is after a start.
    fresh: Definitions,
    world: World,
    zones: EmptyZones,
    people: BTreeMap<String, CharacterId>,
    files: Files,
    /// What each has read since somebody typed something.
    read: BTreeMap<CharacterId, Vec<u8>>,
    random: Generators,
}

fn name_of(file: File<'_>) -> String {
    match file {
        File::Save(person) => save_of(&full(person)),
        File::Letters(person) => letters_of(&full(person)),
        File::Guilds => "guilds.dat".to_owned(),
    }
}

impl Rust {
    pub fn new() -> Rust {
        let lib = shipped_items(&[ROOM, SILENT].map(RoomNumber));
        let mut world = World::new(lib.clone());
        Rust {
            zones: EmptyZones::new(&mut world),
            world,
            fresh: lib,
            people: BTreeMap::new(),
            files: Files::default(),
            read: BTreeMap::new(),
            random: seeded(0),
        }
    }

    fn goes_to(&mut self, who: CharacterId, room: i64) {
        let room = RoomNumber(room);
        let room = self.world.find_room(room).unwrap();
        let zone = self.world.room(room).unwrap().zone;
        self.zones.wake(zone, &mut self.world);
        let _ = self.world.enter(who, room).unwrap();
    }

    fn does(&mut self, who: CharacterId, line: &str) {
        let (command, argument) = line.split_once(' ').unwrap_or((line, ""));
        match command {
            "post" => mail::sends(self, who, argument.as_bytes()),
            "receive" => mail::receives(self, who),
            "deposit" | "withdraw" => {
                let command = CommandNumber(if command == "deposit" { 219 } else { 220 });
                let argument = format!(" {argument}");
                assert!(guilds::bank::command(
                    self,
                    who,
                    command,
                    argument.as_bytes()
                ));
            }
            "save" => {
                save(self, who, false);
            }
            // The two are no commands of `game` yet.
            "give" => {
                let (thing, to) = argument.split_once(' ').unwrap();
                let to = self.people.iter().find(|(person, _)| full(person) == to);
                let to = *to.unwrap().1;
                let thing = self.one(who, thing);
                handing(self, |game, hands| {
                    hands.give(game, thing, to).unwrap();
                    game.tell(who, "You give it away.\n\r");
                });
            }
            "junk" => {
                let one = self.one(who, argument);
                self.world.remove_item(one).unwrap();
            }
            _ => panic!("nobody does {command} here"),
        }
    }

    fn one(&self, who: CharacterId, thing: &str) -> ItemId {
        let kind = ItemNumber(super::kind(thing));
        let mut has = self.world.items_in(Place::Carried(who));
        let one = has.find(|item| self.world.item(*item).unwrap().number() == kind);
        one.expect("they have one")
    }
}

impl Server for Rust {
    fn resets(&mut self) {
        self.files = Files::default();
        self.stops();
    }

    fn stops(&mut self) {
        self.world = World::new(self.fresh.clone());
        self.zones = EmptyZones::new(&mut self.world);
        self.people.clear();
        self.files.fault = None;
        self.files.is_killed = false;
    }

    fn makes(&mut self, person: &str) {
        let mut save = plain_character(&full(person));
        save.level = [LEVEL; 16];
        save.max_level = [LEVEL; 16];
        save.guild_info = [1, ASSISTANT, 0];
        self.files.all.insert(save_of(&full(person)), save.encode());
    }

    fn deletes(&mut self, person: &str) {
        let name = FileName::of(full(person).as_bytes()).unwrap();
        away::delete(&mut self.world, &name, &mut self.files).unwrap();
    }

    fn comes(&mut self, person: &str) {
        let name = full(person);
        let save = game::save::read(&self.files.all[&save_of(&name)]).unwrap();
        let save = save.exact().expect("nothing to mend");
        let entered = player::enter(&mut self.parts(), arrival(name.as_bytes()), save);
        let who = entered.who;
        self.goes_to(who, ROOM);
        self.people.insert(person.to_owned(), who);
    }

    /// Their level is in their save.
    fn is_rich(&mut self, person: &str) {
        let hand = Purse::Hand(self.people[person]);
        let missing = i64::from(ENOUGH) - self.world.gold_in(hand).unwrap();
        if let Ok(missing @ 1..) = u32::try_from(missing) {
            let from = Purse::Outside(Outside::New);
            self.world.pay(from, hand, missing).unwrap();
        }
    }

    fn leaves(&mut self, person: &str) {
        let who = self.people.remove(person).expect("they play");
        let saved = player::save(&mut self.world, who, NO_ROOM, NOW.0).unwrap();
        let installed = self.files.save(&mut self.world, saved.save);
        let installed = installed.expect("the disk works");
        let _ = self.world.extract_saved(who, installed).unwrap();
    }

    fn gets(&mut self, person: &str, kind: i32) {
        let kind = self.world.item_kinds().find(ItemNumber(kind)).unwrap();
        let item = exact_item(kind, &mut self.random);
        let to = Place::Carried(self.people[person]);
        self.world.add_item(item, to).unwrap();
    }

    fn is_silenced(&mut self, person: &str, is_silent: bool) {
        let room = if is_silent { SILENT } else { ROOM };
        self.goes_to(self.people[person], room);
    }

    fn says(&mut self, person: &str, line: &str) -> String {
        let who = self.people[person];
        self.read.clear();
        self.does(who, line);
        assert!(!self.files.is_killed);
        assert_eq!(self.world.check(), Vec::<String>::new(), "after {line}");
        let read = self.read.remove(&who).unwrap_or_default();
        String::from_utf8(read).unwrap()
    }

    fn dies_of(&mut self, person: &str, line: &str) {
        self.does(self.people[person], line);
        assert!(self.files.is_killed, "it has outlived {line}");
        self.stops();
    }

    fn set_fault(&mut self, fault: Fault<'_>) {
        self.files.fault = match fault {
            Fault::None => None,
            Fault::Fails(file) => Some(disk::Fault::Fails(name_of(file))),
            Fault::Kills(file) => Some(disk::Fault::Kills(name_of(file))),
        };
    }

    fn has(&mut self, person: &str) -> Vec<i32> {
        let has = self.world.items_in(Place::Carried(self.people[person]));
        let numbers = has.map(|item| self.world.item(item).unwrap().number().0);
        numbers.collect()
    }

    fn file(&self, file: File<'_>) -> Option<Vec<u8>> {
        self.files.all.get(&name_of(file)).cloned()
    }

    fn opens_guilds(&mut self, file: Option<&[u8]>) {
        let name = name_of(File::Guilds);
        if let Some(file) = file {
            self.files.all.insert(name.clone(), file.to_vec());
        }
        let records = guilds::file::read(&self.files.all[&name]).unwrap();
        self.world.open_guilds(records, Log::default()).unwrap();
    }

    fn is_customer(&mut self, person: &str) {
        let who = self.people[person];
        assert_eq!(self.world.role_of(who), Some(Role::Assistant));
    }

    /// They come back with it.
    fn has_now(&mut self, person: &str, sums: Sums) {
        self.leaves(person);
        let file = self.files.all.get_mut(&save_of(&full(person))).unwrap();
        let mut save = Save::decode(file).unwrap();
        save.points.gold = sums.gold.try_into().unwrap();
        save.points.exp = sums.experience.try_into().unwrap();
        *file = save.encode();
        self.comes(person);
    }

    fn sums(&mut self, person: &str) -> Sums {
        let who = self.people[person];
        Sums {
            gold: self.world.gold_in(Purse::Hand(who)).unwrap(),
            experience: self.world.character(who).unwrap().life().experience(),
        }
    }

    fn chest(&mut self) -> Sums {
        let guild = Guild::from_number(1).unwrap();
        Sums {
            gold: self.world.gold_in(Purse::Guild(guild)).unwrap(),
            experience: self.world.about_guild(guild).unwrap().experience,
        }
    }

    fn hour(&mut self) {
        guilds::write_again(self);
    }

    fn has_told(&mut self) -> bool {
        !std::mem::take(&mut self.files.log).is_empty()
    }

    fn end(self: Box<Self>) {}
}

impl View for Rust {
    fn world(&self) -> &World {
        &self.world
    }

    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Rust {
    fn attention(&self, who: CharacterId) -> Attention {
        match self.people.values().any(|one| *one == who) {
            true => Attention::Reads,
            false => Attention::Away,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        self.people.values().copied().collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        self.read.entry(who).or_default().extend_from_slice(text);
    }

    fn watches(&self, _: CharacterId) -> bool {
        false
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {}

    fn keep(&mut self, line: LogLine<'_>) {
        let line = String::from_utf8_lossy(line.text()).into_owned();
        self.files.log.push(line);
    }
}

impl Chances for Rust {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Stage for Rust {
    fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

impl Clock for Rust {
    fn now(&self) -> UnixTime {
        NOW
    }
}

impl Saving for Rust {
    fn saves_together(
        &mut self,
        prepare: impl FnOnce(&Self) -> Option<game::player::saving::handover::Pair>,
    ) -> Option<game::player::saving::handover::Outcome> {
        if self.files.fault.is_some() || self.files.is_full || self.files.is_killed {
            return None;
        }
        let pair = prepare(self)?;
        conformance::mail::paired(pair, &mut self.world, &mut self.files)
    }

    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        self.files.save(&mut self.world, save)
    }
}

impl Pages for Rust {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        self.send(who, text);
    }
}

impl guilds::Scene for Rust {
    /// Nobody reads the log of the guilds here.
    fn writes(&mut self, file: guilds::File, bytes: &[u8]) -> bool {
        let mut new = match file {
            guilds::File::Guilds => self.files.new_file(name_of(File::Guilds)),
            guilds::File::Log => return true,
        };
        install(&mut new, bytes).is_ok()
    }
}

impl Making for Rust {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        parts(&mut self.world, &mut self.random)
    }
}

impl game::player::readings::Reports for Rust {
    fn records(&self, _: game::player::readings::Entry<'_>) {}
}

impl Mailing for Rust {
    fn hands_out_mail(&mut self, collection: mail::Collection) -> mail::Delivery {
        conformance::mail::collect_letters(self, collection, |game| &mut game.files)
    }

    fn letters(&mut self) -> impl Letters {
        &mut self.files
    }
}
