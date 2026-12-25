//! The game as its parts see it: everything that one of them asks for about anybody is answered
//! here, from the world and from the connections. This is the one type that has all of these traits.

use std::rc::Rc;

use game::calendar::UnixTime;
use game::channels::{Blocked, Listening};
use game::commands::{CommandNumber, Group, Groups, ask_specials};
use game::effects::texts::NoText;
use game::effects::{EffectId, lasting::Due};
use game::fight::{Blow, Flees, Strikes};
use game::looking::{self, Eyes, Face, Habits};
use game::monsters::Procedure;
use game::movement::come_into;
use game::peace::Peace;
use game::player::{self, ToWrite};
use game::random::{Chances, Random};
use game::session::{Account, Id, Name, Pager, Reader, Sessions, Standing};
use game::sight::{Rank, View};
use game::telling::{Act, Attention, Connections, Noticed, Pages, Stage, Telling, To};
use game::tells::{Manners, Talking};
use game::world::flags::{MonsterFlags, PlayerFlags};
use game::world::live::due::Now;
use game::world::live::{CharacterId, Gone, Here, Place, RoomId, Settled, Things, World};
use game::world::number::{Direction, ItemNumber, RoomNumber, ZoneNumber};
use game::world::template::Trigger;
use game::world::text::Text;
use game::zones::{Event, Going, Sweeps, reset, sweep};
use game::{
    class::Class, following, hunt, lightning, monsters, movement, newcomers, presence, recovery,
    sounds, speech,
};

use crate::acting::Acting;
use crate::game::{Game, Timer};
use crate::missing::Part;
use crate::texts::Texts;

/// Where whoever is in the way of a sweep goes.
const VOID: RoomNumber = RoomNumber(0);

/// Both halves of what there is. Whoever has them makes one of these for as long as something is
/// done.
pub struct Play<'a> {
    pub sessions: &'a mut Sessions,
    pub game: &'a mut Game,
}

impl Play<'_> {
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

    fn connection(&self, body: CharacterId) -> Option<Id> {
        self.sessions.controller(self.player_in(body)?)
    }

    fn arrives(&self, who: CharacterId) -> bool {
        let arrives = self.game.arrives.as_ref();
        arrives.is_some_and(|(one, _)| *one == who)
    }

    /// `specials.flags`: what a player has chosen counts in any body, and a monster has one of them.
    fn flags(&self, who: CharacterId) -> PlayerFlags {
        let player = self.game.world.player_of(who);
        player.map_or(PlayerFlags::ECHO, |player| player.settings.flags)
    }

    fn has_class(&self, who: CharacterId, class: Class) -> bool {
        let player = self.game.world.player_of(who);
        player.is_some_and(|player| player.learned.classes >> class as u8 & 1 != 0)
    }

    fn has_flag(&self, who: CharacterId, flag: MonsterFlags) -> bool {
        let is = self.game.world.character(who);
        is.is_some_and(|is| is.traits().flags.has(flag))
    }

    fn reader(&self, who: CharacterId) -> Reader {
        player::reader(self.flags(who))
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
            let Game {
                zones,
                world,
                heart,
                random,
                ..
            } = &mut *self.game;
            match zones.advance(&going, world, heart, random) {
                None => return,
                Some(Event::Reset(event)) => self.is_reset(event),
                Some(Event::Sweep(event)) => self.is_swept(event),
            }
        }
    }

    fn is_reset(&mut self, event: reset::Event) {
        match event {
            reset::Event::Begins(..) | reset::Event::Worn { .. } => {}
            reset::Event::Made(who) => {
                if self.has_flag(who, MonsterFlags::SPEC) {
                    self.is_missing(Part::SpecialProcedures);
                }
            }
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
                following::part(self, who);
                // Whoever is dead already leaves with their death.
                let _ = self.game.world.extract_character(who, Things::Go);
            }
            sweep::Event::Removes(item) => {
                self.game.world.remove_item(item);
            }
            sweep::Event::Banishes(who) => {
                self.game
                    .log(b"clean_one_room: Sending character to the void");
                self.game.world.leave(who);
                if let Some(void) = self.game.world.find_room(VOID) {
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
                let Game {
                    zones,
                    world,
                    heart,
                    random,
                    ..
                } = &mut *self.game;
                let going = zones.due(waiting, empty, world, heart, random);
                self.go_on(going);
            }
            Timer::Sound(sounding) => {
                let Game {
                    world,
                    heart,
                    random,
                    ..
                } = &mut *self.game;
                for heard in sounds::due(sounding, world, heart, random) {
                    self.tell(heard.by, heard.text.as_slice());
                }
            }
            Timer::Decay(item) => {
                if let Some(left) = game::decay::due(item, self) {
                    self.game.heart.in_pulses(0, left.into());
                }
            }
            Timer::Effect(who, effect) => self.effect_is_due(who, effect),
        }
    }

    fn effect_is_due(&mut self, who: CharacterId, id: EffectId) {
        let mut asked = false;
        let now = self.game.world.effect_is_due(who, id, |_, _| {
            asked = true;
            false
        });
        if asked {
            self.is_missing(Part::CharmHolds);
        }
        match now {
            None => {}
            Some(Now::GoesOn(due)) => {
                self.game.heart.in_pulses(due.pulses(), (who, id).into());
            }
            Some(Now::Ended(ended)) => {
                match ended.text {
                    None => {}
                    Some(Ok(text)) => self.tell(who, [text, "\n\r"].concat().as_bytes()),
                    Some(Err(NoText(of))) => {
                        self.game
                            .log(format!("No text for the end of effect {of}").as_bytes());
                    }
                }
                if let Some(leader) = ended.followed {
                    following::is_free(self, who, leader);
                }
                if ended.effect.due() == Due::InARound {
                    self.is_missing(Part::Fights);
                }
            }
        }
    }
}

