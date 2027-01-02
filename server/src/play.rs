//! The game as its parts see it: everything that one of them asks for about anybody is answered
//! here, from the world and from the connections. This is the one type that has all of these traits.

use std::io;
use std::rc::Rc;

use game::auction::{self, Auctioning};
use game::bans::Bans;
use game::boards::{BoardNumber, Boarding, Boards, Draft, Shelf};
use game::calendar::hour::Calendar;
use game::calendar::weather::{Sky, it_rains};
use game::calendar::{Clock, Dates, Sunlight, UnixTime};
use game::carrying::Handling;
use game::channels::Listening;
use game::channels::log::{LogLine, all_gods_read, nolog, the_file_has};
use game::commands::{CommandNumber, Whose, ask_specials};
use game::fight::{self, Fate, Means};
use game::giving::Gift;
use game::gods::admission::Doorkeeping;
use game::gods::building::{Drawings, Editing, Leaf, Reading, Replaced, RoomText, Source, Zoning};
use game::gods::messages::{self, Messages, Paging};
use game::gods::setting::Setting;
use game::gods::shutdown::{self, Ending};
use game::gods::strings;
use game::idle::{self, Absent};
use game::leaving::Leaver;
use game::looking::{self, Eyes};
use game::mail::{self, Letters, Mailing};
use game::moment::{LastWords, Moment, WhileDying};
use game::monsters::Procedure;
use game::monsters::{abilities, procedures};
use game::movement::come_into;
use game::notes::{End, Line, Note, Notes};
use game::notices::{Publishing, Ready};
use game::player::away::Deleted;
use game::player::renaming::Request;
use game::player::saving;
use game::player::{self, ToWrite};
use game::program;
use game::program::Handled;
use game::pulse::Heart;
use game::random::{Chances, Random};
use game::save::{InFile, Installed, Writable};
use game::session::{
    Account, Id, Name, NotRenamed, Outside, Pager, Rank, Reader, Sent, Sessions, Standing, Surface,
};
use game::sight::View;
use game::skills::{Played, Skill};
use game::spells::working::Magic;
use game::spells::{due, together, traps};
use game::telling::{Act, Attention, Connections, Noticed, Pages, Stage, Target, Telling, To};
use game::who::Crowd;
use game::world::live::{CharacterId, Feeling, Gone, Here, ItemId, Kind, RoomId, Timer, World};
use game::world::number::{Direction, RoomNumber, ZoneNumber};
use game::world::template::{Notice, Trigger};
use game::zones::{Event, Going, Sweeps, reset, sweep};
use game::{
    carrying, decay, feelings, following, giving, hunt, leaving, monsters, movement,
    newcomers::{Making, Parts},
    presence, recovery, sounds, speech,
};
use machine::install::rename::Answer;
use rules::install::Disk;

use crate::acting::Acting;
use crate::game::{Arrival, Game};
use crate::texts::Texts;

/// Both halves of what there is. Whoever has them makes one of these for as long as something is
/// done.
///
/// `by` is who does it, for the line of a character. Where there is none, there is nothing in it, and
/// what asks for a [`Played`] does not compile.
pub struct Play<'a, P = ()> {
    pub sessions: &'a mut Sessions,
    pub game: &'a mut Game,
    pub(crate) last_words: LastWords<'a, CharacterId>,
    /// Only while the monster runs its own death program. A visitor can
    /// return or cast a spell before it ends.
    speaker: Option<&'a WhileDying<'a>>,
    by: P,
}

/// Who does a line, and whose it is.
pub struct Doer {
    who: CharacterId,
    whose: Whose,
}

impl Game {
    pub fn play<'a>(&'a mut self, sessions: &'a mut Sessions) -> Play<'a> {
        Play {
            sessions,
            game: self,
            last_words: LastWords::NONE,
            speaker: None,
            by: (),
        }
    }
}

