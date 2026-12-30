//! The loop of the server: `run_the_game` and `game_loop` in main.c. The [`Heart`] says what comes
//! next in a pulse, and this does it.
//!
//! [`Heart`]: game::pulse::Heart

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Display;
use std::rc::Rc;

use game::bans::Banned;
use game::boards::Boards;
use game::calendar::UnixTime;
use game::calendar::hour::{Calendar, Event as Hour};
use game::channels::log::{Entry, Gods, Subject, all_gods_read, logs};
use game::client::{self, Client};
use game::commands::{Typed, TypedLine, Typing};
use game::gods::messages::Messages;
use game::gods::shutdown::End;
use game::gods::snoop;
use game::idle::{self, Absent};
use game::lightning::Lightning;
use game::program::{Current, Memory};
use game::prompt::prompt;
use game::pulse::{Event, Heart, Phase};
use game::random::generators::Generators;
use game::session::gmcp::Panel;
use game::session::{
    Addresses, Door, Heard, Hostname, Id, Name, Newcomers, Prompt, Sessions, Site,
};
use game::telling::Telling;
use game::world::template::{self, Note, Oddity};
use game::zones::Zones;
use game::{auction, disasters, fight, guilds, monsters, pirates, plants, recovery, votes};

use crate::acting::Acting;
use crate::crash::LastLines;
use crate::files::Files;
use crate::game::{Called, Game};
use crate::host::who::Check;
use crate::host::{Closing, Host, Line, Moment, NameReply, Read};
use crate::missing::Asked;
use crate::options::Options;
use crate::play::Play;
use crate::texts::Texts;

/// `avail_descs`, without those that the C++ server has open besides.
const MOST_CONNECTIONS: usize = 120;
/// The original authors have switched the guilds off: nothing calls `bootguilds` in db.c. Whether they
/// come back, the owner decides. Without them every guild is closed, and whoever is in one stays in it.
const HAS_GUILDS: bool = false;

type Arrival<L> = (L, Hostname<NameReply>);

pub struct Server<H: Host> {
    pub(crate) host: H,
    who: Check<H::Visitor>,
    sessions: Sessions,
    pub(crate) game: Game,
    connections: BTreeMap<Id, Connection<H::Line>>,
    /// At most one connection is waiting for its name, before any site check or greeting.
    arriving: Option<Arrival<H::Line>>,
    greetings: template::Greetings,
    /// `trackchar.list` could not be written in this hour.
    cannot_write_addresses: bool,
    /// [`Host::accept`] failed in the last pulse, and the log has it.
    cannot_let_in: bool,
}

/// What the server has of a connection besides its [`Client`], and that is nobody else's business.
struct Connection<L> {
    line: L,
    host: Vec<u8>,
    typing: Typing,
    /// For which the client had no room yet.
    lines: VecDeque<TypedLine>,
    /// They have typed or read something, and get a prompt: `prompt_mode`.
    is_prompted: bool,
    /// It came in this pulse. The C++ server asks the system before it lets anybody in who has sent
    /// something and who can be written to, so nothing passes until the next pulse.
    is_new: bool,
}

impl<H: Host> Server<H> {
    /// Ordinary play and recorded play seed both generators at the same instant.
    pub fn begin(host: H, options: &Options<impl Sized>, now: UnixTime) -> Result<Self, String> {
        Self::start(host, options, now, Generators::at(now))
    }

