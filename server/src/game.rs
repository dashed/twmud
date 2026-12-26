//! The world with all that moves it, and what is kept for each connection. Who controls whom is not
//! here but in [`Sessions`]; both together are a [`Play`].

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::rc::Rc;

use game::bans::Bans;
use game::boards::{Boards, Ended, NotSaved};
use game::calendar::UnixTime;
use game::calendar::hour::Calendar;
use game::channels::log;
use game::client::Client;
use game::commands::{Command, Handler};
use game::gods::messages::Messages;
use game::gods::shutdown::End;
use game::idle::{self, Absent};
use game::lightning::Lightning;
use game::newcomers::Parts;
use game::notices::Ready;
use game::player::away::{self, Deleted, Plays};
use game::player::{self, NotInstalled};
use game::program::{Memory, Programs};
use game::pulse::Heart;
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::reading::Answer;
use game::save::{self, FileName, InFile, Installed, Writable};
use game::session::{
    Account, Back, Change, Entry, Hash, Help, Load, Name, Newcomer, Outside, Reader, Returning,
    Room, Salt, Seat, Sent, Sessions, Standing, Unreadable,
};
use game::world::flags::PlayerFlags;
use game::world::live::{CharacterId, ItemId, Known, RoomId, Timer, World};
use game::world::number::RoomNumber;
use game::world::template::Notice;
use game::world::text::Text;
use game::zones::Zones;
use game::{find, guilds, last_corpse, presence};

use crate::crash::LastLines;
use crate::files::{self, Files};
use crate::handlers;
use crate::missing::{Asked, Missing, Part};
use crate::play::Play;
use crate::specials::Procedure;
use crate::texts::Texts;

/// On a new login the connection is still at the menu until after the mail check.
/// On a return to a waiting body it already counts as playing.
#[derive(Clone, Copy, Debug)]
pub enum Arrival {
    Enters(CharacterId),
    Reconnects(CharacterId),
}