impl<P> Play<'_, P> {
    /// Last words are heard only during this death and whatever it starts.
    pub(crate) fn during_death<'a>(&'a mut self, during: &'a WhileDying<'_>) -> Play<'a> {
        let last_words = self.last_words.inside(&self.game.world, during);
        Play {
            sessions: self.sessions,
            game: self.game,
            last_words,
            speaker: None,
            by: (),
        }
    }

    pub(crate) fn death_program<'a>(&'a mut self, during: &'a WhileDying<'_>) -> Play<'a> {
        let mut play = self.during_death(during);
        play.speaker = Some(during);
        play
    }

    /// Carry out one action in this body, whoever controls it.
    pub fn playing_as(&mut self, who: CharacterId, whose: Whose) -> Play<'_, Doer> {
        Play {
            sessions: self.sessions,
            game: self.game,
            last_words: self.last_words,
            speaker: self.speaker,
            by: Doer { who, whose },
        }
    }

    /// They stay as the server has read them, whatever happens meanwhile.
    pub fn texts(&self) -> Rc<Texts> {
        Rc::clone(&self.game.texts)
    }

    /// The name by which a connection controls whoever is in this body.
    fn player_in(&self, body: CharacterId) -> Option<&Name> {
        let world = &self.game.world;
        let own = world.player_in(body)?;
        Some(world.character(own)?.login()?.name())
    }

    /// The sessions do this for whoever controls this body, if somebody does, and what comes of it is sent.
    fn asks_session_of(
        &mut self,
        body: CharacterId,
        does: impl FnOnce(&mut Sessions, &Name, &mut Game) -> Option<Sent>,
    ) {
        let Some(name) = self.player_in(body).cloned() else {
            return;
        };
        let sent = does(self.sessions, &name, self.game);
        self.game.sends(sent);
    }

    /// The connection of whoever acts in this body. An own body that waits has none.
    fn connection(&self, body: CharacterId) -> Option<Id> {
        self.sessions.controller(self.player_in(body)?)
    }

    /// The character can still be here at the end of the pulse or
    /// already at the menu. Tell of the place where they died now.
    pub(crate) fn announces_death(&mut self, who: CharacterId) {
        let Some(id) = self.connection(who) else {
            return;
        };
        if !self.sessions.terminal(id).is_some_and(|one| one.enabled()) {
            return;
        }
        let Some(death) = game::client::panels::death(self, who) else {
            return;
        };
        let client = self.game.clients.get_mut(&id);
        if let Some((client, terminal)) = client.zip(self.sessions.terminal(id)) {
            client.died(terminal, death);
            self.game.deaths.insert(id);
        }
    }

    fn arrives(&self, who: CharacterId) -> bool {
        let arrives = self.game.arrives.as_ref();
        arrives.is_some_and(|(one, _)| one.who() == who)
    }

    fn reader(&self, who: CharacterId) -> Reader {
        player::reader(self.game.world.chosen(who))
    }

    /// Whoever has something to wait for gets no command until then. The loop asks for it before it
    /// asks anybody for the next one.
    pub fn delays(&mut self) {
        for (who, pulses) in self.game.world.takes_delays() {
            let client = self
                .connection(who)
                .and_then(|id| self.game.clients.get_mut(&id));
            if let Some(client) = client {
                client.wait(pulses.cast_signed());
            }
        }
    }

    // ---- Zones ----

    /// A player without a connection does not count. Somebody writing does.
    fn zone_is_empty(&self, zone: ZoneNumber) -> bool {
        let mut players = self.game.world.players_in(zone);
        !players.any(|who| self.attention(who) != Attention::Away)
    }

    /// All that has begun in the zones is done, up to its end.
    pub fn go_on(&mut self, going: Going) {
        loop {
            let (zones, mut parts) = self.game.zones_and_parts();
            match zones.advance(&going, &mut parts) {
                None => return,
                Some(Event::Reset(event)) => self.is_reset(event),
                Some(Event::Sweep(event)) => self.is_swept(event),
            }
        }
    }

    fn is_reset(&mut self, event: reset::Event) {
        match event {
            reset::Event::Begins(..) | reset::Event::Made(_) | reset::Event::Worn { .. } => {}
            reset::Event::Arrived(_, entered) => {
                self.arrived(entered);
            }
            reset::Event::Follows { follower, leader } => {
                following::is_seen_to_follow(self, follower, leader);
            }
            reset::Event::Zapped { who, item } => {
                let read = "You are zapped by $p and instantly drop it.";
                self.act(&Act::new(read, who).with(item), To::Actor);
                let read = "$n is zapped by $p and instantly drops it.";
                self.act(&Act::new(read, who).with(item), To::Room);
            }
            reset::Event::Complaint(complaint) => all_gods_read(self, &complaint.to_string()),
        }
    }

    fn is_swept(&mut self, event: sweep::Event) {
        match event {
            sweep::Event::Cleans(room) => self.tell_room(room, "The world is cleaner.\n\r", &[]),
            sweep::Event::Ends(who) => {
                // Whoever is dead already leaves with their death.
                let _ = leaving::leaves(self, Leaver::Monster(who));
            }
            sweep::Event::Removes(item) => {
                self.game.world.remove_item(item);
            }
            sweep::Event::Banishes(who) => {
                nolog(self, "Zone swapped with pc present -- linkdead?");
                if let Some(void) = self.game.world.find_room(RoomNumber::VOID) {
                    all_gods_read(self, "clean_one_room: Sending character to the void");
                    // Entering takes them out of the old room only if it succeeds.
                    let _ = come_into(self, who, void);
                }
            }
        }
    }

    // ---- What was waiting for its time ----

    pub fn is_due(&mut self, timer: Timer) {
        match timer {
            Timer::Zone(waiting) => {
                let zone = waiting.zone();
                let empty = self.zone_is_empty(zone);
                let (zones, mut parts) = self.game.zones_and_parts();
                let going = zones.due(waiting, empty, &mut parts);
                self.go_on(going);
            }
            Timer::Sound(sounding) => {
                let Game { world, random, .. } = &mut *self.game;
                for heard in sounds::due(sounding, world, random) {
                    self.tell(heard.by, heard.text.as_slice());
                }
            }
            Timer::Decay(item) => game::decay::due(item, self),
            Timer::Effect(timer) => due::goes_off(self, timer),
            Timer::Menu(timer) => match self.sessions.menu_hour(&mut self.game.world, timer) {
                Some(Ok(sent)) => self.game.sends([sent]),
                Some(Err(missing)) => all_gods_read(self, &missing.to_string()),
                None => {}
            },
            Timer::Room(timer) => movement::carries_on(self, timer),
            Timer::Rite(rite) => {
                if let Some(beat) = together::goes_on(self, rite) {
                    beat.goes_on(self);
                }
            }
            Timer::Shutdown(next) => shutdown::is_due(self, next),
        }
    }
}

