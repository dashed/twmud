//! The game as its parts see it: everything that one of them asks for about anybody is answered
//! here, from the world and from the connections. This is the one type that has all of these traits.

use std::io;
use std::rc::Rc;

use game::bans::Bans;
use game::boards::{BoardNumber, Boarding, Boards, Draft, Shelf};
use game::calendar::weather::{Sky, it_rains};
use game::calendar::{Clock, Dates, Sunlight, UnixTime};
use game::carrying::Handling;
use game::channels::Listening;
use game::commands::{CommandNumber, Whose, ask_specials};
use game::effects::lasting::Due;
use game::effects::texts;
use game::fight::{self, Fate, Means};
use game::giving::Gift;
use game::gods::admission::Doorkeeping;
use game::gods::messages::{self, Messages, Paging};
use game::gods::shutdown::{self, Ending};
use game::idle::{self, Absent};
use game::leaving::Leaver;
use game::looking::{self, Eyes};
use game::mail::{self, Letters, Mailing};
use game::moment::Moment;
use game::monsters::Procedure;
use game::monsters::procedures::{self, Compiled};
use game::monsters::wraiths;
use game::movement::come_into;
use game::notes::{End, Line, Note, Notes};
use game::notices::{Publishing, Ready};
use game::peace::Peace;
use game::player::away::Deleted;
use game::player::saving;
use game::player::{self, ToWrite};
use game::program;
use game::program::Handled;
use game::pulse::Heart;
use game::random::{Chances, Random};
use game::save::{InFile, Installed, Writable};
use game::session::{Account, Id, Name, Outside, Pager, Reader, Sent, Sessions, Standing};
use game::shapes;
use game::sight::View;
use game::skills::{Played, Skill};
use game::spells::saving::{Saver, Saving};
use game::spells::together;
use game::spells::working::Magic;
use game::telling::{Act, Attention, Connections, Noticed, Pages, Stage, Target, Telling, To};
use game::who::Crowd;
use game::world::code::ItemKind;
use game::world::flags::MonsterFlags;
use game::world::live;
use game::world::live::{
    CannotPut, CharacterId, Feeling, Gone, Here, Item, ItemId, Kind, Lasting, Place, RoomId,
    Settled, Timer, World,
};
use game::world::number::{Direction, ItemNumber, MonsterNumber, RoomNumber, ZoneNumber};
use game::world::template::{Notice, Trigger};
use game::world::trust::Trust;
use game::zones::{Event, Going, Sweeps, reset, sweep};
use game::{
    carrying, feelings, following, giving, hunt, inn, leaving, lightning, monsters, movement,
    newcomers::{self, Making, Parts},
    presence, recovery, sounds, speech,
};
use rules::install::Disk;

use crate::acting::Acting;
use crate::game::Game;
use crate::missing::Part;
use crate::texts::Texts;

/// Both halves of what there is. Whoever has them makes one of these for as long as something is
/// done.
///
/// `by` is who does it, for the line of a character. Where there is none, there is nothing in it, and
/// what asks for a [`Played`] does not compile.
pub struct Play<'a, P = ()> {
    pub sessions: &'a mut Sessions,
    pub game: &'a mut Game,
    pub by: P,
}

/// Who does a line, and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct Doer {
    pub who: CharacterId,
    pub whose: Whose,
}

