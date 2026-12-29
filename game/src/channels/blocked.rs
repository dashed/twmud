//! To which channels somebody does not listen: a word of a save.

use super::Channel;

/// The channels that `deafen` is for: all but those of gods and of the server's log.
const FOR_ALL: [Channel; 12] = [
    Channel::Shout,
    Channel::Auction,
    Channel::Rumor,
    Channel::Guild,
    Channel::Holler,
    Channel::Quest,
    Channel::Swear,
    Channel::Trivia,
    Channel::RumorInCharacter,
    Channel::Brujah,
    Channel::Newbie,
    Channel::Vote,
];

/// The channels that somebody has blocked. Each has a bit of its own, and what a save has in the
/// other bits stays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blocked(i32);

impl Blocked {
    /// As a save has it.
    pub const fn from_bits(bits: i32) -> Blocked {
        Blocked(bits)
    }

    pub const fn bits(self) -> i32 {
        self.0
    }

    pub const fn hears(self, channel: Channel) -> bool {
        self.0 & bit(channel) == 0
    }

    const fn block(&mut self, channel: Channel) {
        self.0 |= bit(channel);
    }

    pub(super) const fn listen(&mut self, channel: Channel) {
        self.0 &= !bit(channel);
    }

    /// They have it on, or have blocked it.
    pub(crate) const fn with(mut self, channel: Channel, on: bool) -> Blocked {
        match on {
            true => self.listen(channel),
            false => self.block(channel),
        }
        self
    }

    /// After somebody has typed the name of a channel. Whoever has blocked it listens to it again. Whoever
    /// has not, and says nothing, blocks it.
    pub(super) const fn typed(mut self, channel: Channel, says_something: bool) -> Blocked {
        if !self.hears(channel) {
            self.listen(channel);
        } else if !says_something {
            self.block(channel);
        }
        self
    }

    /// They block all channels for all, or listen to all of them if they had blocked one. True if
    /// they hear none of them now.
    pub(super) fn deafen(&mut self) -> bool {
        let was_deaf = FOR_ALL.iter().any(|channel| !self.hears(*channel));
        for channel in FOR_ALL {
            match was_deaf {
                true => self.listen(channel),
                false => self.block(channel),
            }
        }
        !was_deaf
    }
}

/// `COM_*` in channels.h.
const fn bit(channel: Channel) -> i32 {
    match channel {
        Channel::Think => 0x1,
        Channel::Imp => 0x2,
        Channel::Shout => 0x4,
        Channel::Auction => 0x8,
        Channel::Rumor => 0x10,
        Channel::Log => 0x20,
        Channel::Guild => 0x40,
        Channel::Holler => 0x80,
        Channel::Quest => 0x100,
        Channel::Swear => 0x200,
        Channel::Trivia => 0x400,
        Channel::RumorInCharacter => 0x800,
        Channel::Brujah => 0x1000,
        Channel::Newbie => 0x2000,
        Channel::Vote => 0x4000,
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::commands::CommandNumber;

    /// Only the entries for do_comm. Auction and Vote have other commands.
    /// The masks come from channels.h. Think and its punctuation share one.
    fn channel_by_number(lookup: impl FnOnce(CommandNumber) -> Option<Channel>) {
        let number = CommandNumber(kani::any());
        kani::cover!(number.0 == 195, "think");
        kani::cover!(number.0 == 500, "the semicolon");
        kani::cover!(number.0 == u16::MAX, "no channel");
        let mask = match number.0 {
            18 => 0x004,
            195 | 500 => 0x001,
            346 => 0x020,
            399 => 0x002,
            416 => 0x010,
            441 => 0x040,
            485 => 0x080,
            503 => 0x100,
            504 => 0x200,
            505 => 0x400,
            542 => 0x800,
            546 => 0x1000,
            548 => 0x2000,
            _ => 0,
        };
        if let Some(channel) = lookup(number) {
            assert!(mask != 0);
            let before = Blocked(kani::any());
            assert!(before.typed(channel, false).bits() == (before.bits() ^ mask));
            assert!(before.typed(channel, true).bits() == (before.bits() & !mask));
        } else {
            assert!(mask == 0);
        }
    }

    #[kani::proof]
    #[kani::unwind(16)]
    fn each_word_changes_its_channel() {
        channel_by_number(Channel::of);
    }

    #[kani::proof]
    #[kani::should_panic]
    #[kani::unwind(16)]
    fn a_thought_on_the_wrong_channel_is_noticed() {
        channel_by_number(|number| match number.0 {
            500 => Some(Channel::Imp),
            _ => Channel::of(number),
        });
    }

    fn any_channel() -> Channel {
        let n: usize = kani::any();
        kani::assume(n < Channel::ALL.len());
        Channel::ALL[n]
    }

    /// Whatever a save has: the name of a channel turns it around, whoever says something on it listens to
    /// it, and no other channel changes, nor what is no channel.
    fn one_channel_alone_changes(typed: impl FnOnce(Blocked, Channel, bool) -> Blocked) {
        let before = Blocked(kani::any());
        let (channel, other) = (any_channel(), any_channel());
        kani::cover!(
            channel != other && !before.hears(other),
            "another is blocked"
        );
        let says_something = kani::any();
        let now = typed(before, channel, says_something);
        assert!(now.hears(channel) == (says_something || !before.hears(channel)));
        assert!(channel == other || now.hears(other) == before.hears(other));
        assert!((now.0 ^ before.0) & !bit(channel) == 0);
    }

    #[kani::proof]
    fn a_channel_is_blocked_by_itself() {
        one_channel_alone_changes(Blocked::typed);
    }

    /// The proof above can fail: here whoever blocks the channel for newcomers blocks votes as well.
    #[kani::proof]
    #[kani::should_panic]
    fn a_block_that_takes_another_with_it_is_noticed() {
        one_channel_alone_changes(|before, channel, says_something| {
            let mut now = before.typed(channel, says_something);
            if channel == Channel::Newbie && !now.hears(channel) {
                now.block(Channel::Vote);
            }
            now
        });
    }

    /// `deafen` leaves the channels of gods and what is no channel, and the others are all alike.
    #[kani::proof]
    #[kani::unwind(16)]
    fn deafen_is_for_all_or_none() {
        let before = Blocked(kani::any());
        let mut now = before;
        let is_deaf = now.deafen();
        kani::cover!(is_deaf, "all are blocked");
        kani::cover!(!is_deaf, "none is blocked");
        let channel = any_channel();
        match channel {
            Channel::Think | Channel::Imp | Channel::Log => {
                assert!(now.hears(channel) == before.hears(channel));
            }
            _ => assert!(now.hears(channel) != is_deaf),
        }
        let channels = Channel::ALL
            .iter()
            .fold(0, |all, channel| all | bit(*channel));
        assert!((now.0 ^ before.0) & !channels == 0);
    }
}