// ---- What is so ----

impl<P> View for Play<'_, P> {
    fn world(&self) -> &World {
        &self.game.world
    }

    /// The server once made all rooms outdoors dark at night, and has that switched off:
    /// `switch_light` in weather.c.
    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl<P> game::map::Survey for Play<'_, P> {
    fn mazes(&self) -> &std::collections::BTreeSet<RoomNumber> {
        &self.game.mazes
    }

    fn weather_report(&self) -> game::calendar::weather::Report {
        self.game.calendar.report()
    }
}

impl<P> game::actions::FileLog for Play<'_, P> {
    fn file_log(&mut self, action: game::actions::Action<'_>) {
        if let Some(line) = action.line(self.world())
            && self
                .game
                .files
                .action(self.game.heart.now(), &line)
                .is_err()
        {
            let text = format!(
                "Error in fil_log! Couldn't open filepointer to {}",
                line.file()
            );
            all_gods_read(self, &text);
        }
    }
}

impl<P> Connections for Play<'_, P> {
    fn last_words(&self) -> LastWords<'_, CharacterId> {
        self.last_words
    }

    fn attention(&self, who: CharacterId) -> Attention {
        if self.arrives(who) {
            return Attention::Reads;
        }
        if self.connection(who).is_none() {
            return Attention::Away;
        }
        let name = self.player_in(who);
        match name.is_some_and(|name| self.sessions.is_writing(name, self.game)) {
            true => Attention::Writes,
            false => Attention::Reads,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let bodies = self.sessions.bodies().into_iter();
        let mut played: Vec<(Id, &Name)> =
            bodies.filter_map(|(name, id)| Some((id?, name))).collect();
        played.sort_by_key(|(played, _)| std::cmp::Reverse(*played));
        let back = match &self.game.arrives {
            Some((Arrival::Reconnects(who), _)) => Some(*who),
            _ => None,
        };
        let played = played
            .into_iter()
            .filter_map(|(_, name)| self.game.body(name));
        back.into_iter().chain(played).collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        if let Some((one, read)) = &mut self.game.arrives
            && one.who() == who
        {
            return read.extend_from_slice(text);
        }
        let Some(id) = self.connection(who) else {
            return;
        };
        let stopped = self.sessions.nothing_left(id, self.game);
        self.game.sends(stopped);
        if let Some(client) = self.game.clients.get_mut(&id) {
            client.tell(text);
        }
    }

    fn watches(&self, who: CharacterId) -> bool {
        let Some(number) = self.game.world.numbered_monster(who) else {
            return false;
        };
        self.programs().old().has(number, Trigger::Act)
    }

    fn noticed(&mut self, who: CharacterId, what: Noticed) {
        let act = program::Act {
            actor: Some(what.actor),
            text: what.text,
            item: what.item,
            target: what.other.map(|other| match other {
                Target::Character(who) => program::Target::Character(who),
                Target::Item(item) => program::Target::Item(item),
            }),
        };
        let programs = self.programs();
        programs.old().saw(self, &mut Moment::begins(), who, act);
    }

    fn keep(&mut self, line: LogLine<'_>) {
        self.game.log(line.text());
    }
}