impl<P> Play<'_, P> {
    pub fn is_missing(&mut self, part: Part) {
        self.game.is_missing(part);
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

    /// The connection of whoever acts in this body. An own body that waits has none.
    fn connection(&self, body: CharacterId) -> Option<Id> {
        self.sessions.controller(self.player_in(body)?)
    }

    fn arrives(&self, who: CharacterId) -> bool {
        let arrives = self.game.arrives.as_ref();
        arrives.is_some_and(|(one, _)| *one == who)
    }

    pub fn has_flag(&self, who: CharacterId, flag: MonsterFlags) -> bool {
        let is = self.game.world.character(who);
        is.is_some_and(|is| is.traits().flags.has(flag))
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
            reset::Event::Complaint(complaint) => self.game.log(complaint.to_string().as_bytes()),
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
                self.game
                    .log(b"clean_one_room: Sending character to the void");
                self.game.world.leave(who);
                if let Some(void) = self.game.world.find_room(RoomNumber::VOID) {
                    // If they cannot go there, they stay, and the zone is reset around them.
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
                let world = &self.game.world;
                let mut players = world.players_in(zone);
                let empty = !players.any(|who| self.attention(who) != Attention::Away);
                drop(players);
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
            Timer::Effect(timer) => self.effect_is_due(timer),
            Timer::Rite(rite) => together::goes_on(self, rite),
            Timer::Shutdown(next) => shutdown::is_due(self, next),
        }
    }

    fn effect_is_due(&mut self, timer: Lasting) {
        let who = timer.who();
        let Game { world, random, .. } = &mut *self.game;
        let mut holds = false;
        let ended = world.effect_is_due(timer, |world, effect| {
            if effect.due() == Due::InARound {
                // Whoever is stunned may come round before its time: `stun_event`.
                let saver = Saver::of(world, who);
                return saver.is_none_or(|it| it.saves(Saving::Paralysis, effect.bonus, random));
            }
            holds = true;
            false
        });
        if holds {
            self.is_missing(Part::CharmHolds);
        }
        if let Some(ended) = ended {
            texts::tell(self, who, &ended);
            if ended.effect.due() == Due::InARound
                && let Some(attacker) = fight::attacker(&self.game.world, who)
            {
                fight::begin(self, who, attacker);
            }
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

impl<P> Connections for Play<'_, P> {
    fn attention(&self, who: CharacterId) -> Attention {
        if self.arrives(who) {
            return Attention::Reads;
        }
        if self.connection(who).is_none() {
            return Attention::Away;
        }
        let name = self.player_in(who);
        match name.is_some_and(|name| self.sessions.is_writing(name)) {
            true => Attention::Writes,
            false => Attention::Reads,
        }
    }

    fn playing(&self) -> Vec<CharacterId> {
        let bodies = self.sessions.bodies().into_iter();
        let mut played: Vec<(Id, &Name)> =
            bodies.filter_map(|(name, id)| Some((id?, name))).collect();
        played.sort_by_key(|(played, _)| std::cmp::Reverse(*played));
        let played = played.into_iter();
        played
            .filter_map(|(_, name)| self.game.body(name))
            .collect()
    }

    fn send(&mut self, who: CharacterId, text: &[u8]) {
        if let Some((one, read)) = &mut self.game.arrives
            && *one == who
        {
            return read.extend_from_slice(text);
        }
        let client = self
            .connection(who)
            .and_then(|id| self.game.clients.get_mut(&id));
        if let Some(client) = client {
            client.tell(text);
        }
    }

    fn watches(&self, who: CharacterId) -> bool {
        let Some(Kind::Monster(number)) = self.game.world.character(who).map(|is| is.kind()) else {
            return false;
        };
        self.game.programs.old().has(number, Trigger::Act)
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

    fn log(&mut self, text: &[u8]) {
        self.game.log(text);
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
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        if let Some(sent) = self.sessions.read(&name, text.to_vec(), reader) {
            self.game.sends(sent);
        }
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

impl<P> Sweeps for Play<'_, P> {
    fn wake(&mut self, zone: ZoneNumber) {
        let (zones, mut parts) = self.game.zones_and_parts();
        if let Some(going) = zones.visit(zone, &mut parts) {
            self.go_on(going);
        }
    }
}

impl<P> Peace for Play<'_, P> {
    fn has_peace(&self) -> bool {
        true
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
        i32::try_from(self.game.absent.hours(who)).unwrap_or(i32::MAX)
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

    fn write_on(&mut self, _: CharacterId, _: ItemId) {
        self.is_missing(Part::WritingOnThings);
    }
}

impl<P> Doorkeeping for Play<'_, P> {
    fn sessions(&mut self) -> &mut Sessions {
        self.sessions
    }

    fn sends(&mut self, sent: Vec<Sent>) {
        for sent in sent {
            self.game.sends(sent);
        }
    }

    fn turns_out(&mut self, who: CharacterId, word: &[u8]) {
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        if let Some(sent) = self.sessions.turn_out(&name, word, self.game) {
            self.game.sends(sent);
        }
    }

    fn closes(&mut self, connection: Id) {
        let sent = self.sessions.close(connection, self.game);
        self.game.sends(sent);
    }

    fn outside(&mut self) -> &mut impl Outside {
        self.game
    }

    fn deletes(&mut self, player: &Name) -> Option<Deleted> {
        let gone = self.game.deletes(player)?;
        self.sessions.was_deleted(player, self.game);
        Some(gone)
    }

    fn bans(&self) -> &Bans {
        &self.game.bans
    }

    fn keeps(&mut self, bans: Bans) -> bool {
        if let Err(not) = self.game.files.write_bans(&bans) {
            self.game.log(not.why.as_bytes());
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
        let Game {
            boards,
            files,
            heart,
            ..
        } = &mut *self.game;
        (boards, files.boards(heart.now()))
    }

    fn is_written_on(&self, board: BoardNumber) -> bool {
        self.sessions.writes_on(board)
    }

    fn begins(&mut self, who: CharacterId, draft: Draft) {
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        // The board has asked whether somebody else writes on it.
        if let Ok(Some(sent)) = self.sessions.write_on_board(&name, draft, self.game) {
            self.game.sends(sent);
        }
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
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        if let Some(sent) = self.sessions.write_notice(&name, notice, self.game) {
            self.game.sends(sent);
        }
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
        let number = CommandNumber(u16::from(direction.number()) + 1);
        ask_specials(&mut Acting::of(self, who, Whose::HANDED_ON), number, b"").is_some()
    }

    fn trap(&mut self, who: CharacterId, _: Direction) -> bool {
        let world = &self.game.world;
        let is_trap = |item: &ItemId| {
            let is = world.item(*item);
            is.is_some_and(|is| is.kind.known() == Some(game::world::code::ItemKind::Trap))
        };
        let room = world.room_of(who).map(Place::Room);
        if room.is_some_and(|room| world.items_in(room).any(|item| is_trap(&item))) {
            self.is_missing(Part::Traps);
        }
        false
    }

    fn breaks_free(&mut self, _: CharacterId) -> bool {
        self.is_missing(Part::Webs);
        false
    }

    fn stays_mounted(&mut self, _: CharacterId) -> bool {
        self.is_missing(Part::Riding);
        true
    }

    fn stumble(&mut self) -> Direction {
        let number = self.game.random.number_range(1, 4);
        Direction::from_number(i64::from(number) - 1).unwrap_or(Direction::North)
    }

    fn fall_off(&mut self, _: CharacterId, _: CharacterId) {
        self.is_missing(Part::Riding);
    }

    fn run_entry(&mut self, who: CharacterId) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs.old().entry(self, moment, who);
        programs.entry(self, moment, who);
    }

    fn run_greetings(&mut self, who: CharacterId) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs.old().greet(self, moment, who);
        programs.greet(self, moment, who);
    }
}

// ---- Things ----

impl<P> carrying::Scene for Play<'_, P> {
    fn springs(&mut self, _: CharacterId, item: ItemId) -> bool {
        let is = self.game.world.item(item);
        let is_set = |is: &Item| is.kind.known() == Some(ItemKind::Trap) && is.values[3] > 0;
        if is.is_some_and(is_set) {
            self.is_missing(Part::Traps);
        }
        false
    }
}

impl<P> Handling for Play<'_, P> {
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
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        if let Some(sent) = self.sessions.leaves_the_board(&name, self.game) {
            self.game.sends(sent);
        }
    }
}