    /// Reads the world, and does what comes before the first pulse. All that is drawn comes from
    /// `random`.
    ///
    /// # Errors
    ///
    /// The folder has no world that can be read.
    pub fn start(
        host: H,
        options: &Options<impl Sized>,
        now: UnixTime,
        mut random: Generators,
    ) -> Result<Server<H>, String> {
        let lib = options.lib.display();
        let failed = |why: &dyn Display| format!("Cannot start in {lib}: {why}");
        let files = Files::of(&options.lib);
        files.names_are_settled().map_err(|why| failed(&why))?;
        let calendar = Calendar::start(now, &mut random);
        let calendar = calendar.map_err(|_| failed(&"the clock is before the calendar begins"))?;
        let read = files
            .of_the_world(options.specials)
            .map_err(|why| failed(&why))?;
        let texts = Texts::load(&read).map_err(|why| failed(&why))?;
        let loaded = template::load(&read).map_err(|why| failed(&why))?;
        let written = &loaded.definitions.programs;
        let have = [
            ("older language: monsters", written.old.len()),
            ("newer one: monsters", written.monsters.len()),
            ("items", written.items.len()),
            ("rooms", written.rooms.len()),
            ("zones", written.zones.len()),
        ];
        let (programs, problems) = Current::at_start(written);
        let world = options.world(loaded.definitions);
        let door = Door {
            locked: options.locked,
            newcomers: match options.asks_gods {
                true => Newcomers::Asked,
                false => Newcomers::Welcome,
            },
            nobody_yet: files.players().map_err(|why| failed(&why))?.is_empty(),
            passwords: options.passwords,
            lawful: options.lawful,
        };
        let addresses = files.addresses().map_err(|why| failed(&why))?;
        let bans = files.bans().map_err(|why| failed(&why))?;
        let story = texts.writings.background.as_bytes().to_vec();
        let has_bans = bans.is_some();
        let is_absent = |note: &&Note| matches!(note.oddity, Oddity::NoProgram(_));
        let absent = loaded.notes.iter().filter(is_absent).count();
        let mut game = Game {
            saves: Default::default(),
            zones: Zones::new(&world),
            mazes: game::map::mazes(&world),
            deaths: BTreeSet::new(),
            rooms: crate::specials::Rooms::assign(&world),
            world,
            heart: Heart::start(now),
            calendar,
            random,
            lightning: Lightning::default(),
            texts: Rc::new(texts),
            programs,
            memory: Memory::default(),
            bans: bans.unwrap_or_default(),
            boards: Boards::default(),
            notice: None,
            clients: BTreeMap::new(),
            last_words: Vec::new(),
            stats: Default::default(),
            arrives: None,
            absent: Absent::default(),
            messages: Messages::default(),
            has_quests: false,
            missing: Asked::default(),
            called: BTreeSet::new(),
            last_lines: LastLines::default(),
            end: None,
            files,
        };
        if let Err(why) = game.files.is_ready_for_a_crash() {
            game.log(format!("There is no place for the saves of a crash: {why}").as_bytes());
        }
        for note in &loaded.notes {
            game.log(note.to_string().as_bytes());
        }
        for problem in &problems.old {
            game.log(problem.to_string().as_bytes());
        }
        for problem in &problems.new {
            game.log(problem.to_string().as_bytes());
        }
        // What is not there is told, and not taken for a file in which nothing is.
        let have = have
            .map(|(what, count)| format!("{what} {count}"))
            .join(", ");
        let programs = format!("Programs: {have}. Files that are not there: {absent}.");
        game.log(programs.as_bytes());
        if !has_bans {
            game.log(b"There is no ban.list: nobody is banned.");
        }
        if addresses.is_none() {
            game.log(b"There is no trackchar.list: who shares an address is not known.");
        }
        let mut sessions = Sessions::new(door, story, Addresses::default());
        game.play(&mut sessions)
            .first_lists(options)
            .map_err(|why| failed(&why))?;
        let mut server = Server {
            host,
            who: Check::opened(),
            sessions,
            game,
            connections: BTreeMap::new(),
            arriving: None,
            greetings: template::Greetings::default(),
            cannot_write_addresses: false,
            cannot_let_in: false,
        };
        if HAS_GUILDS {
            server.game.opens_guilds().map_err(|why| failed(&why))?;
        }
        let going = server.game.zones.start();
        server.play().go_on(going);
        server.game.brings_back_the_corpse();
        // TrackingSystem.Load may read the belongings of old names.
        // Their first sounds are drawn after the last corpse is back.
        server
            .sessions
            .read_addresses(&addresses.unwrap_or_default(), &mut server.game);
        server
            .host
            .observes(Moment::Started(now, &server.game.random));
        server.game.log(b"Entering game loop.");
        Ok(server)
    }