impl<P> Pages for Play<'_, P> {
    fn page(&mut self, who: CharacterId, text: &[u8]) {
        let reader = self.reader(who);
        if self.arrives(who) {
            // There is nobody yet who could turn a page.
            let (page, _) = Pager::show(text.to_vec(), reader);
            return self.send(who, &page);
        }
        self.asks_session_of(who, |sessions, name, _| {
            sessions.read(name, text.to_vec(), reader)
        });
    }
}

impl<P> Chances for Play<'_, P> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.game.random
    }
}

impl<P> Stage for Play<'_, P> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.game.world
    }
}

impl<P> Making for Play<'_, P> {
    fn parts(&mut self) -> Parts<'_, impl Random> {
        self.game.parts()
    }
}

impl<P> Editing for Play<'_, P> {
    fn writes_in_room(&mut self, who: CharacterId, on: RoomText) {
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        let sent = self.sessions.write_in_room(&name, on, self.game);
        self.game.sends(sent);
    }

    fn stops_writing_in(&mut self, what: &Replaced) {
        self.game.sends(self.sessions.stop_room_writing(what));
    }
}

impl<P> Reading for Play<'_, P> {
    fn rooms_in(&mut self, source: &Source) -> Option<Vec<u8>> {
        match self.game.files.read_rooms(source) {
            Ok(bytes) => Some(bytes),
            Err(why) if why.kind() == io::ErrorKind::NotFound => None,
            Err(why) => {
                self.game
                    .log(format!("Cannot read room file: {why}").as_bytes());
                None
            }
        }
    }
}

impl<P> Drawings for Play<'_, P> {
    fn writes_zone(&mut self, file: &Leaf, bytes: &[u8]) -> bool {
        if let Err(why) = self.game.files.write_zone(file, bytes) {
            self.game
                .log(format!("Cannot write zone file: {why}").as_bytes());
            return false;
        }
        true
    }

    fn writes_rooms(&mut self, file: &Leaf, bytes: &[u8]) -> bool {
        if let Err(why) = self.game.files.write_rooms(file, bytes) {
            self.game
                .log(format!("Cannot write room file: {why}").as_bytes());
            return false;
        }
        true
    }
}

impl<P> Zoning for Play<'_, P> {
    fn reset_zone(&mut self, zone: ZoneNumber) {
        let (zones, mut parts) = self.game.zones_and_parts();
        let going = zones.reset(zone, &mut parts);
        self.go_on(going);
    }

    fn sweep_zone(&mut self, zone: ZoneNumber) -> bool {
        let empty = self.zone_is_empty(zone);
        let Game { zones, world, .. } = &mut *self.game;
        let Some(going) = zones.sweep(zone, empty, world) else {
            return false;
        };
        self.go_on(going);
        true
    }
}

impl<P> Sweeps for Play<'_, P> {
    fn wake(&mut self, zone: ZoneNumber) {
        let _ = self.as_it_wakes(zone, |_| ());
    }

    fn as_it_wakes<T>(
        &mut self,
        zone: ZoneNumber,
        leaves: impl FnOnce(&mut Self) -> T,
    ) -> Option<T> {
        let (zones, mut parts) = self.game.zones_and_parts();
        let reset = zones.visit(zone, &mut parts);
        let ready = leaves(self);
        if let Some(going) = reset {
            self.go_on(going);
        }
        Some(ready)
    }
}

impl<P> Clock for Play<'_, P> {
    fn now(&self) -> UnixTime {
        self.game.heart.now()
    }
}

impl<P> Dates for Play<'_, P> {
    fn ctime(&self, time: UnixTime) -> Vec<u8> {
        machine::ctime(time.0)
    }
}

impl<P> Eyes for Play<'_, P> {
    fn follow_trail(&mut self, who: CharacterId) {
        hunt::look_for_the_trail(self, who);
    }
}

// ---- Speaking ----

impl<P> Crowd for Play<'_, P> {
    fn idle(&self, who: CharacterId) -> i32 {
        self.game.world.hours_idle(who)
    }
}

impl<P> Listening for Play<'_, P> {
    fn has_quests(&self) -> bool {
        self.game.has_quests
    }

    fn set_quests(&mut self, on: bool) {
        self.game.has_quests = on;
    }
}

impl<P> speech::Speaking for Play<'_, P> {
    fn overhear(&mut self, speaker: CharacterId, words: &[u8]) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs.old().speech(self, moment, speaker, words);
        programs.speech(self, moment, speaker, words);
        programs.speech_in_room(self, moment, speaker, words);
    }

    fn write_on(&mut self, who: CharacterId, paper: ItemId) {
        strings::Scene::begins(self, who, Surface::paper(paper), speech::LONGEST_NOTE);
    }
}

