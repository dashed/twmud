//! The world with all that moves it, and what is kept for each connection. Who controls whom is not
//! here but in [`Sessions`]; both together are a [`Play`].

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use game::boards::{Boards, Ended, NotSaved};
use game::calendar::UnixTime;
use game::calendar::hour::Calendar;
use game::client::Client;
use game::commands::{Command, Handler};
use game::decay::Decaying;
use game::effects::EffectId;
use game::lightning::Lightning;
use game::notices::Ready;
use game::player::{self, away};
use game::pulse::Heart;
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::reading::Answer;
use game::save::{self, FileName, Writable};
use game::session::{
    Account, Back, Change, Entry, Hash, Help, Load, Name, Newcomer, Outside, Reader, Room, Salt,
    Seat, Sent, Sessions, Standing, Unreadable,
};
use game::sounds::Sounding;
use game::world::flags::PlayerFlags;
use game::world::live::{CharacterId, Kind, World};
use game::world::number::RoomNumber;
use game::world::template::{Notice, Trigger};
use game::zones::{Waiting, Zones};
use game::{find, newcomers, presence};

use crate::files::{self, Bans, Files, NotSure};
use crate::handlers;
use crate::missing::{Asked, Missing, Part};
use crate::play::Play;
use crate::specials::Procedure;
use crate::texts::Texts;

/// What waits for its time.
#[derive(Debug)]
pub enum Timer {
    Zone(Waiting),
    Sound(Sounding),
    Decay(Decaying),
    Effect(CharacterId, EffectId),
}

impl From<Waiting> for Timer {
    fn from(zone: Waiting) -> Timer {
        Timer::Zone(zone)
    }
}

impl From<Sounding> for Timer {
    fn from(sound: Sounding) -> Timer {
        Timer::Sound(sound)
    }
}

impl From<Decaying> for Timer {
    fn from(item: Decaying) -> Timer {
        Timer::Decay(item)
    }
}

impl From<(CharacterId, EffectId)> for Timer {
    fn from((who, effect): (CharacterId, EffectId)) -> Timer {
        Timer::Effect(who, effect)
    }
}

impl Timer {
    /// Whether what it is for is still in the game.
    pub fn is_there(&self, world: &World) -> bool {
        match self {
            Timer::Zone(_) => true,
            Timer::Sound(sound) => sound.source().is_there(world),
            Timer::Decay(item) => world.item(item.item()).is_some(),
            Timer::Effect(who, effect) => {
                let is = world.character(*who);
                is.is_some_and(|is| is.causes().effects().get(*effect).is_some())
            }
        }
    }
}

pub struct Game {
    pub world: World,
    pub heart: Heart<Timer>,
    pub calendar: Calendar,
    pub zones: Zones,
    pub random: Generators,
    pub lightning: Lightning,
    pub texts: Rc<Texts>,
    pub bans: Bans,
    pub boards: Boards,
    pub notice: Option<Ready>,
    /// What waits for each connection and comes from it.
    pub clients: BTreeMap<game::session::Id, Client>,
    /// Somebody who comes in or comes back, and what they have read since. No connection controls
    /// them until that is over: [`Outside::enter`] and [`Outside::back`].
    pub arrives: Option<(CharacterId, Vec<u8>)>,
    /// For how many hours a player has typed nothing: `timer` in structs.h.
    pub idle: BTreeMap<CharacterId, u32>,
    /// `questinfo`
    pub has_quests: bool,
    pub missing: Asked,
    /// What has been done at least once.
    pub called: BTreeSet<Called>,
    pub files: Files,
}

/// What a line of a player can lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Called {
    Command(Handler),
    Procedure(Procedure),
}

impl Called {
    /// All that the server has.
    pub fn all() -> impl Iterator<Item = Called> {
        let commands = Command::all().map(Command::handler);
        // semguard: -commands-through-interpret -- this asks which there are, and does none
        let served = commands.filter(|handler| handlers::doing(*handler).is_some());
        let procedures = Procedure::ALL.iter().copied().map(Called::Procedure);
        served.map(Called::Command).chain(procedures)
    }
}

impl Game {
    pub fn log(&self, text: &[u8]) {
        files::log(self.heart.now(), text);
    }

    pub fn is_missing(&mut self, part: Part) {
        self.missing.asks(Missing::Part(part));
    }

    /// The body that a player acts with: their own, or the one that they are in.
    pub fn body(&self, name: &Name) -> Option<CharacterId> {
        let who = self.world.find_player(name)?;
        Some(self.world.body_of(who))
    }