impl<P> lightning::Scene for Play<'_, P> {
    fn dies(&mut self, death: Settled) {
        fight::dies(self, death);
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

    fn leaves_a_charge(&mut self, _: CharacterId, _: CharacterId, _: Skill) {
        self.is_missing(Part::Charges);
    }

    fn calls(&mut self, kind: MonsterNumber) -> Result<CharacterId, live::Missing> {
        newcomers::monster(kind, &mut self.parts())
    }

    fn last_save(&mut self, name: &Name) -> Option<Writable> {
        self.game.save_of(name).ok().flatten()
    }

    fn says(&mut self, who: CharacterId, words: &'static str) {
        speech::say(self, who, words.as_bytes(), speech::Tone::Plain);
    }

    fn copies(&mut self, item: ItemId, for_whom: CharacterId) -> Result<ItemId, CannotPut> {
        newcomers::copy(item, Place::Carried(for_whom), &mut self.parts())
    }

    fn notices(&mut self, monster: CharacterId, caster: CharacterId, spell: Skill) {
        let (programs, moment) = (self.programs(), &mut Moment::begins());
        programs
            .old()
            .spell(self, moment, monster, caster, spell.number().into());
    }
}

impl Played for Play<'_, Doer> {
    fn player(&self) -> CharacterId {
        self.by.who
    }

    fn whose(&self) -> Whose {
        self.by.whose
    }
}