impl<P> strings::Scene for Play<'_, P> {
    fn begins(&mut self, who: CharacterId, on: Surface, most: usize) {
        self.asks_session_of(who, |sessions, name, game| {
            sessions.write(name, on, most, game)
        });
    }

    fn renaming(&mut self, to: CharacterId, text: &[u8]) -> Result<(), NotRenamed<String>> {
        if self
            .game
            .world
            .name_of(to)
            .and_then(game::save::FileName::of)
            .is_some_and(|name| game::last_corpse::transfer::deferred(&self.game.world, &name))
        {
            return Err(NotRenamed::Files(
                "An earlier death has not been saved.".into(),
            ));
        }
        let request = Request::check(&self.game.world, self.sessions, to, text, |file| {
            if game::last_corpse::transfer::deferred(&self.game.world, file) {
                return Ok(true);
            }
            // PlayerFileExists only offers a name known to be free.
            let used = match self.game.files.has_player_file(file) {
                Ok(used) => used,
                Err(why) => {
                    self.game
                        .log(format!("Cannot check player file: {why}").as_bytes());
                    true
                }
            };
            Ok(used)
        })?;
        let paid = request.pay(self);
        let god = self
            .game
            .world
            .player_of(to)
            .is_some_and(|p| p.rank.trust > 0);
        let now = self.game.heart.now();
        let Game { world, files, .. } = self.game;
        let mut recovered = None;
        let result = paid.change(world, self.sessions, |old, new| {
            match files.move_name(to, old, new, god, now) {
                Ok(Answer::Taken) => Err(NotRenamed::Taken),
                Ok(Answer::Changed(warning)) => {
                    recovered = warning;
                    Ok(())
                }
                Ok(Answer::Kept(why)) => {
                    let from = crate::files::player_file(old);
                    let to = crate::files::player_file(new);
                    let line = game::channels::log::not_renamed(from, to, &why);
                    Err(NotRenamed::Files(line))
                }
                // Do not allow another command or save of either name.
                Err(why) => Err(NotRenamed::Unsettled(format!(
                    "Name change needs recovery: {why:?}"
                ))),
            }
        });
        files.name_result(&result);
        if let Err(NotRenamed::Unsettled(why)) = &result {
            self.game.log(why.as_bytes());
            return result;
        }
        result?;
        if let Some(why) = recovered {
            self.game
                .log(format!("Finished a name change after: {why}").as_bytes());
        }
        self.sessions.tells_of_addresses(self.game);
        Ok(())
    }
}

impl<P> game::gods::purging::Scene for Play<'_, P> {
    fn leaves_the_auction(&mut self, who: CharacterId) {
        presence::Scene::leaves_the_auction(self, who);
    }

    fn purged(&mut self, _: CharacterId, player: &Name) {
        let sent = self.sessions.purged(player, self.game);
        auction::is_gone(self, player);
        let _ = self.counted_save(player);
        self.game.sends(sent);
    }
}

impl<P> Doorkeeping for Play<'_, P> {
    fn sessions(&mut self) -> &mut Sessions {
        self.sessions
    }

    fn sends(&mut self, sent: impl IntoIterator<Item = Sent>) {
        self.game.sends(sent);
    }

    fn turns_out(&mut self, who: CharacterId, word: &[u8]) {
        self.asks_session_of(who, |sessions, name, game| {
            sessions.turn_out(name, word, game)
        });
    }

    fn closes(&mut self, connection: Id) {
        let sent = self.sessions.close(connection, self.game);
        self.game.sends([sent]);
    }

    fn outside(&mut self) -> (&mut Sessions, &mut impl Outside) {
        (self.sessions, self.game)
    }

    fn deletes(
        &mut self,
        player: &Name,
        trust: i32,
        gone: impl FnOnce(&mut Self, Deleted),
    ) -> bool {
        // The player is still in the world. In do_zap, extract_char counts
        // their last save before DelChar removes it. At the menu nobody leaves.
        let _ = self.counted_save(player);
        let deleted = self.delete_files(player, trust, gone);
        if deleted {
            self.sessions.was_deleted(player, self.game);
        }
        deleted
    }

    fn bans(&self) -> &Bans {
        &self.game.bans
    }

    fn keeps(&mut self, bans: Bans) -> bool {
        if let Err(not) = self.game.files.write_bans(&bans) {
            all_gods_read(self, &not.why);
            if !not.is_there {
                return false;
            }
        }
        self.game.bans = bans;
        true
    }
}