    /// A snapshot must never lose a pending lookup or reopen a listener.
    /// Keep playing until another boundary if one still owns a line.
    pub(crate) fn ready_to_resume(&self) -> Result<(), String> {
        if self.arriving.is_some() || self.who.when_closed::<std::convert::Infallible>().is_none() {
            return Err("an arrival is still being handled".into());
        }
        if self.is_over() {
            return Err("the game is ending".into());
        }
        Ok(())
    }

    pub(crate) fn lines_at_rest(&self) -> Result<impl Iterator<Item = &H::Line>, String> {
        self.ready_to_resume()?;
        Ok(self.connections.values().map(|one| &one.line))
    }

    /// The client knows whether any part of the current frame was
    /// sent. Keep the game client intact for recording and undo.
    pub(crate) fn pass_on_messages(&mut self, mut pass: impl FnMut(&mut H::Line, &Client)) {
        for (id, connection) in &mut self.connections {
            if let Some(client) = self.game.clients.get(id)
                && client.is_behind()
            {
                pass(&mut connection.line, client);
            }
        }
    }

    /// The replay is complete up to a recorded boundary. Move the
    /// existing clients, pending commands and world together. Only
    /// replay can provide the authority to resume.
    pub(crate) fn resume<K: Host>(
        self,
        _: crate::host::history::Returning,
        host: K,
        mut connect: impl FnMut(H::Line, client::PartialWrite) -> Result<K::Line, String>,
    ) -> Result<Server<K>, String> {
        if self.arriving.is_some() || self.is_over() {
            return Err("the game cannot resume at this turn".into());
        }
        let who = self.who.when_closed().ok_or("a visit is still open")?;
        let mut connections = BTreeMap::new();
        for (id, line) in self.connections {
            let client = self
                .game
                .clients
                .get(&id)
                .ok_or("a recorded client is missing")?;
            connections.insert(
                id,
                Connection {
                    line: connect(line.line, client.count_on_return())?,
                    host: line.host,
                    typing: line.typing,
                    lines: line.lines,
                    is_prompted: line.is_prompted,
                    is_new: line.is_new,
                },
            );
        }
        Ok(Server {
            host,
            who,
            sessions: self.sessions,
            game: self.game,
            connections,
            arriving: None,
            greetings: self.greetings,
            cannot_write_addresses: self.cannot_write_addresses,
            cannot_let_in: self.cannot_let_in,
        })
    }

    /// What has been drawn so far can be told by where these are.
    pub fn random(&self) -> &Generators {
        &self.game.random
    }

    /// What the lines of the players have led to, and what was wanted that is not ported yet: how much of
    /// the game they have seen.
    pub fn seen(&self) -> (&BTreeSet<Called>, &Asked) {
        (&self.game.called, &self.game.missing)
    }

    /// Somebody wants no more pulses, or a player file needs recovery.
    pub fn is_over(&self) -> bool {
        self.game.end.is_some() || self.game.files.reserved_player().is_some()
    }

    /// A normal end settles the auction and saves everybody. With an unresolved
    /// transfer, leave its files to recovery and save the other players separately.
    pub fn ends(&mut self, why: Closing) -> End {
        self.host.observes(Moment::Stop(why));
        let how = self.finish(why);
        let saves = self.game.saves.settled_saves();
        self.host
            .observes(Moment::Ended(how, &self.game.random, saves));
        how
    }

    /// An end can start an irreversible save when the auction closes or a
    /// player loses the connection. Stop at the first uncertain decision.
    fn end_for_recovery(&mut self) -> Option<End> {
        self.game.files.reserved_player()?;
        self.saves_beside();
        Some(self.game.end.unwrap_or(End::StartsAgain))
    }