// ---- What is so ----

impl View for Play<'_> {
    fn world(&self) -> &World {
        &self.game.world
    }

    fn rank(&self, who: CharacterId) -> Rank {
        let flags = self.flags(who);
        let is = self.game.world.character(who);
        let all = Rank {
            masked: flags.has(PlayerFlags::MASK),
            stealthy: flags.has(PlayerFlags::STEALTH),
            brujah: flags.has(PlayerFlags::BRUJAH),
            ..Rank::default()
        };
        // No body but their own has their trust.
        let Some(player) = is.and_then(|is| is.player()) else {
            return all;
        };
        let only = |class: Class| player.learned.classes == 1 << class as u8;
        Rank {
            trust: player.rank.trust.into(),
            sees_everybody: Groups(player.rank.god.commands.into()).has(Group::High),
            unseen_below: player.rank.invisible.into(),
            pure_thief: only(Class::Thief),
            pure_psionicist: only(Class::Psionicist),
            ..all
        }
    }

    /// The server once made all rooms outdoors dark at night, and has that switched off:
    /// `switch_light` in weather.c.
    fn night(&self, _: RoomId) -> bool {
        false
    }
}

impl Connections for Play<'_> {
    fn attention(&self, who: CharacterId) -> Attention {
        if self.arrives(who) {
            return Attention::Reads;
        }
        let Some(name) = self.player_in(who) else {
            return Attention::Away;
        };
        match self.sessions.controller(name) {
            None => Attention::Away,
            Some(_) if self.sessions.is_writing(name) => Attention::Writes,
            Some(_) => Attention::Reads,
        }
    }

    fn sees_colors(&self, who: CharacterId) -> bool {
        self.flags(who).has(PlayerFlags::COLOR)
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
        self.game.has_program(who, &[Trigger::Act])
    }

    fn noticed(&mut self, _: CharacterId, _: Noticed) {
        self.is_missing(Part::MonsterPrograms);
    }

    fn log(&mut self, text: &[u8]) {
        self.game.log(text);
    }
}

impl Pages for Play<'_> {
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