impl<P> following::Obeying for Play<'_, P> {
    fn does(&mut self, who: CharacterId, line: &[u8], whose: Whose) {
        Acting::of(self, who, whose).does(line);
    }
}

impl<P> Boarding for Play<'_, P> {
    fn boards(&mut self) -> (&mut Boards, impl Shelf) {
        let Game { boards, files, .. } = &mut *self.game;
        (boards, files.boards())
    }

    fn is_written_on(&self, board: BoardNumber) -> bool {
        self.sessions.writes_on(board)
    }

    fn begins(&mut self, who: CharacterId, draft: Draft) {
        self.asks_session_of(who, |sessions, name, game| {
            // The board has asked whether somebody else writes on it.
            sessions.write_on_board(name, draft, game).ok().flatten()
        });
    }

    fn clock(&mut self) -> Vec<u8> {
        machine::ctime(self.game.heart.now().0)
    }
}

impl<P> Publishing for Play<'_, P> {
    type Error = io::Error;

    fn ready(&mut self) -> &mut Option<Ready> {
        &mut self.game.notice
    }

    fn is_written(&self) -> bool {
        self.sessions.writes_a_notice()
    }

    fn begins(&mut self, who: CharacterId, notice: Notice) {
        self.asks_session_of(who, |sessions, name, game| {
            sessions.write_notice(name, notice, game)
        });
    }

    fn disk(&mut self, notice: Notice) -> impl Disk<Error = io::Error> {
        self.game.files.notice(notice)
    }

    fn shows(&mut self, notice: Notice, file: &[u8]) {
        Rc::make_mut(&mut self.game.texts)
            .writings
            .publish(notice, file);
    }
}

// ---- Going ----

impl<P> movement::Arrives for Play<'_, P> {
    fn look(&mut self, who: CharacterId) {
        looking::look(self, who, b"");
    }

    fn die(&mut self, who: CharacterId) {
        let now = self.game.heart.now();
        fight::dies_in_a_trap(self, who, now);
    }
}

impl<P> movement::Scene for Play<'_, P> {
    fn special(&mut self, who: CharacterId, direction: Direction) -> bool {
        let number = CommandNumber::from(direction);
        self.game.files.reserved_player().is_some()
            || ask_specials(&mut Acting::of(self, who, Whose::HANDED_ON), number, b"").is_some()
    }

    fn trap(&mut self, who: CharacterId, direction: Direction) -> bool {
        traps::across(self, who, direction)
    }

    fn stumble(&mut self) -> Direction {
        let number = self.game.random.number_range(1, 4);
        Direction::from_number(i64::from(number) - 1).unwrap_or(Direction::North)
    }

    fn run_entry(&mut self, who: CharacterId) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs.old().entry(self, moment, who);
        programs.entry(self, moment, who);
    }

    fn run_greetings(&mut self, who: CharacterId) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        let greeting = self.speaker;
        programs.old().greet(self, moment, who, greeting);
        programs.greet(self, moment, who, greeting);
    }
}

// ---- Things ----

impl<P> carrying::Scene for Play<'_, P> {}

impl<P> Handling for Play<'_, P> {
    fn springs(&mut self, who: CharacterId, item: ItemId) -> bool {
        traps::taking(self, who, item)
    }

    fn handled(&mut self, who: CharacterId, item: ItemId, how: Handled) {
        let programs = self.programs();
        programs.handled(self, &mut Moment::begins(), how, item, who);
    }
}

impl<P> giving::Scene for Play<'_, P> {
    fn has_got(&mut self, to: CharacterId, from: CharacterId, gift: Gift) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        match gift {
            Gift::Thing(item) => {
                programs.old().give(self, moment, to, from, item);
                programs.give(self, moment, to, from, item);
            }
            Gift::Coins(coins) => {
                let coins = i32::try_from(coins).unwrap_or(i32::MAX);
                programs.old().bribe(self, moment, to, from, coins);
            }
        }
    }
}

// ---- The hour, the weather and the monsters ----

impl<P> recovery::Scene for Play<'_, P> {
    fn idles(&mut self, who: CharacterId) {
        idle::hour(self, who);
    }
}

impl<P> idle::Scene for Play<'_, P> {
    fn absent(&mut self) -> &mut Absent {
        &mut self.game.absent
    }

    fn pirates_are_here(&self) -> bool {
        self.game.calendar.pirates_are_here()
    }

    fn leaves_the_board(&mut self, who: CharacterId) {
        self.asks_session_of(who, Sessions::leaves_the_board);
    }
}

