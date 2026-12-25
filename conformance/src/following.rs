//! The commands about whom somebody goes with, tells something or gives an order, in the land of
//! [`telling`](crate::telling) on the side of `game`. Orders go through its interpreter.

use game::commands::{
    self, Actor, Alias, BETRAYED, Call, CommandNumber, Group, Groups, Handler, Holder, Log, Real,
    Watched, Words, interpret,
};
use game::effects::change::Flags;
use game::following::{self, Manner, Obeying};
use game::sight::View;
use game::telling::{Act, Attention, Connections, Stage, Telling, To};
use game::tells::{self, Manners, Talking};
use game::world::flags::AffectFlags;
use game::world::live::{CharacterId, Kind};

use crate::telling::Ours;

pub const PLR_ECHO: i64 = 1 << 9;
pub const PLR_NOSHOUT: i64 = 1 << 14;
pub const PLR_NOTELL: i64 = 1 << 16;
pub const PLR_AFK: i64 = 1 << 18;
pub const AFF_GROUP: i64 = 1 << 8;

/// `shadow`, which the C++ server knows from `follow` by its number.
const SHADOW: CommandNumber = CommandNumber(447);

/// Somebody types one of these commands. False if it is another one.
pub(crate) fn obey(
    ours: &mut Ours,
    who: CharacterId,
    handler: Handler,
    number: CommandNumber,
    argument: &[u8],
) -> bool {
    match handler {
        Handler::Follow => {
            let manner = match number {
                SHADOW => Manner::Shadowing,
                _ => Manner::Openly,
            };
            following::follow(ours, who, argument, manner);
        }
        Handler::Lose => following::lose(ours, who, argument),
        Handler::Group => following::group(ours, who, argument),
        Handler::Split => following::split(ours, who, argument),
        Handler::Order => following::order(ours, who, argument),
        Handler::Tell => tells::tell(ours, who, argument),
        Handler::Reply => tells::reply(ours, who, argument),
        Handler::TellGroup => tells::tell_group(ours, who, argument),
        _ => return false,
    }
    true
}

impl Talking for Ours<'_> {
    fn manners(&self, who: CharacterId) -> Manners {
        let has = |flag| self.land.about(who).flags & flag != 0;
        Manners {
            refuses_tells: has(PLR_NOTELL),
            is_away: has(PLR_AFK) && !self.back.contains(&who),
            reads_own_words: has(PLR_ECHO),
            may_not_shout: has(PLR_NOSHOUT),
        }
    }
}

impl Obeying for Ours<'_> {
    fn does(&mut self, who: CharacterId, line: &[u8]) {
        interpret(&mut Body { ours: self, who }, line);
    }
}

/// Somebody who gets a line. Nothing here has a program or a special procedure, nobody rides who is
/// told something, and nobody has an alias.
struct Body<'a, 'b> {
    ours: &'a mut Ours<'b>,
    who: CharacterId,
}

impl commands::Hearers for Body<'_, '_> {
    type Owner = ();
    type List = ();

    fn speaker(&self) -> Option<commands::Speaker> {
        let world = self.ours.world();
        Some(commands::Speaker {
            player: world.character(self.who)?.is_player(),
            somewhere: world.room_of(self.who).is_some(),
        })
    }

    fn lists(&self, _: Holder) -> Vec<()> {
        Vec::new()
    }

    fn members(&self, (): ()) -> Vec<()> {
        Vec::new()
    }

    fn list_of(&self, (): ()) -> Option<()> {
        None
    }

    fn program(&mut self, (): (), _: &Words) -> Option<i64> {
        None
    }
}

impl commands::Scene for Body<'_, '_> {
    fn actor(&self) -> Option<Actor> {
        let world = self.ours.world();
        let is = world.character(self.who)?;
        let flags = world.flags_of(self.who)?.affected;
        let behind = world.who_is(self.who);
        let real = self.ours.rank(behind);
        let groups = match real.sees_everybody {
            true => 1 << Group::High as u32,
            false => 0,
        };
        Some(Actor {
            frozen: false,
            connected: self.ours.attention(self.who) != Attention::Away,
            away: self.ours.manners(self.who).is_away,
            hidden: flags.has(AffectFlags::HIDE),
            paralysed: flags.has(AffectFlags::PARALYSIS),
            position: is.life().position().known(),
            watched: match is.kind() {
                Kind::Player if self.ours.rank(self.who).trust != 0 => Watched::AsAGod,
                _ => Watched::No,
            },
            real: Real {
                level: world.character(behind)?.life().level(),
                trust: real.trust as i8,
                groups: Groups(groups),
            },
        })
    }

    fn aliases(&self) -> &[Alias] {
        &[]
    }

    fn begin(&mut self) {}

    fn special(&mut self, (): (), _: CommandNumber, _: &[u8]) -> bool {
        false
    }

    fn place(&mut self) {
        unreachable!("whoever gets an order is where the other one is")
    }

    fn come_back(&mut self) {
        let who = self.who;
        self.ours.back.push(who);
        self.ours.tell(who, "You return to the keyboard.\n\r");
        let world = self.ours.world();
        let room = world.room_of(who).expect("an order reaches who is here");
        let others: Vec<_> = world.people(room).filter(|one| *one != who).collect();
        for other in others {
            let text = Act::new("$n returns to the keyboard.", who).towards(other);
            self.ours.act(&text, To::Other);
        }
    }

    fn betray(&mut self) {
        let [them, others] = BETRAYED;
        let mut effects = self.ours.world_mut().effects_mut(self.who).unwrap();
        effects.clear(Flags::affected(AffectFlags::HIDE));
        // Whoever does not see themselves is not told, either.
        self.ours.act(&Act::new(them, self.who).hidden(), To::Actor);
        self.ours
            .act(&Act::new(others, self.who).hidden(), To::Room);
    }

    fn tell(&mut self, text: &'static str) {
        self.ours.tell(self.who, text);
    }

    /// Both only write what has been typed.
    fn log(&mut self, _: Log, _: &[u8]) {}

    fn run(&mut self, call: Call) {
        let command = call.command();
        let (handler, number) = (command.handler(), command.number());
        // For a monster it does nothing: `do_quit`.
        if handler == Handler::Quit {
            return;
        }
        let is_known = obey(self.ours, self.who, handler, number, call.argument());
        assert!(is_known, "nobody is told to {} here", command.name());
    }
}