    /// Their file, as far as it can be read.
    fn save_of(&mut self, name: &Name) -> Result<Option<Writable>, Unreadable> {
        let file = self.files.load(name).map_err(|why| {
            self.log(format!("The save of {} cannot be read: {why}", shown(name)).as_bytes());
            Unreadable
        })?;
        let Some(file) = file else { return Ok(None) };
        self.is_missing(Part::Readings);
        let reading = save::read(&file).map_err(|damage| {
            self.log(format!("The save of {} is damaged: {damage:?}", shown(name)).as_bytes());
            Unreadable
        })?;
        let (save, lost) = reading.accept_losses();
        for lost in lost {
            self.log(format!("The save of {}: {lost:?}", shown(name)).as_bytes());
        }
        Ok(Some(save))
    }

    /// The file of a player has this now. A god's save has a copy, whatever body they act in.
    pub fn keep(&mut self, save: player::ToWrite) -> Result<(), NotSure> {
        let is_god = save.save().character.trust > 0;
        self.is_missing(Part::Lists);
        let installed = self.files.keep(save).inspect_err(|not| {
            self.log(format!("SaveChar: {}", not.why).as_bytes());
        })?;
        if is_god && let Err(why) = self.files.copy_to_gods(&installed) {
            self.log(format!("The copy of a god's save: {why}").as_bytes());
        }
        Ok(())
    }

    /// This waits for the client from now on, if its connection is still there.
    pub fn sends(&mut self, sent: Sent) {
        if let Some(client) = self.clients.get_mut(&sent.to) {
            client.add(sent);
        }
    }

    /// What whoever has just come has read.
    fn has_read(&mut self) -> Vec<u8> {
        self.arrives
            .take()
            .map(|(_, text)| text)
            .unwrap_or_default()
    }

    /// Everybody who has typed nothing is as they were an hour ago, but for this one.
    pub fn has_typed(&mut self, who: CharacterId) {
        self.idle.remove(&who);
    }

    /// Whoever is gone is not idle.
    pub fn forgets_the_gone(&mut self) {
        let world = &self.world;
        self.idle.retain(|who, _| world.character(*who).is_some());
    }
}

fn shown(name: &Name) -> String {
    String::from_utf8_lossy(name.as_bytes()).into_owned()
}

impl Chances for Game {
    fn random(&mut self) -> &mut impl Random {
        &mut self.random
    }
}

impl Outside for Game {
    fn load(&mut self, name: &Name) -> Load {
        match self.save_of(name) {
            Ok(None) => Load::Nobody,
            Ok(Some(save)) => Load::Found(player::account(save.save())),
            Err(Unreadable) => Load::Unreadable,
        }
    }

    fn create(&mut self, newcomer: &Newcomer, host: &[u8]) {
        let first = player::first(newcomer, host, self.heart.now());
        if let Ok(save) = away::write(&mut self.world, first) {
            // It is in the log, and they try to come in all the same.
            let _ = self.keep(save);
        }
    }

    fn change(&mut self, name: &Name, change: Change<'_>) -> bool {
        let Ok(Some(save)) = self.save_of(name) else {
            return false;
        };
        let Ok(changed) = away::change(&mut self.world, save, change) else {
            return false;
        };
        // They do not play, so what is in the file counts.
        match self.keep(changed) {
            Ok(()) => true,
            Err(not) => not.is_there,
        }
    }

    fn delete(&mut self, account: &Account) {
        let Some(name) = FileName::of(account.name.as_bytes()) else {
            return;
        };
        let gone = away::delete(&mut self.world, name);
        if let Err(why) = self.files.delete(&gone) {
            let whose = shown(&account.name);
            self.log(format!("The save of {whose} cannot be deleted: {why}").as_bytes());
        }
        self.is_missing(Part::Letters);
    }

    fn saved_standing(&mut self, name: &Name) -> Option<Standing> {
        let save = self.save_of(name).ok()??;
        Some(player::standing(save.save()))
    }

    fn crypt(&mut self, typed: &[u8], salt: Salt) -> Option<Hash> {
        Hash::of(&machine::crypt(typed, salt.as_bytes())?)
    }

    fn now(&mut self) -> UnixTime {
        self.heart.now()
    }

    fn ctime(&mut self, time: UnixTime) -> Vec<u8> {
        machine::ctime(time.0)
    }

    fn is_monster(&mut self, name: &Name) -> bool {
        let mut kinds = self.world.monster_kinds().iter();
        kinds.any(|kind| find::is_named(name.as_bytes(), kind.name.as_bytes()))
    }