    fn finish(&mut self, why: Closing) -> End {
        if self.host.alarm() {
            self.alarm(self.game.heart.now());
        }
        if let Some(end) = self.end_for_recovery() {
            return end;
        }
        match why {
            Closing::Game if self.is_over() => {}
            Closing::Request => self.game.log(b"Received USR2 - shutdown request"),
            Closing::Game | Closing::Interrupted => self
                .game
                .log(b"Received SIGHUP, SIGINT, or SIGTERM. Shutting down"),
        }
        // Whoever is the first to lose the connection would count as somebody who runs away from it.
        auction::game_ends(&mut self.play());
        if let Some(end) = self.end_for_recovery() {
            return end;
        }
        self.game.log(b"Closing all sockets.");
        for id in self.newest_first() {
            self.loses(id);
            if let Some(end) = self.end_for_recovery() {
                return end;
            }
        }
        self.who
            .finish(&mut self.host, &mut self.game.play(&mut self.sessions));
        self.writes_addresses();
        for (what, count) in self.game.missing.iter() {
            self.game
                .log(format!("Not ported yet, {count} times: {what}").as_bytes());
        }
        let how = self.game.end.unwrap_or(End::Stops);
        self.game.log(match how {
            End::Stops => b"Normal termination of game.",
            End::StartsAgain => b"Rebooting.",
        });
        how
    }

