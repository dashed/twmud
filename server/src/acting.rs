//! One line of one character, whoever has typed it or wants it done: what
//! [`interpret`](game::commands::interpret) asks about them and those around them.

use game::commands::{
    Actor, Alias, Call, CommandNumber, Groups, Hearers, Holder, Log, Outcome, Real, Scene, Speaker,
    Watched, Words, interpret,
};
use game::idle;
use game::movement::{self, come_into};
use game::slot::Slot;
use game::telling::{Attention, Telling};
use game::world::flags::{AffectFlags, PlayerFlags};
use game::world::live::{CharacterId, ItemId, Kind, Place, RoomId};
use game::world::number::RoomNumber;
use rules::position::Position;

use crate::game::Called;
use crate::handlers::{self, Given};
use crate::missing::{Missing, Part};
use crate::play::Play;
use crate::specials;

/// Where somebody is put who types something and is nowhere.
const TEMPLE: RoomNumber = RoomNumber(3001);
/// The trust from which on the log keeps no commands: `HIGH_LOG_ALL` is one less.
const NOT_WATCHED: i8 = 10;

pub struct Acting<'a> {
    play: Play<'a>,
    who: CharacterId,
    /// Those of the player, as the line began.
    aliases: Vec<Alias>,
}

/// Who hears a line, before it is known to be a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Room(RoomId),
    Monster(CharacterId),
    Item(ItemId),
}

/// Where one of them is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Room(RoomId),
    Monsters(RoomId),
    Items(Place),
}

impl<'a> Acting<'a> {
    pub fn of(play: &'a mut Play<'_>, who: CharacterId) -> Acting<'a> {
        let player = play.game.world.player_of(who);
        let aliases = player.map(|player| player.settings.aliases.iter());
        let aliases = aliases.into_iter().flatten().map(|alias| Alias {
            word: alias.word().as_bytes().to_vec(),
            line: alias.line().as_bytes().to_vec(),
        });
        Acting {
            aliases: aliases.collect(),
            play: Play {
                sessions: play.sessions,
                game: play.game,
            },
            who,
        }
    }

    pub fn does(&mut self, line: &[u8]) -> Outcome {
        interpret(self, line)
    }

    fn has_programs(&self, owner: Owner) -> bool {
        let world = &self.play.game.world;
        let programs = world.programs();
        match owner {
            Owner::Room(room) => {
                let number = world.room(room).map(|room| room.number());
                number.is_some_and(|number| programs.rooms.contains_key(&number))
            }
            Owner::Monster(who) => match world.character(who).map(|is| is.kind()) {
                Some(Kind::Monster(number)) => programs.monsters.contains_key(&number),
                _ => false,
            },
            Owner::Item(item) => {
                let number = world.item(item).map(|item| item.number());
                number.is_some_and(|number| programs.items.contains_key(&number))
            }
        }
    }
}

impl Hearers for Acting<'_> {
    type Owner = Owner;
    type List = List;

    fn speaker(&self) -> Option<Speaker> {
        let world = &self.play.game.world;
        Some(Speaker {
            player: world.character(self.who)?.is_player(),
            somewhere: world.room_of(self.who).is_some(),
        })
    }

    fn lists(&self, holder: Holder) -> Vec<List> {
        let who = self.who;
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
                people.map(Owner::Monster).collect()
            }
            List::Items(place) => world.items_in(place).map(Owner::Item).collect(),
        }
    }

    fn list_of(&self, owner: Owner) -> Option<List> {
        let world = &self.play.game.world;
        match owner {
            Owner::Room(room) => Some(List::Room(room)),
            Owner::Monster(who) => world.room_of(who).map(List::Monsters),
            Owner::Item(item) => world.place(item).map(List::Items),
        }
    }

    fn program(&mut self, owner: Owner, _: &Words) -> Option<i64> {
        if self.has_programs(owner) {
            self.play.is_missing(Part::CommandPrograms);
        }
        None
    }
}

impl Scene for Acting<'_> {
    fn actor(&self) -> Option<Actor> {
        let world = &self.play.game.world;
        let is = world.character(self.who)?;
        let real = world.character(world.who_is(self.who))?;
        let player = real.player();
        let flags = world.chosen(self.who);
        let has = world.flags_of(self.who).unwrap_or_default().affected;
        let own_trust = is.player().map_or(0, |player| player.rank.trust);
        let watched = match own_trust {
            _ if flags.has(PlayerFlags::LOGALL) => Watched::ByAGod,
            1..NOT_WATCHED => Watched::AsAGod,
            _ => Watched::No,
        };
        Some(Actor {
            // Only `freeze` makes somebody so.
            frozen: false,
            connected: game::telling::Connections::attention(&self.play, self.who)
                != Attention::Away,
            away: flags.has(PlayerFlags::AFK),
            hidden: movement::hides(world, self.who),
            paralysed: has.has(AffectFlags::PARALYSIS),
            position: is.life().position().known(),
            watched,
            real: Real {
                level: real.life().level(),
                trust: player.map_or(0, |player| player.rank.trust),
                groups: Groups(player.map_or(0, |player| player.rank.god.commands.into())),
            },
        })
    }

    fn aliases(&self) -> &[Alias] {
        &self.aliases
    }

    fn begin(&mut self) {
        let world = &mut self.play.game.world;
        let mount = world.mount(self.who);
        if mount.is_some_and(|mount| world.room_of(mount) != world.room_of(self.who)) {
            world.dismount(self.who, Position::Standing);
        }
    }

    fn special(&mut self, owner: Owner, command: CommandNumber, argument: &[u8]) -> bool {
        specials::takes(&mut self.play, owner, self.who, command, argument)
    }

    fn place(&mut self) {
        if let Some(temple) = self.play.game.world.find_room(TEMPLE) {
            let _ = come_into(&mut self.play, self.who, temple);
        }
    }

    fn come_back(&mut self) {
        idle::goes_away(&mut self.play, self.who);
    }

    fn betray(&mut self) {
        movement::betray(&mut self.play, self.who);
    }

    fn tell(&mut self, text: &'static str) {
        self.play.tell(self.who, text);
    }

    fn log(&mut self, log: Log, line: &[u8]) {
        let game = &mut *self.play.game;
        let world = &game.world;
        if log == Log::Recent {
            let entry = log.entry(world.name_of(self.who).unwrap_or_default(), line);
            return game.last_lines.add(entry);
        }
        let name = world.name_of(world.who_is(self.who)).unwrap_or_default();
        game.log(&log.entry(name, line));
    }

    fn run(&mut self, call: Call) {
        let given = Given {
            who: self.who,
            number: call.command().number(),
            argument: call.argument(),
        };
        let handler = call.command().handler();
        match handlers::doing(handler) {
            Some(does) => {
                self.play.game.called.insert(Called::Command(handler));
                does(&mut self.play, &given);
            }
            None => {
                self.play.game.missing.asks(Missing::Commands(handler));
                self.play.tell(self.who, handlers::MISSING);
            }
        }
    }
}