impl Chances for Play<'_> {
    fn random(&mut self) -> &mut impl Random {
        &mut self.game.random
    }
}

impl Stage for Play<'_> {
    fn world_mut(&mut self) -> &mut World {
        &mut self.game.world
    }
}

impl Sweeps for Play<'_> {
    fn wake(&mut self, zone: ZoneNumber) {
        let Game {
            zones,
            world,
            heart,
            random,
            ..
        } = &mut *self.game;
        if let Some(going) = zones.visit(zone, world, heart, random) {
            self.go_on(going);
        }
    }
}

impl Peace for Play<'_> {
    fn has_peace(&self) -> bool {
        true
    }
}

impl Eyes for Play<'_> {
    fn face(&self, who: CharacterId) -> Face {
        let body = recovery::body(self, who, self.game.heart.now());
        Face {
            title: self.title(who),
            is_afk: self.flags(who).has(PlayerFlags::AFK),
            most_hit_points: body.map_or(1, |body| body.most_hit_points()),
        }
    }

    fn habits(&self, who: CharacterId) -> Habits {
        let flags = self.flags(who);
        Habits {
            is_brief: flags.has(PlayerFlags::BRIEF),
            lists_exits: flags.has(PlayerFlags::AUTOEXIT),
            is_paladin: self.has_class(who, Class::Paladin),
            is_thief: self.has_class(who, Class::Thief),
        }
    }

    fn follow_trail(&mut self, who: CharacterId) {
        hunt::look_for_the_trail(self, who);
    }
}

// ---- Speaking ----

impl Talking for Play<'_> {
    fn manners(&self, who: CharacterId) -> Manners {
        let flags = self.flags(who);
        Manners {
            refuses_tells: flags.has(PlayerFlags::NOTELL),
            is_away: flags.has(PlayerFlags::AFK),
            reads_own_words: flags.has(PlayerFlags::ECHO),
            may_not_shout: flags.has(PlayerFlags::NOSHOUT),
        }
    }
}

impl Listening for Play<'_> {
    fn blocked(&self, who: CharacterId) -> Blocked {
        let player = self.game.world.player_of(who);
        player
            .map(|player| player.settings.channels)
            .unwrap_or_default()
    }

    fn block(&mut self, who: CharacterId, blocked: Blocked) {
        if let Some(settings) = self.game.world.settings_mut(who) {
            settings.channels = blocked;
        }
    }

    fn title(&self, who: CharacterId) -> Text {
        let player = self.game.world.player_of(who);
        player
            .map(|player| player.title.as_bytes().into())
            .unwrap_or_default()
    }

    fn has_quests(&self) -> bool {
        self.game.has_quests
    }

    fn set_quests(&mut self, on: bool) {
        self.game.has_quests = on;
    }
}

impl speech::Speaking for Play<'_> {
    fn overhear(&mut self, speaker: CharacterId, _: &[u8]) {
        let world = &self.game.world;
        let hears = |who| self.game.has_program(who, &[Trigger::Speech]);
        let room = world.room_of(speaker);
        if room.is_some_and(|room| world.people(room).any(hears)) {
            self.is_missing(Part::MonsterPrograms);
        }
    }

    fn write_on(&mut self, _: CharacterId, _: game::world::live::ItemId) {
        self.is_missing(Part::WritingOnThings);
    }
}

impl following::Obeying for Play<'_> {
    fn does(&mut self, who: CharacterId, line: &[u8]) {
        Acting::of(self, who).does(line);
    }
}

// ---- Going ----