    pub(crate) fn play(&mut self) -> Play<'_> {
        self.game.play(&mut self.sessions)
    }

    /// Before waiting for a pulse. A visitor can be served before the
    /// very first player arrives.
    pub fn before_wait(&mut self, now: UnixTime) {
        self.host.observes(Moment::BeforeWait(now));
        let mut play = self.game.play(&mut self.sessions);
        self.who
            .before_wait(now, &mut self.host, &mut play, |play, address, host| {
                play.sessions.hostname(address, |from| host.lookup(from))
            });
    }

    /// All that is done four times in a second, once. It begins now.
    pub fn pulse(&mut self, now: UnixTime) {
        self.pulse_at(std::time::Duration::from_secs(now.0.cast_unsigned()));
    }

    /// The recorder and viewer retain the spacing between pulses. The
    /// game still takes its one whole-second reading for the entire turn.
    pub(crate) fn pulse_at(&mut self, at: std::time::Duration) {
        self.host.observes(Moment::Begin(at));
        self.play_pulse(crate::host::machine::seconds(at));
        let saves = self.game.saves.settled_saves();
        self.host.observes(if self.is_over() {
            Moment::Last(&self.game.random, saves)
        } else {
            Moment::Settled(&self.game.random, saves)
        });
    }

    // signals.c uses the log of errors. Only the time in the file is written differently.
    fn alarm(&mut self, now: UnixTime) {
        let text = "Signal received. Ignoring.";
        crate::files::log_signal(now, text.as_bytes());
        let notice = Entry::new(Subject::Errors, Gods::All, text);
        logs(&mut self.play(), notice.unwritten());
    }

    fn play_pulse(&mut self, now: UnixTime) {
        if self.game.files.reserved_player().is_some() {
            return;
        }
        self.game.heart.begin(now);
        if self.game.stats.alarm(now, self.host.alarm()) {
            self.alarm(now);
        }
        loop {
            let Game { heart, world, .. } = &mut self.game;
            match heart.next(world) {
                None => {
                    // After output, a fight, spell or item program may have removed a text.
                    for id in self.newest_first() {
                        self.nothing_left(id);
                    }
                    return;
                }
                Some(Event::Timer { what, .. }) => self.play().is_due(what),
                Some(Event::Phase(phase)) => self.does(phase),
            }
            if self.game.files.reserved_player().is_some() {
                return;
            }
            self.game.settles_the_corpse();
            self.last_words();
            for id in std::mem::take(&mut self.game.deaths) {
                self.writes_or_loses(id);
            }
        }
    }

    fn does(&mut self, phase: Phase) {
        match phase {
            Phase::Connections => self.lets_in(),
            Phase::Input => self.takes_input(),
            Phase::Commands => {
                self.carries_out();
                if !self.cannot_write_addresses && self.game.files.reserved_player().is_none() {
                    self.writes_addresses();
                }
            }
            Phase::Output => self.sends(),
            Phase::Changes => self.gives_up_the_stuck(),
            Phase::Prompts => self.prompts(),
            Phase::Hour => {
                self.cannot_write_addresses = false;
                self.an_hour_begins();
                guilds::write_again(&mut self.play());
                self.game.forgets_the_gone();
            }
            Phase::Regeneration => recovery::hour(&mut self.play()),
            Phase::MonstersRecover => self.game.world.monsters_recover(),
            Phase::Lightning => {
                let mut lightning = self.game.lightning;
                let sky = self.game.calendar.weather.sky();
                lightning.may_strike(sky, &mut self.play());
                self.game.lightning = lightning;
            }
            Phase::Monsters => {
                let now = self.game.heart.tick();
                monsters::turns(&mut self.play(), now);
            }
            Phase::Zones => {
                let (zones, mut parts) = self.game.zones_and_parts();
                zones.hour(&mut parts);
            }
            Phase::DrainedLife => {
                let now = self.game.heart.tick().of_the_hour();
                fight::poison(&mut self.play(), now);
            }
            Phase::ItemPrograms => {
                let round = monsters::round(self.game.heart.tick());
                self.play().runs_programs_of_items(round.into());
            }
            Phase::RoomPrograms => {
                let round = monsters::round(self.game.heart.tick());
                self.play().runs_programs_of_rooms(round.into());
            }
            Phase::Fights => fight::round(&mut self.play()),
            Phase::Auction => auction::round(&mut self.play()),
            Phase::Vote => votes::round(&mut self.play()),
        }
    }

    // ---- The connections, the newest first as in the C++ server ----

    fn newest_first(&self) -> Vec<Id> {
        self.connections.keys().rev().copied().collect()
    }

    fn accepts(&mut self) -> Option<Arrival<H::Line>> {
        let accepted = self.host.accept();
        if let Err(why) = &accepted
            && !self.cannot_let_in
        {
            let text = format!("Nobody can be let in: {why}");
            self.game.log(text.as_bytes());
        }
        self.cannot_let_in = accepted.is_err();
        let (mut line, address) = accepted.ok()??;
        if self.connections.len() >= MOST_CONNECTIONS {
            let _ = writes(&mut line, &mut Client::turned_away(), &mut self.game.stats);
            return None;
        }
        let name = self
            .sessions
            .hostname(address, |from| self.host.lookup(from));
        Some((line, name))
    }

    fn lets_in(&mut self) {
        let Some((line, name)) = self.arriving.take().or_else(|| self.accepts()) else {
            return;
        };
        let mut host = match name.take(NameReply::poll) {
            Ok(host) => host,
            Err(pending) => {
                self.arriving = Some((line, pending));
                return;
            }
        };
        if self.game.bans.of(&host) == Banned::Everybody {
            let from = String::from_utf8_lossy(&host);
            let text = format!("Connection attempt denied from [{from}]");
            return logs(
                &mut self.play(),
                Entry::new(Subject::Connections, Gods::All, &text),
            );
        }
        // comm.c stores the site on the descriptor after checking the whole name.
        const MAX_HOST_LENGTH: usize = 65;
        host.truncate(MAX_HOST_LENGTH);
        let from = String::from_utf8_lossy(&host);
        self.game
            .log(format!("New connection from [{from}]").as_bytes());
        let (greeting, warning) = self.game.files.greet(&mut self.greetings);
        if let Some(warning) = warning {
            all_gods_read(&mut self.play(), &warning);
        }
        let sent = self.sessions.connect(host.clone(), greeting.as_bytes());
        self.game.clients.insert(sent.to, Client::greeted());
        let connection = Connection {
            line,
            host,
            typing: Typing::default(),
            lines: VecDeque::new(),
            is_prompted: false,
            is_new: true,
        };
        self.connections.insert(sent.to, connection);
        self.game.sends([sent]);
    }

    fn takes_input(&mut self) {
        for id in self.newest_first() {
            if self.reads(id).is_err() {
                self.loses(id);
            }
        }
    }

    fn reads(&mut self, id: Id) -> Result<(), Gone> {
        let connection = self.connections.get_mut(&id);
        let Some((connection, client)) = connection.zip(self.game.clients.get_mut(&id)) else {
            return Ok(());
        };
        // Who types more than the server takes in has to wait, and so does what they type.
        if connection.is_new || !connection.has_room(client) {
            return Ok(());
        }
        let bytes = match connection.line.read(connection.typing.room()) {
            Read::Bytes(bytes) => {
                self.game.stats.received(bytes.len());
                bytes
            }
            Read::Nothing => return Ok(()),
            Read::Gone => return Err(Gone),
        };
        let Some(terminal) = self.sessions.terminal(id) else {
            return Ok(());
        };
        let bytes = client.hears_from_terminal(terminal, bytes);
        writes(&mut connection.line, client, &mut self.game.stats)?;
        let mut read = Vec::new();
        for typed in connection.typing.receive(&bytes) {
            let notice = typed.notice();
            if let Typed::Line(line) | Typed::Cut(line) = &typed {
                read.push([line, &b"\n\r"[..]].concat());
            }
            match typed {
                Typed::Line(line) => connection.lines.push_back(line),
                Typed::Cut(line) => {
                    if !client.is_behind() {
                        client.show(&notice.unwrap_or_default());
                        writes(&mut connection.line, client, &mut self.game.stats)?;
                    }
                    connection.lines.push_back(line);
                }
                Typed::NothingToReplace => client.tell(&notice.unwrap_or_default()),
            }
        }
        // What has no room now has it later.
        connection.has_room(client);
        for line in read {
            self.is_overheard(id, &line);
        }
        Ok(())
    }

    fn carries_out(&mut self) {
        for id in self.newest_first() {
            // An option reply goes before the command in the same read.
            self.writes_or_loses(id);
            // The command before this one may have made this player wait.
            self.play().delays();
            let client = self.game.clients.get_mut(&id);
            if let Some(line) = client.and_then(Client::turn) {
                self.obeys(id, &line);
                if self.game.files.reserved_player().is_some() {
                    return;
                }
                self.last_words();
            }
        }
    }

    /// do_deny writes its last line immediately. turn_away writes all
    /// that waits. The client already knows which. Stats in the next
    /// command counts what the connection took, even in the same pulse.
    fn last_words(&mut self) {
        for id in std::mem::take(&mut self.game.last_words) {
            if let Some(client) = self.game.clients.get_mut(&id) {
                client.send(std::convert::identity);
                self.writes_or_loses(id);
            }
        }
    }

    fn obeys(&mut self, id: Id, line: &TypedLine) {
        let Some(connection) = self.connections.get_mut(&id) else {
            return;
        };
        connection.is_prompted = true;
        let site = match self.game.bans.of(&connection.host) {
            Banned::No => Site::Open,
            Banned::Newcomers | Banned::Select | Banned::Everybody => Site::NoNewcomers,
        };
        // Whatever the line is for, also if it only turns a page.
        let body = self.sessions.body_of(id);
        if let Some(who) = body.and_then(|name| self.game.body(name)) {
            idle::types(&mut self.play(), who);
        }
        self.nothing_left(id);
        let sent = match self.sessions.line(id, line, site, &mut self.game) {
            Heard::Done(sent) => sent,
            Heard::Command(name, _) => {
                self.commands(id, &name, line);
                Vec::new()
            }
        };
        self.game.sends(sent);
        self.sessions.tells_of_addresses(&mut self.game);
    }

    fn commands(&mut self, id: Id, name: &Name, line: &TypedLine) {
        let Some(who) = self.game.body(name) else {
            let name = String::from_utf8_lossy(name.as_bytes());
            let text = format!("{name} plays, and is not in the world");
            return self.game.log(text.as_bytes());
        };
        Acting::of(&mut self.play(), who, line.whose()).typed(line);
        if let Some(connection) = self.connections.get_mut(&id) {
            connection.line.acted();
        }
    }

    fn nothing_left(&mut self, id: Id) {
        let stopped = self.sessions.nothing_left(id, &self.game);
        self.game.sends(stopped);
    }

    /// Everybody who has something to read gets as much of it as their client takes.
    fn sends(&mut self) {
        for id in self.newest_first() {
            // A death or a reply may already be on the way.
            self.writes_or_loses(id);
            self.nothing_left(id);
            let connection = self.connections.get(&id).filter(|one| !one.is_new);
            let Some(connection) = connection else {
                continue;
            };
            let is_prompted = connection.is_prompted;
            let waits = self.game.clients.get(&id).and_then(Client::waits);
            if let Some(text) = waits.map(<[u8]>::to_vec) {
                self.is_overheard(id, &text);
            }
            // Whoever reads is asked for their choices, which are in the game with the clients.
            let Some(mut client) = self.game.clients.remove(&id) else {
                continue;
            };
            let (sessions, game) = (&self.sessions, &mut self.game);
            let is_told = client.send(|text| sessions.framed(id, is_prompted, text, game));
            game.clients.insert(id, client);
            if let Some(connection) = self.connections.get_mut(&id) {
                connection.is_prompted |= is_told;
            }
            self.writes_or_loses(id);
        }
    }

    /// Whoever listens to them reads this, too.
    fn is_overheard(&mut self, id: Id, text: &[u8]) {
        let body = self.sessions.body_of(id);
        if let Some(who) = body.and_then(|name| self.game.body(name)) {
            snoop::is_overheard(&mut self.play(), who, text);
        }
    }

    /// Whoever takes nothing of what they are sent for too long.
    fn gives_up_the_stuck(&mut self) {
        for id in self.newest_first() {
            self.writes_or_loses(id);
            match self.game.clients.get_mut(&id).map(Client::standing) {
                Some(client::Standing::UpToDate) => self.updates(id),
                Some(client::Standing::GivenUp) => {
                    self.game.log(b"Closing a connection that reads nothing");
                    self.loses(id);
                }
                _ => {}
            }
        }
    }

    /// After the game's text, before the prompt. Never get ahead of
    /// what the connection has taken, even by one panel.
    fn updates(&mut self, id: Id) {
        let who = self
            .sessions
            .body_of(id)
            .and_then(|name| self.game.body(name));
        let Some(terminal) = self.sessions.terminal(id) else {
            return;
        };
        if !terminal.enabled() {
            return;
        }
        let Some(who) = who else {
            terminal.forget();
            return;
        };
        let now = self.game.heart.now();
        for kind in Panel::ALL {
            if self.game.clients.get(&id).is_none_or(Client::is_behind) {
                return;
            }
            let play = self.play();
            let message = client::panels::message(kind, &play, who, &play.game.mazes, now);
            let Some(message) = message else { continue };
            let client = self.game.clients.get_mut(&id);
            if let Some((client, terminal)) = client.zip(self.sessions.terminal(id)) {
                client.update(terminal, message);
            }
            self.writes_or_loses(id);
        }
    }

    fn prompts(&mut self) {
        for connection in self.connections.values_mut() {
            connection.is_new = false;
        }
        for id in self.newest_first() {
            if self.connections.get(&id).is_some_and(|one| one.is_prompted) {
                self.writes_or_loses(id);
            }
            let is_behind = self.game.clients.get(&id).is_none_or(Client::is_behind);
            let connection = self.connections.get_mut(&id);
            let Some(connection) = connection.filter(|one| one.is_prompted && !is_behind) else {
                continue;
            };
            connection.is_prompted = false;
            let text = match self.sessions.prompt(id, &self.game) {
                Prompt::Nothing => continue,
                Prompt::Text(text) => text,
                Prompt::Game(name) => {
                    let Some(who) = self.game.body(&name) else {
                        continue;
                    };
                    let now = self.game.heart.now();
                    prompt(&self.play(), who, now)
                }
            };
            if let Some(client) = self.game.clients.get_mut(&id) {
                client.show(&text);
            }
            self.writes_or_loses(id);
        }
    }

    fn writes_or_loses(&mut self, id: Id) {
        let connection = self.connections.get_mut(&id);
        let Some((connection, client)) = connection.zip(self.game.clients.get_mut(&id)) else {
            return;
        };
        match writes(&mut connection.line, client, &mut self.game.stats) {
            Err(Gone) => self.loses(id),
            // They have read the last of it, or never will.
            Ok(()) if client.is_finished() => self.forgets(id),
            Ok(()) => {}
        }
    }

    /// The client is gone. Their body stays in the world.
    fn loses(&mut self, id: Id) {
        self.sessions.lost(id, &mut self.game);
        self.forgets(id);
    }

    fn forgets(&mut self, id: Id) {
        self.connections.remove(&id);
        self.game.clients.remove(&id);
    }

    /// Who comes from the same address, if that has changed.
    fn writes_addresses(&mut self) {
        let Some(unsaved) = self.sessions.unsaved_addresses() else {
            return;
        };
        match self.game.files.write_addresses(&unsaved.file) {
            Ok(()) => self.sessions.addresses_were_saved(unsaved),
            Err(why) => {
                // It is tried again in an hour.
                self.cannot_write_addresses = true;
                self.game
                    .log(format!("Cannot write trackchar.list: {why}").as_bytes());
            }
        }
    }

    // ---- An hour ----

    fn an_hour_begins(&mut self) {
        loop {
            let Game {
                calendar,
                random,
                world,
                ..
            } = &mut self.game;
            let can_land = |ship| pirates::can_land(world, ship);
            let Some(event) = calendar.advance(random, can_land) else {
                return;
            };
            match event {
                Hour::Told(told) => self.play().tell_all(told.line, told.to),
                Hour::Logged(line) => self.game.log(line.as_bytes()),
                Hour::PlantsGrow => {
                    plants::in_season(&mut self.play());
                }
                Hour::Disaster(what) => disasters::strike(&mut self.play(), what),
                Hour::Pier(event) => pirates::happens(&mut self.play(), event),
                Hour::CasinoEarns(gold) => self.game.world.casino_gets(gold),
                Hour::WeatherPrograms(stroke) => self.play().hears_the_hour(stroke.number()),
            }
        }
    }
}

/// The client has closed the connection, or it broke.
struct Gone;

impl<L: Line> Connection<L> {
    /// Hands over the lines that wait, and says whether that were all.
    fn has_room(&mut self, client: &mut Client) -> bool {
        while let Some(line) = self.lines.pop_front() {
            if let Err(line) = client.typed(line) {
                self.lines.push_front(line);
                return false;
            }
        }
        true
    }
}

/// Complete an unfinished frame before any host notices. The
/// game counts its bytes at its own next recorded write.
pub(crate) fn reminder(line: &mut impl Line, text: &mut Client) -> bool {
    loop {
        if writes(line, text, &mut Default::default()).is_err() {
            return false;
        }
        if !text.send(std::convert::identity) {
            return true;
        }
    }
}

/// As much as the client takes now.
fn writes(
    line: &mut impl Line,
    client: &mut Client,
    stats: &mut game::gods::stats::Stats,
) -> Result<(), Gone> {
    client
        .write_now(|bytes| line.write(bytes), |n| stats.sent(n))
        .map_err(|_| Gone)
}
