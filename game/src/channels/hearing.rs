//! Who hears what is said on a channel: the functions `flt_*` of channels.c.

use rules::position::Position;

use super::{Blocked, Channel};
use crate::sounds::is_deaf;
use crate::world::live::{CharacterId, Guild, World};
use crate::world::number::ZoneNumber;
use crate::world::trust::{self, Trust};

/// Whoever wants to spread a rumor needs a higher level.
const NO_RUMORS: u8 = 15;

/// All that counts of somebody for it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hearing {
    blocked: Blocked,
    /// A shape has none.
    trust: Trust,
    level: u8,
    guild: Option<Guild>,
    is_brujah: bool,
    zone: Option<ZoneNumber>,
    /// They are somewhere, and it is not silent there, nor around them.
    has_ears: bool,
    /// At least they rest.
    is_awake: bool,
}

impl Hearing {
    pub(super) fn of(world: &World, who: CharacterId) -> Option<Hearing> {
        let life = world.character(who)?.life();
        let rank = world.rank(who);
        let room = world.room_of(who).and_then(|room| world.room(room));
        Some(Hearing {
            blocked: world.blocked(who),
            trust: rank.trust,
            level: life.level(),
            guild: world.guild_of(who),
            is_brujah: rank.brujah,
            zone: room.map(|room| room.zone),
            has_ears: room.is_some() && !is_deaf(world, who),
            is_awake: life.position().is_above(Position::Sleeping),
        })
    }

    pub(super) fn hears(self, speaker: Hearing, channel: Channel, has_quests: bool) -> bool {
        self.blocked.hears(channel) && self.is_reached_by(speaker, channel, has_quests)
    }

    /// Whether it can reach them, whatever they have blocked.
    pub(super) fn is_reached_by(
        self,
        speaker: Hearing,
        channel: Channel,
        has_quests: bool,
    ) -> bool {
        let hears = self.has_ears && self.is_awake;
        match channel {
            Channel::Think | Channel::Log => self.trust.is_god(),
            Channel::Imp => self.trust > trust::GREAT_GOD,
            Channel::Guild => self.guild.is_some() && self.guild == speaker.guild,
            Channel::Brujah => self.is_brujah && speaker.is_brujah,
            Channel::Auction | Channel::Vote => self.has_ears,
            Channel::Holler => hears && self.zone == speaker.zone,
            Channel::Rumor => hears && speaker.level > NO_RUMORS,
            Channel::Quest => hears && has_quests,
            Channel::Shout
            | Channel::Swear
            | Channel::Trivia
            | Channel::RumorInCharacter
            | Channel::Newbie => hears,
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    fn anybody() -> Hearing {
        let zone = kani::any::<bool>().then(|| ZoneNumber(kani::any()));
        Hearing {
            blocked: Blocked::from_bits(kani::any()),
            trust: Trust::from_number(kani::any()),
            level: kani::any(),
            guild: Guild::from_number(kani::any()),
            is_brujah: kani::any(),
            zone,
            // Whoever is nowhere hears nothing.
            has_ears: zone.is_some() && kani::any(),
            is_awake: kani::any(),
        }
    }

    /// Somebody hears what is said on a channel exactly if they have not blocked it and `flt_*` of
    /// channels.c lets it through. Each of those is written out here from there.
    fn it_is_as_in_the_server(hears: impl FnOnce(Hearing, Hearing, Channel, bool) -> bool) {
        let (ch, vict) = (anybody(), anybody());
        let has_quests: bool = kani::any();
        let n: usize = kani::any();
        kani::assume(n < Channel::ALL.len());
        let channel = Channel::ALL[n];
        let is_heard = hears(vict, ch, channel, has_quests);

        let sound = vict.has_ears;
        let awake = vict.is_awake;
        let lets_through = match channel {
            // No mortal hears what gods say among themselves, nor what the log says.
            Channel::Think => vict.trust.number() != 0,
            Channel::Log => vict.trust.number() != 0,
            Channel::Imp => vict.trust.number() > 7,
            // Nobody hears what is said among others.
            Channel::Guild => match (ch.guild, vict.guild) {
                (Some(one), Some(other)) => one == other,
                _ => false,
            },
            Channel::Brujah => ch.is_brujah && vict.is_brujah,
            // These also reach whoever sleeps.
            Channel::Auction => sound,
            Channel::Vote => sound,
            Channel::Shout => sound && awake,
            Channel::Trivia => sound && awake,
            Channel::Newbie => sound && awake,
            Channel::Swear => sound && awake,
            Channel::RumorInCharacter => sound && awake,
            Channel::Rumor => ch.level > 15 && sound && awake,
            Channel::Holler => match (ch.zone, vict.zone) {
                (Some(one), Some(other)) => sound && awake && one == other,
                _ => false,
            },
            Channel::Quest => has_quests && sound && awake,
        };
        macro_rules! each_can_be_heard {
            ($($name:ident)*) => { $(kani::cover!(is_heard && channel == Channel::$name);)* };
        }
        each_can_be_heard!(
            Think Imp Shout Auction Rumor Log Guild Holler Quest Swear Trivia RumorInCharacter Brujah
            Newbie Vote
        );
        // The channel table in channels.c. Only four entries cost mana.
        let left: i16 = kani::any();
        let about = channel.about();
        use Channel::{Holler, Quest, Shout, Swear};
        let costs = matches!(channel, Shout | Holler | Quest | Swear);
        assert_eq!(about.mana, if costs { 10 } else { 0 });
        assert_eq!(about.lacks_mana(left), costs && left < 10);
        kani::cover!(channel == Channel::Rumor && left < 0 && is_heard);
        kani::cover!(channel == Shout && left == 10 && is_heard);

        let listens = vict.blocked.hears(channel);
        kani::cover!(lets_through && !listens, "somebody has blocked it");
        assert_eq!(is_heard, listens && lets_through);
    }

    #[kani::proof]
    fn it_is_heard_by_those_for_whom_it_is() {
        it_is_as_in_the_server(Hearing::hears);
    }

    /// The proof above can fail: here somebody hears a channel that they have blocked.
    #[kani::proof]
    #[kani::should_panic]
    fn a_blocked_channel_that_is_heard_is_noticed() {
        it_is_as_in_the_server(Hearing::is_reached_by);
    }
}