impl movement::Scene for Play<'_> {
    fn special(&mut self, who: CharacterId, direction: Direction) -> bool {
        let number = CommandNumber(u16::from(direction.number()) + 1);
        ask_specials(&mut Acting::of(self, who), number, b"").is_some()
    }

    fn trap(&mut self, who: CharacterId, _: Direction) -> bool {
        let world = &self.game.world;
        let is_trap = |item: &game::world::live::ItemId| {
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

    fn look(&mut self, who: CharacterId) {
        looking::look(self, who, b"");
    }

    fn die(&mut self, _: CharacterId) {
        self.is_missing(Part::Death);
    }

    fn run_entry(&mut self, who: CharacterId) {
        if self.game.has_program(who, &[Trigger::Entry]) {
            self.is_missing(Part::GreetingPrograms);
        }
    }

    fn run_greetings(&mut self, who: CharacterId) {
        let world = &self.game.world;
        let Some(room) = world.room_of(who) else {
            return;
        };
        let greets = [Trigger::Greet, Trigger::AllGreet];
        if world
            .people(room)
            .any(|one| self.game.has_program(one, &greets))
        {
            self.is_missing(Part::GreetingPrograms);
        }
    }
}

// ---- The hour, the weather and the monsters ----

impl recovery::Scene for Play<'_> {
    fn now(&self) -> UnixTime {
        self.game.heart.now()
    }

    fn idles(&mut self, who: CharacterId) {
        let hours = self.game.idle.entry(who).or_default();
        *hours += 1;
        if *hours > 8 {
            self.is_missing(Part::Idling);
        }
    }
}

impl lightning::Scene for Play<'_> {
    fn dies(&mut self, _: Settled) {
        self.is_missing(Part::Death);
    }
}

/// Without what sees to the dead there are no fights: `game::fight::Scene`.
impl Strikes for Play<'_> {
    fn strikes(&mut self, who: CharacterId, _: CharacterId, _: Blow) -> Result<Here, Gone> {
        self.is_missing(Part::Fights);
        self.game.world.still_there(who)
    }
}

impl Flees for Play<'_> {
    fn flees(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.is_missing(Part::Fights);
        self.game.world.still_there(who)
    }
}

impl monsters::Scene for Play<'_> {
    fn procedure(&mut self, who: CharacterId) -> Result<Procedure, Gone> {
        let here = self.game.world.still_there(who)?;
        self.is_missing(Part::SpecialProcedures);
        // Not `Missing`: it would never be asked again.
        Ok(Procedure::GoesOn(here))
    }

    fn runs_programs(&mut self, who: CharacterId) -> Result<Here, Gone> {
        if self.game.has_program(who, &[Trigger::Rand]) {
            self.is_missing(Part::MonsterPrograms);
        }
        self.game.world.still_there(who)
    }

    /// Nothing is kept for it: [`Connections::noticed`] counts.
    fn remembers(&mut self, who: CharacterId) -> Result<Here, Gone> {
        self.game.world.still_there(who)
    }
}

// ---- Coming and leaving ----

impl presence::Scene for Play<'_> {
    fn now(&self) -> UnixTime {
        self.game.heart.now()
    }

    fn parts(&mut self) -> (&mut World, &mut impl Random) {
        (&mut self.game.world, &mut self.game.random)
    }

    fn keeps(&mut self, save: ToWrite) -> bool {
        self.game.keep(save)
    }

    fn begins_to_read(&mut self, who: CharacterId) {
        self.game.arrives = Some((who, Vec::new()));
    }

    fn has_left(&mut self, account: Account) {
        if let Some(sent) = self.sessions.left_the_world(account) {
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
        let Game {
            world,
            heart,
            random,
            ..
        } = &mut *self.game;
        let to = Place::Carried(who);
        if let Err(why) = newcomers::item(item, to, world, heart, random) {
            self.game
                .log(format!("No {item} for a newcomer: {why:?}").as_bytes());
        }
    }

    /// Nobody can sell or bid yet.
    fn is_in_the_auction(&self, _: CharacterId) -> bool {
        false
    }

    fn leaves_the_auction(&mut self, _: CharacterId) {}

    fn asks_for_mail(&mut self, _: CharacterId) {
        self.is_missing(Part::Mail);
    }

    fn reads_messages(&mut self, _: CharacterId) {
        self.is_missing(Part::Messages);
    }

    fn dies(&mut self, _: CharacterId) {
        self.is_missing(Part::Death);
    }
}
