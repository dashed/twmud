//! The world with all that moves it, and what is kept for each connection. Who controls whom is not
//! here but in [`Sessions`]; both together are a [`Play`].

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::rc::Rc;

use game::actions::{Action, FileLog};
use game::bans::Bans;
use game::boards::{Boards, Ended, NotSaved};
use game::calendar::UnixTime;
use game::calendar::hour::Calendar;
use game::channels::log;
use game::client::Client;
use game::commands::{Command, Handler};
use game::gods::last_on::{Records, Visit};
use game::gods::loading::Loading;
use game::gods::messages::Messages;
use game::gods::shutdown::End;
use game::idle::{self, Absent};
use game::lightning::Lightning;
use game::newcomers::Parts;
use game::notices::Ready;
use game::player::away::{self, Deleted, Plays};
use game::player::readings::{self, Read};
use game::player::{self, NotInstalled};
use game::program::{CannotReread, Current, Memory};
use game::pulse::Heart;
use game::random::generators::Generators;
use game::random::{Chances, Random};
use game::reading::Answer;
use game::save::{self, FileName, InFile, Installed, Writable};
use game::session::{
    Account, Back, CannotLoad, Change, Entry, Hash, Help, Load, Name, Newcomer, Outside, Reader,
    Returning, Room, Salt, Seat, Sent, Sessions, Standing, Unreadable,
};
use game::telling::Telling;
use game::world::flags::PlayerFlags;
use game::world::live::{CharacterId, ItemId, Known, RoomId, Timer, World};
use game::world::number::RoomNumber;
use game::world::template::{LoadError, Notice, ProgramFile, Reloaded, TextFile};
use game::world::text::Text;
use game::zones::Zones;
use game::{auction, find, guilds, last_corpse, presence};

use crate::crash::LastLines;
use crate::files::{self, Files};
use crate::handlers;
use crate::missing::Asked;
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
    pub(crate) saves: game::pulse::recording::SaveOutcomes,
    /// By number as at boot, even if a room is later remade.
    pub mazes: BTreeSet<RoomNumber>,
    /// Deaths to tell at the end of this event, even after the prompts.
    pub deaths: BTreeSet<game::session::Id>,
    pub(crate) rooms: crate::specials::Rooms,
    pub heart: Heart<Timer>,
    pub calendar: Calendar,
    pub zones: Zones,
    pub random: Generators,
    pub lightning: Lightning,
    pub texts: Rc<Texts>,
    /// Those of monsters, items, rooms and zones.
    pub programs: Current,
    pub memory: Memory,
    pub bans: Bans,
    pub boards: Boards,
    pub stats: game::gods::stats::Stats,
    pub notice: Option<Ready>,
    /// What waits for each connection and comes from it.
    pub clients: BTreeMap<game::session::Id, Client>,
    /// Connections to which a last line must be written before the next command.
    pub(crate) last_words: Vec<game::session::Id>,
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
}

/// What a line of a player can lead to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Called {
    Command(Handler),
    /// A player typed the full registered spelling and reached its handler.
    Typed(Command),
    /// A monster reached the command from a program of either language.
    ByProgram(Command),
    Procedure(Procedure),
}

impl Called {
    /// The handlers and procedures that the server has.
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

    /// What read_player told the gods was said with the character, before the equipment.
    fn notes_adjustments(&self, name: &Name, adjustments: Vec<player::Adjustment>) {
        for adjustment in adjustments {
            if adjustment.lines(name.as_bytes()).is_empty() {
                self.log(format!("{}: {adjustment:?}", shown(name)).as_bytes());
            }
        }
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

    /// The body that a player acts with: their own, or the one that they are in.
    pub fn body(&self, name: &Name) -> Option<CharacterId> {
        let who = self.world.find_player(name)?;
        Some(self.world.body_of(who))
    }
}

impl<P> Records for Play<'_, P> {
    fn visit(&mut self, who: &Name) -> Option<Visit> {
        let file = FileName::of(who.as_bytes())?;
        let bytes = self.bytes_at(who, &file).ok()??;
        readings::look_up(self, &file, &bytes, Visit::named)
    }
}

impl<P> readings::Reports for Play<'_, P> {
    fn records(&self, entry: readings::Entry<'_>) {
        self.game.files.record(self.game.heart.now(), entry);
    }
}

