//! One line of one character, whoever has typed it or wants it done: what
//! [`interpret`](game::commands::interpret) asks about them and those around them.

use game::commands::{
    Actor, Call, CommandNumber, Groups, Hearers, Holder, Log, Outcome, Rights, Scene, Speaker,
    TypedLine, Watched, Whose, Words, interpret,
};
use game::idle;
use game::moment;
use game::movement::{self, come_into};
use game::program::{self, ActingIn, CommandLine};
use game::skills::Played;
use game::slot::Slot;
use game::telling::{Attention, Telling};
use game::world::flags::{AffectFlags, PlayerFlags};
use game::world::live::{Aliases, Character, CharacterId, ItemId, Kind, Place, RoomId, Settled};
use game::world::number::RoomNumber;

use crate::game::Called;
use crate::handlers::{self, Given};
use crate::play::{Doer, Play};
use crate::specials;

/// The trust from which on the log keeps no commands: `HIGH_LOG_ALL` is one less.
const NOT_WATCHED: i8 = 10;

enum Source<'a> {
    Typed(&'a TypedLine),
    Program,
    Other,
}

pub struct Acting<'a> {
    play: Play<'a, Doer>,
    /// Only on the outer command of an actual line. Nothing keeps the text.
    source: Source<'a>,
    /// Their death, while it is being told. Only their own program can use it. See
    /// [`game::moment::Acting`].
    dies: Option<&'a Settled>,
}

/// Who hears a line, before it is known to be a command.
pub type Owner = program::Owner<CharacterId, ItemId, RoomId>;

/// Where one of them is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Room(RoomId),
    Monsters(RoomId),
    Items(Place),
}

impl<'a> Acting<'a> {
    pub fn of<P>(play: &'a mut Play<'_, P>, who: CharacterId, whose: Whose) -> Acting<'a> {
        Acting {
            play: play.playing_as(who, whose),
            source: Source::Other,
            dies: None,
        }
    }

    pub(crate) fn typed(mut self, line: &'a TypedLine) {
        self.source = Source::Typed(line);
        self.does(line);
    }

    /// Whoever a program has do something, also while they die.
    pub fn by<P>(play: &'a mut Play<'_, P>, who: &'a ActingIn<'_, Play<'_, P>>) -> Acting<'a> {
        let (who, dies) = match who {
            moment::Acting::Lives(who) => (who.id(), None),
            moment::Acting::Dies(who) => (who.id(), Some(who.death())),
        };
        Acting {
            source: Source::Program,
            dies,
            ..Acting::of(play, who, Whose::HANDED_ON)
        }
    }

    /// None: nothing, as too much is inside each other already. The log has that.
    pub fn does(&mut self, line: &[u8]) -> Option<Outcome> {
        self.carries_out(CommandLine::Plain(line))
    }

    fn carries_out(&mut self, line: CommandLine<'_>) -> Option<Outcome> {
        if self.interrupted() {
            return None;
        }
        let whose = self.play.whose();
        let programs = self.play.programs();
        let _level = programs.room_for_a_command(&mut self.play, &line)?;
        Some(interpret(self, line.bytes(), whose))
    }
}

/// The line after substitution belongs to whoever sent the first one, even while they die.
pub(crate) fn vprint(play: &mut Play<'_, Doer>, given: Given<'_>) {
    let line = CommandLine::vprint(&play.game.world, given.who, given.argument);
    let mut again = Acting {
        dies: given.death,
        ..Acting::of(play, given.who, given.call.whose())
    };
    again.carries_out(line);
}

fn rights(is: &Character) -> Rights {
    let rank = is.player().map(|player| &player.rank);
    Rights {
        level: is.life().level(),
        trust: rank.map_or(0, |rank| rank.trust),
        groups: Groups(rank.map_or(0, |rank| rank.god.commands.into())),
    }
}

impl Hearers for Acting<'_> {
    type Owner = Owner;
    type List = List;

    fn interrupted(&self) -> bool {
        self.play.game.files.reserved_player().is_some()
    }

    fn speaker(&self) -> Option<Speaker> {
        let who = self.play.player();
        let world = &self.play.game.world;
        Some(Speaker {
            player: world.character(who)?.is_player(),
            somewhere: world.room_of(who).is_some(),
        })
    }

    fn lists(&self, holder: Holder) -> Vec<List> {
        let who = self.play.player();
        let Some(room) = self.play.game.world.room_of(who) else {
            return Vec::new();
        };
        let items = |place| vec![List::Items(place)];
        match holder {
            Holder::Room => vec![List::Room(room)],
            Holder::Monsters => vec![List::Monsters(room)],
            Holder::Floor => items(Place::Room(room)),
            Holder::Carried => items(Place::Carried(who)),
            Holder::Worn => {
                let slots = Slot::ALL.iter();
                let worn = slots.map(|slot| List::Items(Place::Worn(who, *slot)));
                worn.collect()
            }
        }
    }

    fn members(&self, list: List) -> Vec<Owner> {
        let world = &self.play.game.world;
        match list {
            List::Room(room) => vec![Owner::Room(room)],
            List::Monsters(room) => {
                let is_monster = |who: &CharacterId| {
                    let is = world.character(*who);
                    is.is_some_and(|is| is.kind() != Kind::Player)
                };
                let people = world.people(room).filter(is_monster);
                people.map(Owner::Character).collect()
            }
            List::Items(place) => world.items_in(place).map(Owner::Item).collect(),
        }
    }

    fn list_of(&self, owner: Owner) -> Option<List> {
        let world = &self.play.game.world;
        match owner {
            Owner::Room(room) => Some(List::Room(room)),
            Owner::Character(who) => world.room_of(who).map(List::Monsters),
            Owner::Item(item) => world.place(item).map(List::Items),
        }
    }

    fn program(&mut self, owner: Owner, words: &Words) -> Option<i64> {
        self.play.hears_a_line(owner, self.play.player(), words)
    }
}