impl Arrival {
    pub fn who(self) -> CharacterId {
        match self {
            Self::Enters(who) | Self::Reconnects(who) => who,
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
    /// Those of monsters, items, rooms and zones.
    pub programs: Rc<Programs>,
    pub memory: Memory,
    pub bans: Bans,
    pub boards: Boards,
    pub notice: Option<Ready>,
    /// What waits for each connection and comes from it.
    pub clients: BTreeMap<game::session::Id, Client>,
    /// Somebody who comes in or comes back, and what they have read since. No connection controls
    /// them until that is over: [`Outside::enter`] and [`Outside::back`].
    pub arrives: Option<(Arrival, Vec<u8>)>,
    pub absent: Absent,
    pub messages: Messages,
    /// `questinfo`
    pub has_quests: bool,
    pub missing: Asked,
    /// What has been done at least once.
    pub called: BTreeSet<Called>,
    pub last_lines: LastLines,
    /// The pulse that it is now is the last one.
    pub end: Option<End>,
    pub files: Files,
    /// What gods have not been told yet: [`Play::tells_gods`].
    pub for_gods: Vec<Vec<u8>>,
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
    /// The server's own words. Only the file has them.
    pub fn log(&self, text: &[u8]) {
        files::log(self.heart.now(), text);
    }

    /// The file has this, and all gods who want to read of errors are to read it. Who that is only the connections
    /// know, so it waits for [`Play::tells_gods`].
    pub fn all_gods_read(&mut self, text: &(impl AsRef<[u8]> + ?Sized)) {
        self.log(text.as_ref());
        self.for_gods.push(text.as_ref().to_vec());
    }

    /// The zones, and all that they take to bring something new.
    pub fn zones_and_parts(&mut self) -> (&mut Zones, Parts<'_, Generators>) {
        let parts = Parts::new(&mut self.world, &self.heart, &mut self.random);
        (&mut self.zones, parts)
    }

    /// All that something new takes.
    pub fn parts(&mut self) -> Parts<'_, Generators> {
        self.zones_and_parts().1
    }

    /// From here on there are the guilds of the two files.
    ///
    /// # Errors
    ///
    /// One of the files cannot be read. The game does not go on without what is in it, as it would
    /// write over it.
    pub fn opens_guilds(&mut self) -> Result<(), String> {
        let read = |file| self.files.guilds(file).map_err(|why| why.to_string());
        let [records, log] = [read(guilds::File::Guilds)?, read(guilds::File::Log)?];
        let records = match records {
            Some(records) => guilds::file::read(&records).map_err(|why| why.to_string())?,
            None => Vec::new(),
        };
        let log = guilds::log::read(&log.unwrap_or_default());
        let opened = self.world.open_guilds(records, log);
        opened.map_err(|why| format!("guilds.dat: {why:?}"))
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
    pub fn save_of(&mut self, name: &Name) -> Result<Option<Writable>, Unreadable> {
        let file = self.files.load(name).map_err(|why| {
            self.all_gods_read(&format!(
                "The save of {} cannot be read: {why}",
                shown(name)
            ));
            Unreadable
        })?;
        let Some(file) = file else { return Ok(None) };
        self.is_missing(Part::Readings);
        let reading = save::read(&file).map_err(|damage| {
            self.all_gods_read(&format!(
                "The save of {} is damaged: {damage:?}",
                shown(name)
            ));
            Unreadable
        })?;
        let (save, lost) = reading.accept_losses();
        for lost in lost {
            let line = format!("The save of {}: {lost}", shown(name));
            match lost.change {
                // Nobody has to do anything about it.
                save::Change::Unusual => self.log(line.as_bytes()),
                _ => self.all_gods_read(&line),
            }
        }
        Ok(Some(save))
    }

    /// Whoever has a save is known by what is in it: `boot_players` in db.player.c.
    ///
    /// # Errors
    ///
    /// Nobody can say who has one. Then everybody is known as before.
    pub fn knows_everybody(&mut self) -> io::Result<()> {
        let mut known = Known::default();
        for name in self.files.players()? {
            // The log says why one cannot be read.
            let Ok(Some(save)) = self.save_of(&name) else {
                continue;
            };
            let is = save.save().character.names.name.as_bytes();
            match is.eq_ignore_ascii_case(name.as_bytes()) {
                true => known.add(save.save()),
                false => {
                    let [has, is] = [shown(&name), String::from_utf8_lossy(is).into()];
                    self.all_gods_read(&format!("The save of {has} is that of {is}."));
                }
            }
        }
        away::everybody_is_known(&mut self.world, known);
        Ok(())
    }

    /// The file of a player has this now. If it does not for certain, this is what it has. A god's save
    /// has a copy, whatever body they act in.
    pub fn keep(&mut self, save: player::ToWrite) -> Result<Installed, InFile> {
        let is_god = save.save().character.trust > 0;
        let now = self.heart.now();
        let installed = save.install(&mut self.world, &mut self.files.of_players(now));
        let installed = match installed {
            Ok(installed) => installed,
            Err(NotInstalled { why, file, save }) => {
                let whose = FileName::of(save.save().character.names.name.as_bytes());
                let line = match (whose, why) {
                    (Some(of), save::Why::Disk(failed)) => {
                        let file = format!("players.d/{}/{}", of.letter(), of.as_str());
                        log::not_written(file, &failed)
                    }
                    (_, why) => format!("SaveChar: {why:?}"),
                };
                self.all_gods_read(&line);
                self.log(format!("The file has: {file:?}").as_bytes());
                return Err(file);
            }
        };
        if is_god && let Err(why) = self.files.copy_to_gods(&installed) {
            self.all_gods_read(&format!("The copy of a god's save: {why}"));
        }
        Ok(installed)
    }

    /// The files of a player are gone for good. None if not all of them are, and then the log says why.
    pub fn deletes(&mut self, player: &Name) -> Option<Deleted> {
        let name = FileName::of(player.as_bytes())?;
        let goes = self.files.saves_of(&name);
        let now = self.heart.now();
        let gone = away::delete(&mut self.world, &name, &mut self.files.of_players(now));
        match gone.map_err(|why| why.to_string()) {
            Ok(gone) => {
                for file in goes {
                    self.all_gods_read(&format!("Deleting {file}"));
                }
                Some(gone)
            }
            Err(why) => {
                let whose = shown(player);
                self.all_gods_read(&format!("The save of {whose} cannot be deleted: {why}"));
                None
            }
        }
    }

    /// Whoever died in this room has left this corpse: `savecorpse`.
    pub fn keeps_the_corpse(&mut self, corpse: ItemId, died_in: Option<RoomId>) {
        let short = self.world.item(corpse).map(|is| &is.short_description);
        let short = short.map(Text::as_bytes).unwrap_or_default();
        let line = [b"Saving player corpse: ", short].concat();
        self.all_gods_read(&line);
        let now = self.heart.now();
        let mut files = self.files.of_players(now);
        let kept = last_corpse::keep(&mut self.world, &mut files, corpse, died_in);
        drop(files);
        if let Err(why) = kept {
            let why = match why {
                last_corpse::NotKept::Disk(failed) => log::not_written("corpsedata.dat", &failed),
                why => format!("{why:?}"),
            };
            self.all_gods_read(&why);
            self.all_gods_read("Error in saving corpse to file!");
        }
    }

    /// The last one lies again where it lay before the start: `loadcorpse`.
    pub fn brings_back_the_corpse(&mut self) {
        self.log(b"Loading saved corpse.");
        let mut files = self.files.of_players(self.heart.now());
        let mut parts = Parts::new(&mut self.world, &self.heart, &mut self.random);
        match last_corpse::comes_back(&mut files, &mut parts) {
            Ok(None) => self.log(b"No corpse file present... corpses not loaded."),
            Ok(Some(_)) => {}
            Err(why) => self.log(format!("Error in loading corpse from file! {why}").as_bytes()),
        }
    }

    /// Its copy goes if something of it is somewhere else: `corpse_has_changed`. What is written before this
    /// has seen to that already.
    pub fn settles_the_corpse(&mut self) {
        let mut files = self.files.of_players(self.heart.now());
        last_corpse::settle_soon(&mut self.world, &mut files);
    }

    /// All of this waits for the clients from now on, if their connections are still there.
    pub fn sends(&mut self, sent: impl IntoIterator<Item = Sent>) {
        for sent in sent {
            if let Some(client) = self.clients.get_mut(&sent.to) {
                client.add(sent);
            }
        }
    }

    /// What whoever has just come has read.
    fn has_read(&mut self) -> Vec<u8> {
        self.arrives
            .take()
            .map(|(_, text)| text)
            .unwrap_or_default()
    }

    /// Whoever is gone is not idle, and nothing is kept with them.
    pub fn forgets_the_gone(&mut self) {
        self.absent.forgets_the_gone(&self.world);
        self.memory.forgets_the_gone(&self.world);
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
        if let Ok(save) = away::write(&self.world, first) {
            // If it cannot be, choice 1 of the menu finds out.
            let _ = self.keep(save);
        }
    }

    fn change(&mut self, name: &Name, change: Change<'_>) -> Result<(), InFile> {
        let Ok(Some(save)) = self.save_of(name) else {
            return Err(InFile::Last);
        };
        let changed = away::change(&self.world, save, change);
        let save = changed.map_err(|Plays| InFile::Last)?;
        self.keep(save).map(drop)
    }

    fn delete(&mut self, account: &Account) {
        let _ = self.deletes(&account.name);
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
            by: (),
        };
        let adjustments = presence::comes(&mut play, coming);
        for adjustment in adjustments {
            let lines = adjustment.lines(&shown(&name));
            if lines.is_empty() {
                self.log(format!("{}: {adjustment:?}", shown(&name)).as_bytes());
            }
            for line in lines {
                self.all_gods_read(&line);
            }
        }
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
            by: (),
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
        let saved = self.boards.add(ended, &mut self.files.boards());
        for line in self.boards.has_said() {
            self.all_gods_read(&line);
        }
        (saved == Err(NotSaved)).then(|| NotSaved::TEXT.into())
    }

    fn back(&mut self, sessions: &mut Sessions, seat: &Seat, from: Returning<'_>) -> Back {
        let Some(who) = self.body(seat.body()) else {
            return Back::default();
        };
        let mut play = Play {
            sessions,
            game: self,
            by: (),
        };
        play.game.arrives = Some((Arrival::Reconnects(who), Vec::new()));
        let host = presence::is_back(&mut play, who, from);
        idle::is_back(&mut play, who);
        Back {
            told: self.has_read(),
            host,
        }
    }

    fn logs(&mut self, sessions: &mut Sessions, entry: log::Entry<'_>) {
        let mut play = Play {
            sessions,
            game: self,
            by: (),
        };
        play.tells_gods();
        log::logs(&mut play, entry);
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

    /// The rooms of all mazes, which a map does not show.
    pub fn mazes(&self) -> BTreeSet<game::world::live::RoomId> {
        game::map::mazes(&self.world)
    }
}