impl<P> Loading for Play<'_, P> {
    fn reread_programs(&mut self, file: ProgramFile<'_>) -> Result<Vec<Vec<u8>>, CannotReread> {
        let game = &mut *self.game;
        game.programs
            .reread(&mut game.world, file, || game.files.programs())
    }

    fn reread(&mut self, file: TextFile) -> Result<Reloaded, LoadError> {
        let from = self.game.files.text(file);
        Rc::make_mut(&mut self.game.texts).reread(file, &from)
    }

    fn bring_player(
        &mut self,
        name: &Name,
        room: Option<RoomId>,
    ) -> Result<Option<CharacterId>, CannotLoad> {
        self.sessions.may_load(name)?;
        // LoadChar(READ_ALL) already reports the equipment and corrects any other name.
        let Ok(Some(save)) = self.load_save(name) else {
            return Ok(None);
        };
        // They come without rent, rest, an immediate save or a start as a beginner.
        let (zones, mut parts) = self.game.zones_and_parts();
        let (entered, waking) = player::brought(&mut parts, self.sessions, save, zones, room)?;
        self.game.notes_adjustments(name, entered.adjustments);
        if let Some(waking) = waking {
            self.go_on(waking);
        }
        Ok(Some(entered.who))
    }
}

fn collect_known<P>(play: &mut Play<'_, P>, count_saves: bool) -> io::Result<()> {
    readings::begin(play);
    let mut known = Known::default();
    let mut count = 0_usize;
    for seen in play.game.files.listed_players()? {
        let file = seen.file();
        let name = Name::saved(file.as_str().into());
        let read = play.game.files.read_listed(&seen);
        let Ok(Some(bytes)) = play.bytes_for(&name, read) else {
            continue;
        };
        let label = seen.label();
        let source = seen.source(&bytes);
        if !readings::for_list(play, &mut known, &name, &label, source, count_saves) {
            continue;
        }
        count += 1;
        if count_saves && let Ok(Some(again)) = play.bytes_at(&name, file) {
            readings::count_at_start(play, &name, file, &again);
        }
    }
    if count != 0 {
        // Only saves of this version are read.
        let version = save::VERSION;
        log::all_gods_read(play, &format!("Version {version} player files: {count}"));
    }
    away::everybody_is_known(&mut play.game.world, known);
    Ok(())
}