impl<P> monsters::Scene for Play<'_, P> {
    fn procedure(&mut self, who: CharacterId) -> Result<Procedure, Gone> {
        let here = self.game.world.still_there(who)?;
        match procedures::of(&self.game.world, who) {
            None => return Ok(Procedure::Missing),
            // A pool waits for whoever looks into it, one that a shifter melted into, too, and the emperor
            // for whoever bows.
            Some(Compiled::AstralPool | Compiled::LiquidProc | Compiled::MobHeroRing) => {}
            Some(Compiled::CocoonProc) => {
                shapes::regenerates(self, who);
                return Ok(Procedure::Everything(here));
            }
            // In peace a keeper has nothing to do but for whoever types a command. In a fight they call the
            // guards and fight as a warrior does: whoever brings the rounds here has to count that as missing,
            // until `procedures` can do it.
            Some(Compiled::ShopKeeper) => {}
            Some(Compiled::Herohunter) => return wraiths::in_peace(self, who),
            Some(Compiled::Receptionist) => {
                let did = inn::idles(self, who);
                let here = self.game.world.still_there(who)?;
                return Ok(match did {
                    true => Procedure::Everything(here),
                    false => Procedure::GoesOn(here),
                });
            }
            Some(_) => self.is_missing(Part::SpecialProcedures),
        }
        Ok(Procedure::GoesOn(here))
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
            self.game.log(format!("{}: {why}", note.file()).as_bytes());
        }
        written.is_ok()
    }

    fn last_notes(&mut self, note: Note) -> End {
        let end = self.game.files.last_notes(note);
        end.unwrap_or_else(|why| {
            self.game.log(format!("{}: {why}", note.file()).as_bytes());
            End::default()
        })
    }
}

impl<P> saving::Saving for Play<'_, P> {
    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        self.game.keep(save)
    }
}

impl<P> Mailing for Play<'_, P> {
    fn letters(&mut self) -> impl Letters {
        self.game.files.of_players(self.game.heart.now())
    }

    fn puts_back(&mut self, item: Item, to: Place) -> Result<ItemId, CannotPut> {
        newcomers::known_item(item, to, &mut self.parts())
    }
}

impl<P> Paging for Play<'_, P> {
    fn messages(&mut self) -> &mut Messages {
        &mut self.game.messages
    }

    fn trust_in_save(&mut self, who: &Name) -> Option<Trust> {
        let save = self.game.save_of(who).ok()??;
        Some(Trust::from_number(save.save().character.trust))
    }
}

impl<P> presence::Scene for Play<'_, P> {
    fn begins_to_read(&mut self, who: CharacterId) {
        self.game.arrives = Some((who, Vec::new()));
    }

    fn has_left(&mut self, account: Account) {
        if let Some(sent) = self.sessions.left_the_world(account, self.game) {
            self.game.sends(sent);
        }
    }

    fn is_now(&mut self, player: &Name, standing: Standing) {
        self.sessions.was_saved(player, standing);
    }

    fn stops_writing(&mut self, who: CharacterId) {
        let Some(name) = self.player_in(who).cloned() else {
            return;
        };
        if let Some(sent) = self.sessions.stop_writing(&name) {
            self.game.sends(sent);
        }
    }

    fn gets(&mut self, who: CharacterId, item: ItemNumber) {
        let to = Place::Carried(who);
        if let Err(why) = newcomers::item(item, to, &mut self.parts()) {
            self.game
                .log(format!("No {item} for a newcomer: {why:?}").as_bytes());
        }
    }

    /// Nobody can sell or bid yet.
    fn is_in_the_auction(&self, _: CharacterId) -> bool {
        false
    }

    fn leaves_the_auction(&mut self, _: CharacterId) {}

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