impl<P> Magic for Play<'_, P> {
    fn sky(&self) -> Sky {
        self.game.calendar.weather.sky()
    }

    fn set_sky(&mut self, sky: Sky) {
        self.game.calendar.weather.set_sky(sky);
    }

    fn is_warm(&self) -> bool {
        it_rains(self.game.calendar.shows().month())
    }

    fn is_night(&self) -> bool {
        self.game.calendar.shows().sunlight() == Sunlight::Dark
    }

    fn attacks(&mut self, who: CharacterId, whom: CharacterId) {
        fight::begin(self, who, whom);
    }

    fn strikes_back(&mut self, who: CharacterId, whom: CharacterId) {
        fight::strikes_back(self, who, whom);
    }

    fn leaves_the_fight(&mut self, who: CharacterId) {
        if let Some(room) = self.game.world.room_of(who) {
            fight::leave(self, who, room);
        }
    }

    fn hates(&mut self, who: CharacterId, whom: CharacterId) {
        feelings::begin(self, Feeling::Hate, who, whom);
    }

    fn hurt(&mut self, by: CharacterId, who: CharacterId, points: i32, with: Means) -> Fate {
        fight::damage(self, by, who, points, with)
    }

    fn hurts_oneself(&mut self, who: CharacterId, points: i32, with: Means) {
        fight::hurts_oneself(self, who, points, with);
    }

    fn shows(&mut self, by: CharacterId, who: CharacterId, points: i32, skill: Skill) {
        fight::shows(self, by, who, points, Means::Skill(skill));
    }

    fn last_save(&mut self, name: &Name) -> Option<Writable> {
        self.whole_save(name).ok().flatten()
    }

    fn says(&mut self, who: CharacterId, words: &'static str) {
        speech::say(self, who, words.as_bytes(), speech::Tone::Plain);
    }

    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Means) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        let speaker = self.speaker;
        programs
            .old()
            .spell(self, moment, monster, caster, spell.number(), speaker);
    }
}

impl Played for Play<'_, Doer> {
    fn looks_into(&mut self, room: RoomId) {
        let who = self.by.who;
        looking::look_from_afar(self, who, room);
    }

    fn pushed(&mut self, who: CharacterId, way: Direction) {
        movement::step(self, who, way);
    }

    fn player(&self) -> CharacterId {
        self.by.who
    }

    fn whose(&self) -> Whose {
        self.by.whose
    }
}

impl procedures::Scene for Play<'_, Doer> {}

impl<P> abilities::Scene for Play<'_, P> {
    fn most(&self, who: CharacterId) -> fight::Most {
        recovery::most(self, who)
    }

    fn sets_off(&mut self, who: CharacterId, what: Skill, on: CharacterId) {
        let mut play = self.playing_as(who, Whose::HANDED_ON);
        let tried = abilities::goes_off(&mut play, what, on);
        debug_assert!(tried.is_ok(), "each choice has an action");
    }
}

impl<P> monsters::Scene for Play<'_, P> {
    fn procedure(&mut self, who: CharacterId) -> Result<Procedure, Gone> {
        let Kind::Monster(kind) = self.game.world.character(who).ok_or(Gone)?.kind() else {
            return Ok(Procedure::Missing);
        };
        let mut play = self.playing_as(who, Whose::HANDED_ON);
        procedures::turn(&mut play, kind)
    }

    fn runs_programs(&mut self, who: CharacterId) -> Result<Here, Gone> {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs.old().random(self, moment, who);
        programs.random(self, moment, who);
        self.game.world.still_there(who)
    }

    fn remembers(&mut self, who: CharacterId) -> Result<Here, Gone> {
        let programs = self.programs();
        programs.old().react(self, &mut Moment::begins(), who);
        self.game.world.still_there(who)
    }
}

// ---- Coming and leaving ----

impl<P> Setting for Play<'_, P> {
    fn calendar(&mut self) -> &mut Calendar {
        &mut self.game.calendar
    }
}

impl<P> Ending for Play<'_, P> {
    fn heart(&mut self) -> &mut Heart<Timer> {
        &mut self.game.heart
    }

    fn ends(&mut self, how: shutdown::End) {
        self.game.end = self.game.end.max(Some(how));
    }
}

impl<P> Notes for Play<'_, P> {
    fn note_down(&mut self, note: Note, line: &Line) -> bool {
        let written = self.game.files.note_down(note, line);
        if let Err(why) = &written {
            the_file_has(self, &format!("{}: {why}", note.file()));
        }
        written.is_ok()
    }

    fn last_notes(&mut self, note: Note) -> End {
        let end = self.game.files.last_notes(note);
        end.unwrap_or_else(|why| {
            the_file_has(self, &format!("{}: {why}", note.file()));
            End::default()
        })
    }
}