impl<P> Play<'_, P> {
    /// Their file, as far as it can be read.
    pub fn save_of(&mut self, name: &Name) -> Result<Option<Writable>, Unreadable> {
        self.read_save(name, Read::Character)
    }

    /// `count_save` and `UpdateCharFull` take the items without the aliases.
    pub(crate) fn counted_save(&mut self, name: &Name) -> Result<Option<Standing>, Unreadable> {
        let Some(file) = FileName::of(name.as_bytes()) else {
            return Ok(None);
        };
        let Some(bytes) = self.bytes_at(name, &file)? else {
            return Ok(None);
        };
        readings::standing(self, name, &file, &bytes)
            .map(Some)
            .map_err(|_| Unreadable)
    }

    /// The player, what they own and the aliases, as for `copy_that_counts` and a resurrection.
    pub fn whole_save(&mut self, name: &Name) -> Result<Option<Writable>, Unreadable> {
        self.read_save(name, Read::Whole)
    }

    /// Both Load Player and a payment at the menu take READ_ALL without READ_TO_LOOK.
    pub(crate) fn load_save(&mut self, name: &Name) -> Result<Option<Writable>, Unreadable> {
        self.read_save(name, Read::Load)
    }

    fn bytes_at(&mut self, name: &Name, file: &FileName) -> Result<Option<Vec<u8>>, Unreadable> {
        let now = self.game.heart.now();
        let read = away::open_player(
            &mut self.game.world,
            &mut self.game.files.of_players(now),
            file,
        );
        self.bytes_for(name, read)
    }

    fn bytes_for(
        &mut self,
        name: &Name,
        read: io::Result<Option<Vec<u8>>>,
    ) -> Result<Option<Vec<u8>>, Unreadable> {
        read.map_err(|why| {
            log::the_file_has(
                self,
                &format!("The save of {} cannot be read: {why}", shown(name)),
            );
            Unreadable
        })
    }

    fn read_save(&mut self, name: &Name, part: Read) -> Result<Option<Writable>, Unreadable> {
        let Some(file) = FileName::of(name.as_bytes()) else {
            return Ok(None);
        };
        let bytes = self.bytes_at(name, &file)?;
        let Some(bytes) = bytes else { return Ok(None) };
        let result = readings::from_file(self, name, &bytes);
        readings::after_read(self, part, result.as_ref().map_err(|_| bytes.as_slice()));
        let reading = result.map_err(|_| {
            readings::could_not_read(self, name.as_bytes());
            Unreadable
        })?;
        // from_file has already put each loss in the log.
        let (save, _) = reading.accept_losses();
        if part == Read::Equipment {
            return Ok(Some(save));
        }
        for line in player::warnings(&save.save().character) {
            log::all_gods_read(self, &line);
        }
        readings::after_character(self, part, &save);
        // LoadChar takes the name from the file before this save can be used at the menu.
        let (save, other) = save.out_of(name);
        if let Some(other) = other {
            readings::other_name(self, &file, other.as_bytes());
        }
        Ok(Some(save))
    }

    /// Whoever has a save is known by what is in it: `boot_players` in db.player.c.
    ///
    /// # Errors
    ///
    /// Nobody can say who has one. Then everybody is known as before.
    pub fn knows_everybody(&mut self) -> io::Result<()> {
        collect_known(self, false)
    }

    pub(crate) fn first_lists(
        &mut self,
        options: &crate::options::Options<impl Sized>,
    ) -> io::Result<()> {
        collect_known(self, options.count_saves)
    }

    /// The file of a player has this now. If it does not for certain, this is what it has. A god's save
    /// has a copy, whatever body they act in.
    pub fn keep_save(&mut self, save: player::ToWrite) -> Result<Installed, InFile> {
        let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
        let away = self.game.world.find_player(&name).is_none();
        let result = self.install_save(save);
        // SaveUnplayedChar has the file counted again even after a failure. The world
        // already knows the numbers. Read the notices from the file now in place.
        if away {
            let _ = self.counted_save(&name);
        }
        result
    }

    fn install_save(&mut self, save: player::ToWrite) -> Result<Installed, InFile> {
        let is_god = save.of_a_god();
        let now = self.game.heart.now();
        let installed = save.install(&mut self.game.world, &mut self.game.files.of_players(now));
        self.game
            .saves
            .record_save_outcome(installed.as_ref().err().map(|miss| miss.file));
        let installed = match installed {
            Ok(installed) => installed,
            Err(report) => {
                let NotInstalled {
                    ref save,
                    ref why,
                    file,
                } = report;
                let whose = FileName::of(save.save().character.names.name.as_bytes());
                let line = match (whose, why) {
                    (Some(of), save::Why::Disk(failed)) => {
                        log::not_written(files::player_file(&of), failed)
                    }
                    (_, why) => format!("SaveChar: {why:?}"),
                };
                log::all_gods_read(self, &line);
                self.game.log(format!("The file has: {file:?}").as_bytes());
                self.game.files.unconfirmed_save(report);
                return Err(file);
            }
        };
        if is_god && let Err(why) = self.game.files.copy_to_gods(&installed) {
            log::all_gods_read(self, &why);
        }
        Ok(installed)
    }

    /// DelChar reports the files only after everybody has seen the player go.
    pub fn delete_files(
        &mut self,
        player: &Name,
        trust: i32,
        leave: impl FnOnce(&mut Self, Deleted),
    ) -> bool {
        let Some(name) = FileName::of(player.as_bytes()) else {
            return false;
        };
        let now = self.game.heart.now();
        let mut disk = self.game.files.of_players(now);
        let gone = away::delete(&mut self.game.world, &name, &mut disk);
        let files = disk.removed(trust > 0);
        match gone.map_err(|why| why.to_string()) {
            Ok(gone) => {
                leave(self, gone);
                for (file, existed) in files {
                    let result = if existed {
                        "Deleting"
                    } else {
                        "Could not delete"
                    };
                    log::all_gods_read(self, &format!("{result} {file}"));
                }
                true
            }
            Err(why) => {
                let whose = shown(player);
                log::all_gods_read(
                    self,
                    &format!("The save of {whose} cannot be deleted: {why}"),
                );
                false
            }
        }
    }

    /// Whoever died in this room has left this corpse: `savecorpse`.
    pub fn keeps_the_corpse(&mut self, who: CharacterId, corpse: ItemId, died_in: Option<RoomId>) {
        let short = self.game.world.item(corpse).map(|is| &is.short_description);
        let short = short.map(Text::as_bytes).unwrap_or_default();
        let line = [b"Saving player corpse: ", short].concat();
        log::all_gods_read(self, &line);
        let now = self.game.heart.now();
        let mut files = self.game.files.of_players(now);
        let kept = last_corpse::keep(&mut self.game.world, &mut files, Some(who), corpse, died_in);
        drop(files);
        if let Err(why) = kept {
            let why = match why {
                last_corpse::NotKept::Disk(failed) => log::not_written("corpsedata.dat", &failed),
                why => format!("{why:?}"),
            };
            log::all_gods_read(self, &why);
            log::all_gods_read(self, "Error in saving corpse to file!");
        }
    }
}