impl Scene for Acting<'_> {
    fn actor(&self) -> Option<Actor> {
        let who = self.play.player();
        let world = &self.play.game.world;
        let is = world.character(who)?;
        let behind = world.character(world.who_is(who))?;
        let flags = world.chosen(who);
        let has = world.flags_of(who).unwrap_or_default().affected;
        let own_trust = is.player().map_or(0, |player| player.rank.trust);
        let watched = match own_trust {
            _ if flags.has(PlayerFlags::LOGALL) => Watched::ByAGod,
            1..NOT_WATCHED => Watched::AsAGod,
            _ => Watched::No,
        };
        Some(Actor {
            frozen: world.is_frozen(who),
            connected: game::telling::Connections::attention(&self.play, who) != Attention::Away,
            away: flags.has(PlayerFlags::AFK),
            hidden: movement::hides(world, who),
            paralysed: has.has(AffectFlags::PARALYSIS),
            position: self.play.last_words.command_position(
                world,
                who,
                self.dies,
                is.life().position().known(),
            ),
            watched,
            own: rights(is),
            behind: rights(behind),
        })
    }

    fn aliases(&self) -> Option<&Aliases> {
        let player = self.play.game.world.player_of(self.play.player());
        player.map(|player| &player.settings.aliases)
    }

    fn has_specials(&self) -> bool {
        self.play.game.world.has_specials()
    }

    fn special(&mut self, owner: Owner, command: CommandNumber, argument: &[u8]) -> bool {
        let who = self.play.player();
        specials::takes(&mut self.play, owner, who, command, argument)
    }

    fn place(&mut self) {
        if let Some(portal) = self.play.game.world.find_room(RoomNumber::PORTAL) {
            let who = self.play.player();
            let _ = come_into(&mut self.play, who, portal);
        }
    }

    fn come_back(&mut self) {
        let who = self.play.player();
        idle::goes_away(&mut self.play, who);
    }

    fn betray(&mut self) {
        let who = self.play.player();
        movement::betray(&mut self.play, who);
    }

    fn tell(&mut self, text: &'static str) {
        self.play.tell(self.play.player(), text);
    }

    fn log(&mut self, log: Log, line: &[u8]) {
        let who = self.play.player();
        let game = &mut *self.play.game;
        let world = &game.world;
        if log == Log::Recent {
            let entry = log.entry(world.name_of(who).unwrap_or_default(), line);
            return game.last_lines.add(entry);
        }
        let who = world.who_is(who);
        let entry = log.entry(world.name_of(who).unwrap_or_default(), line);
        game.log(&entry);
    }

    fn run(&mut self, call: Call) {
        // A command heard by a program may already have put two names on hold.
        if self.interrupted() {
            return;
        }
        let handler = call.command().handler();
        let given = Given {
            who: self.play.player(),
            number: call.command().number(),
            argument: call.argument(),
            call,
            death: self.dies,
        };
        match handlers::doing(handler) {
            Some(does) => {
                self.play.game.called.insert(Called::Command(handler));
                let command = given.call.command();
                // Count literal spellings only. An abbreviation can run the
                // handler, as can an alias, a program or a nested command.
                if let Source::Typed(line) = self.source
                    && let Some(rest) = line.strip_prefix(command.name().as_bytes())
                    && (rest.is_empty() || rest.starts_with(b" "))
                {
                    self.play.game.called.insert(Called::Typed(command));
                }
                if let Source::Program = self.source
                    && let Some(actor) = self.play.game.world.character(given.who)
                    && !actor.is_player()
                    && game::telling::Connections::attention(&self.play, given.who)
                        == Attention::Away
                {
                    self.play.game.called.insert(Called::ByProgram(command));
                }
                does(&mut self.play, given);
            }
            None if handlers::LEFT_OUT.contains(&handler) => {
                self.play.tell(self.play.player(), handlers::NO_IDENT);
            }
            None => {
                self.play.game.missing.asks(handler);
                self.play.tell(self.play.player(), handlers::MISSING);
            }
        }
    }
}