impl<P> saving::Saving for Play<'_, P> {
    fn is_paired(&self) -> bool {
        true
    }

    fn transfer_pending(&self) -> bool {
        self.game.files.has_reservation()
            || game::last_corpse::transfer::has_pending(&self.game.world)
    }

    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        self.keep_save(save)
    }

    fn saves_together(
        &mut self,
        prepare: impl FnOnce(&Self) -> Option<saving::handover::Pair>,
    ) -> Option<saving::handover::Outcome> {
        let pair = prepare(self)?;
        let now = self.game.heart.now();
        let files = &mut self.game.files;
        let world = &mut self.game.world;
        let Some(apart) = game::last_corpse::settle(world, &mut files.of_players(now)) else {
            return Some(saving::handover::Outcome::Recovering);
        };
        let mut report = None;
        let mut copies = Vec::new();
        let answer = files.keep_delivery(pair, world, apart, now, &mut report, &mut copies);
        if let Some(line) = report {
            the_file_has(self, &line);
        }
        for warning in copies {
            all_gods_read(self, &warning);
        }
        answer
    }
}

impl<P> decay::Fading for Play<'_, P> {
    fn removed_from_sale(&mut self, item: ItemId) -> bool {
        auction::vanishes(self, item)
    }
}

impl<P> Auctioning for Play<'_, P> {
    fn save_of(&mut self, player: &Name) -> Option<Writable> {
        self.load_save(player).ok()?
    }

    fn tells_at_the_menu(
        &mut self,
        player: &Name,
        text: impl FnOnce(Reader, Rank) -> Option<Vec<u8>>,
    ) {
        let sent = self.sessions.tells_at_the_menu(player, text);
        self.game.sends(sent);
    }
}

impl<P> Mailing for Play<'_, P> {
    fn hands_out_mail(&mut self, request: mail::Collection) -> mail::Delivery {
        use mail::Delivery::{HandedOver, Recovering, Waiting};
        use rules::install::collection::{Owner, Unfinished};

        let to = request.to().clone();
        let owner = request.owner(&self.game.world);
        if !self.game.files.starts_collection(owner, &request) {
            return Recovering;
        }
        let installed = request.save(self);
        let now = self.game.heart.now();
        let (owner, warning) =
            match self
                .game
                .files
                .ends_collection(installed, &mut self.game.world, now)
            {
                Ok(answer) => answer,
                Err(why) => {
                    self.game
                        .log(format!("A collection needs recovery: {why:?}").as_bytes());
                    return Recovering;
                }
            };
        match warning {
            Some(Unfinished::Action(error)) => mail::not_removed(self, &to, &error.cause()),
            Some(why) => the_file_has(self, &format!("Finished a collection after: {why:?}")),
            None => (),
        }
        match owner {
            Owner::Previous => Waiting,
            Owner::Transferred => HandedOver,
        }
    }

    fn letters(&mut self) -> impl Letters {
        self.game.files.of_players(self.game.heart.now())
    }
}

impl<P> Paging for Play<'_, P> {
    fn messages(&mut self) -> &mut Messages {
        &mut self.game.messages
    }
}

impl<P> presence::Scene for Play<'_, P> {
    fn begins_to_read(&mut self, who: CharacterId) {
        self.game.arrives = Some((Arrival::Enters(who), Vec::new()));
    }

    fn has_left(&mut self, account: Account) {
        // extract_char calls count_save when the player's items cease to count in the world.
        let _ = self.counted_save(&account.name);
        let player = account.name.clone();
        match self.sessions.left_the_world(account, self.game) {
            Some(sent) => self.game.sends([sent]),
            // Nobody is at the menu with them.
            None => auction::is_gone(self, &player),
        }
    }

    fn is_now(&mut self, player: &Name, standing: Standing) {
        self.sessions.was_saved(player, standing);
    }

    fn is_in_the_auction(&self, who: CharacterId) -> bool {
        self.game.world.is_in_a_sale(who)
    }

    fn leaves_the_auction(&mut self, who: CharacterId) {
        if let Some(player) = self.player_in(who).cloned() {
            auction::is_left_by(self, &player);
        }
    }

    fn asks_for_mail(&mut self, who: CharacterId) {
        mail::checks(self, who, false);
    }

    fn reads_messages(&mut self, who: CharacterId) {
        messages::comes(self, who);
    }

    fn dies(&mut self, who: CharacterId) {
        if let Some(death) = self.game.world.kill(who) {
            fight::dies(self, death.unrewarded());
        }
    }
}