impl Game {
    /// The last one lies again where it lay before the start: `loadcorpse`.
    pub fn brings_back_the_corpse(&mut self) {
        self.log(b"Loading saved corpse.");
        let mut files = self.files.of_players(self.heart.now());
        let mut parts = Parts::new(&mut self.world, &self.heart, &mut self.random);
        let mut notices = Vec::new();
        let back = last_corpse::comes_back(&mut files, &mut parts, &mut notices);
        for line in notices {
            self.log(&line);
        }
        match back {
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
            let to = sent.to;
            if self
                .clients
                .get_mut(&to)
                .is_some_and(|client| client.add(sent))
            {
                self.last_words.push(to);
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
    fn current_text(&self, on: &game::session::Surface) -> Option<&[u8]> {
        on.text(&self.world)
    }

    fn keeps_text(&mut self, by: &Name, on: &game::session::Surface, text: Vec<u8>) -> bool {
        let who = self.body(by);
        on.put(&mut self.world, who, text)
    }

    fn load(&mut self, sessions: &mut Sessions, name: &Name) -> Load {
        match self.play(sessions).save_of(name) {
            Ok(None) => Load::Nobody,
            Ok(Some(save)) => Load::Found(player::at_menu(&mut self.world, save.save())),
            Err(Unreadable) => Load::Unreadable,
        }
    }

    fn create(&mut self, sessions: &mut Sessions, newcomer: &Newcomer, host: &[u8]) {
        let first = player::first(newcomer, host, self.heart.now());
        if let Ok(save) = away::create(&self.world, first) {
            // If it cannot be, choice 1 of the menu finds out.
            // CON_AUTH uses SaveChar. There is no old file to recount here.
            let _ = self.play(sessions).install_save(save);
        }
    }

    fn change(
        &mut self,
        sessions: &mut Sessions,
        name: &Name,
        change: Change<'_>,
    ) -> Result<(), InFile> {
        let Ok(Some(save)) = self.play(sessions).whole_save(name) else {
            return Err(InFile::Last);
        };
        let changed = away::change(&self.world, save, change);
        let save = changed.map_err(|Plays| InFile::Last)?;
        self.play(sessions).keep_save(save).map(drop)
    }

    fn delete(&mut self, sessions: &mut Sessions, account: &Account) {
        self.play(sessions)
            .delete_files(&account.name, account.trust, |_, _| {});
    }

    fn saved_standing(&mut self, sessions: &mut Sessions, name: &Name) -> Option<Standing> {
        // UpdateCharFull counts the equipment from the file, even for one who plays.
        self.play(sessions).counted_save(name).ok()?
    }

    fn crypt(&mut self, typed: &[u8], salt: Salt) -> Option<Hash> {
        Hash::of(&machine::crypt(typed, salt.as_bytes())?)
    }

    fn now(&mut self) -> UnixTime {
        self.heart.now()
    }

    fn weekday_hour(&mut self, time: UnixTime) -> Option<(u8, u8)> {
        machine::weekday_hour(time.0)
    }

    fn ctime(&mut self, time: UnixTime) -> Vec<u8> {
        machine::ctime(time.0)
    }

    fn is_monster(&mut self, name: &Name) -> bool {
        find::in_index(self.world.monster_kinds(), name.as_bytes()).is_some()
    }

    fn is_room(&mut self, room: Room) -> bool {
        self.world.find_room(RoomNumber(room.0)).is_some()
    }

    fn help(&mut self, sessions: &mut Sessions, topic: &[u8]) -> Help {
        match self.texts.help.answer(topic) {
            Answer::Long(text) => Help::Long(text),
            Answer::Short(text) => Help::Short(text.into()),
            Answer::Unknown(text, topic) => {
                self.play(sessions).file_log(Action::Unknown(topic));
                Help::Short(text.into())
            }
        }
    }

    fn writer_help(&mut self, sessions: &mut Sessions, body: &Name, topic: &[u8]) -> Option<Help> {
        let who = self.body(body)?;
        let mut play = self.play(sessions);
        let texts = play.texts();
        play.tell(who, "\n\r");
        texts.help.show(&mut play, who, topic);
        None
    }

    fn reader(&mut self, body: &Name) -> Reader {
        player::reader(self.flags_of(body))
    }

    fn enter(&mut self, sessions: &mut Sessions, entry: Entry<'_>) -> Result<Vec<u8>, Unreadable> {
        let Entry {
            arrival,
            sees_colors,
            room,
            from,
            host,
        } = entry;
        let name = arrival.body().clone();
        let save = self
            .play(sessions)
            .read_save(&name, Read::Equipment)?
            .ok_or(Unreadable)?;
        let coming = presence::Coming {
            arrival,
            room: self.world.find_room_or_void(RoomNumber(room.0)),
            save,
            from,
            host,
            sees_colors,
        };
        let mut play = self.play(sessions);
        let adjustments = presence::comes(&mut play, coming);
        play.game.notes_adjustments(&name, adjustments);
        Ok(self.has_read())
    }

    fn is_denied(&mut self, name: &Name) -> bool {
        let Some(player) = self.world.find_player(name) else {
            return false;
        };
        // A god may have borrowed a monster. It has its own flags.
        self.world.has_chosen(player, PlayerFlags::DENY)
            || self
                .world
                .has_chosen(self.world.body_of(player), PlayerFlags::DENY)
    }

    fn lost_link(&mut self, sessions: &mut Sessions, seat: &Seat, taken_over: bool) {
        let Some(who) = self.body(seat.body()) else {
            return;
        };
        let why = match taken_over {
            true => presence::Lost::TakenOver,
            false => presence::Lost::Link,
        };
        let mut play = self.play(sessions);
        presence::loses_the_link(&mut play, who, why);
    }

    fn left_the_menu(&mut self, sessions: &mut Sessions, player: &Name) {
        auction::is_gone(&mut self.play(sessions), player);
    }

    fn written(&mut self, notice: Notice, text: Vec<u8>) {
        self.notice = Ready::of(notice, text);
    }

    fn today(&mut self, for_gods: bool) -> Vec<u8> {
        self.texts.today(for_gods).as_bytes().to_vec()
    }

    fn posted(&mut self, sessions: &mut Sessions, ended: Ended) -> Option<Vec<u8>> {
        let saved = self.boards.add(ended, &mut self.files.boards());
        let mut play = self.play(sessions);
        let saved = saved.report(|line| log::all_gods_read(&mut play, &line));
        (saved == Err(NotSaved)).then(|| NotSaved::TEXT.into())
    }

    fn back(&mut self, sessions: &mut Sessions, seat: &Seat, from: Returning<'_>) -> Back {
        let Some(who) = self.body(seat.body()) else {
            return Back::default();
        };
        let mut play = self.play(sessions);
        play.game.arrives = Some((Arrival::Reconnects(who), Vec::new()));
        let host = presence::is_back(&mut play, who, from);
        // Keep listening to this body. What happens when they enter a
        // room comes after their pages and previous connection.
        let told = play
            .game
            .arrives
            .as_mut()
            .map(|(_, text)| std::mem::take(text))
            .unwrap_or_default();
        idle::is_back(&mut play, who);
        Back {
            told,
            host,
            entered: self.has_read(),
        }
    }

    fn logs(&mut self, sessions: &mut Sessions, entry: log::Entry<'_>) {
        log::logs(&mut self.play(sessions), entry);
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
}