    fn is_room(&mut self, room: Room) -> bool {
        self.world.find_room(RoomNumber(room.0)).is_some()
    }

    fn help(&mut self, topic: &[u8]) -> Help {
        match self.texts.help.answer(topic) {
            Answer::Long(text) => Help::Long(text),
            Answer::Short(text) => Help::Short(text.into()),
            Answer::Unknown(text, line) => {
                self.log(&line);
                Help::Short(text.into())
            }
        }
    }

    fn reader(&mut self, body: &Name) -> Reader {
        player::reader(self.flags_of(body))
    }

    fn enter(&mut self, sessions: &mut Sessions, entry: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        let Entry {
            arrival,
            room,
            from,
            host,
        } = entry;
        let name = arrival.body().clone();
        let save = self.save_of(&name)?.ok_or(Unreadable)?;
        let coming = presence::Coming {
            arrival,
            room: self.world.find_room(RoomNumber(room.0)),
            save,
            from,
            host,
            // Only a client that speaks GMCP shows them to a beginner, and none does yet.
            sees_colors: false,
        };
        let mut play = Play {
            sessions,
            game: self,
        };
        let (who, adjustments) = presence::comes(&mut play, coming);
        for adjustment in adjustments {
            self.log(format!("{}: {adjustment:?}", shown(&name)).as_bytes());
        }
        newcomers::player(who, &self.world, &mut self.heart, &mut self.random);
        Ok(self.has_read())
    }

    fn is_denied(&mut self, body: &Name) -> bool {
        self.flags_of(body).has(PlayerFlags::DENY)
    }

    fn lost_link(&mut self, sessions: &mut Sessions, seat: &Seat, taken_over: bool) {
        let Some(who) = self.body(seat.body()) else {
            return;
        };
        let why = match taken_over {
            true => presence::Lost::TakenOver,
            false => presence::Lost::Link,
        };
        let mut play = Play {
            sessions,
            game: self,
        };
        presence::loses_the_link(&mut play, who, why);
    }

    fn written(&mut self, notice: Notice, text: Vec<u8>) {
        self.notice = Ready::of(notice, text);
    }

    fn today(&mut self, for_gods: bool) -> Vec<u8> {
        self.texts.today(for_gods).as_bytes().to_vec()
    }

    fn posted(&mut self, ended: Ended) -> Option<Vec<u8>> {
        let mut shelf = self.files.boards(self.heart.now());
        let saved = self.boards.add(ended, &mut shelf);
        (saved == Err(NotSaved)).then(|| NotSaved::TEXT.into())
    }

    fn back(&mut self, sessions: &mut Sessions, seat: &Seat, host: &[u8]) -> Back {
        let Some(who) = self.body(seat.body()) else {
            return Back::default();
        };
        self.has_typed(who);
        let mut play = Play {
            sessions,
            game: self,
        };
        play.game.arrives = Some((who, Vec::new()));
        let host = presence::is_back(&mut play, who, host);
        Back {
            told: self.has_read(),
            host,
        }
    }

    fn standing(&mut self, body: &Name) -> Standing {
        let who = self.world.find_player(body);
        let standing = who.and_then(|who| player::standing_of(&self.world, who));
        standing.unwrap_or_default()
    }

    fn newest_first(&mut self, players: &mut Vec<Name>) {
        let bodies = players.drain(..);
        let bodies = bodies.filter_map(|name| Some((self.body(&name)?, name)));
        let mut bodies: BTreeMap<_, _> = bodies.collect();
        let newest = self.world.characters().map(|(who, _)| who);
        players.extend(newest.filter_map(|who| bodies.remove(&who)));
    }
}

impl Game {
    fn flags_of(&self, name: &Name) -> PlayerFlags {
        let who = self.world.find_player(name);
        let player = who.and_then(|who| self.world.character(who)?.player());
        player
            .map(|player| player.settings.flags)
            .unwrap_or_default()
    }

    /// Whether a monster has an old program for one of these.
    pub fn has_program(&self, who: CharacterId, triggers: &[Trigger]) -> bool {
        let Some(Kind::Monster(number)) = self.world.character(who).map(|is| is.kind()) else {
            return false;
        };
        let programs = self.world.programs().old.get(&number);
        programs.is_some_and(|all| all.iter().any(|one| triggers.contains(&one.trigger)))
    }

    /// The rooms of all mazes, which a map does not show.
    pub fn mazes(&self) -> BTreeSet<game::world::live::RoomId> {
        game::map::mazes(&self.world)
    }
}
