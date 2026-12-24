//! What is said to all who listen, wherever they are: `channels.c` of the C++ server.
//!
//! Whom something on a [`Channel`] reaches depends on them, on where they are and on what they have
//! [`Blocked`]. That is one question, and [`who_hears`] answers it for everybody who says something
//! and for the game itself.

use crate::commands::{CommandNumber, first_that_counts};
use crate::find::unseen::real_names;
use crate::sight::{can_see, is_immortal, trust};
use crate::sounds::{is_deaf, silence};
use crate::telling::{Attention, Line, Telling};
use crate::tells::Talking;
use crate::world::live::{CharacterId, Kind};
use crate::world::text::Text;
use rules::position::Position;

mod blocked;

pub use blocked::Blocked;

/// `TRUST_GRGOD`
const TRUST_GRGOD: i32 = 7;
/// Whoever wants to spread a rumor needs a higher level.
const NO_RUMORS: u8 = 15;

/// In the order in which `channels` lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Among gods.
    Think,
    /// Among the highest gods.
    Imp,
    Shout,
    /// What the auctioneer says. Nobody else speaks on it.
    Auction,
    Rumor,
    /// Gods hear it, and read the server's log on it.
    Log,
    Guild,
    /// It is heard in the zone.
    Holler,
    /// Only while the gods have quests on.
    Quest,
    Swear,
    Trivia,
    /// A rumor of somebody who plays a role.
    RumorInCharacter,
    Brujah,
    Newbie,
    /// What the game says of an election. Nobody else speaks on it.
    Vote,
}

/// What a channel is like.
struct About {
    name: &'static str,
    mana: i32,
    /// Whoever cannot make a sound cannot use it.
    is_noisy: bool,
    /// Before the name of who speaks, behind it, and after the words.
    text: [&'static str; 3],
}

const fn about(name: &'static str, text: [&'static str; 3]) -> About {
    About {
        name,
        mana: 0,
        is_noisy: false,
        text,
    }
}

impl About {
    const fn for_mana(self, mana: i32) -> About {
        About { mana, ..self }
    }

    const fn noisy(self) -> About {
        About {
            is_noisy: true,
            ..self
        }
    }
}

impl Channel {
    pub const ALL: [Channel; 15] = [
        Channel::Think,
        Channel::Imp,
        Channel::Shout,
        Channel::Auction,
        Channel::Rumor,
        Channel::Log,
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

    /// The one on which a command speaks, if it is one of those: `find_channel`.
    pub fn of(command: CommandNumber) -> Option<Channel> {
        Some(match command.0 {
            195 | 500 => Channel::Think,
            399 => Channel::Imp,
            18 => Channel::Shout,
            416 => Channel::Rumor,
            346 => Channel::Log,
            441 => Channel::Guild,
            485 => Channel::Holler,
            503 => Channel::Quest,
            504 => Channel::Swear,
            505 => Channel::Trivia,
            542 => Channel::RumorInCharacter,
            546 => Channel::Brujah,
            548 => Channel::Newbie,
            _ => return None,
        })
    }

    fn about(self) -> About {
        match self {
            Channel::Think => about("think", ["$Cc", " $CNthinks '", "'\n\r"]),
            Channel::Imp => about("imp", ["$Cy", ": $CN", "\n\r"]),
            Channel::Shout => about("shout", ["", " $Cmshouts $CN'", "'\n\r"])
                .for_mana(10)
                .noisy(),
            Channel::Auction => about("auction", ["", " auctions '", "'\n\r"]).noisy(),
            Channel::Rumor => about("rumor", ["", " $Cmrumors $CN'", "'\n\r"]).noisy(),
            Channel::Log => about("log", ["[", " ", "]\n\r"]).noisy(),
            Channel::Guild => about("gcomm", ["", " guild speaks '", "'\n\r"]).noisy(),
            Channel::Holler => about("holler", ["", " $Cmhollers $CN'", "'\n\r"])
                .for_mana(10)
                .noisy(),
            Channel::Quest => about("quest", ["$Cg", " $CNquests '", "'\n\r"]).for_mana(10),
            Channel::Swear => about("swear", ["$Cg", " $Crswears $CN'", "'\n\r"]).for_mana(10),
            Channel::Trivia => about("trivia", ["", " $Cctrivias $CN'", "'\n\r"]),
            Channel::RumorInCharacter => about("rumor (IC)", ["", " $Cgrumors (IC) $CN'", "'\n\r"]),
            Channel::Brujah => about("brujah", ["$Cw", " mindlinks $Cr'", "'$CN\n\r"]),
            Channel::Newbie => about("newbie", ["$Cw", " newbies $CN'", "'\n\r"]),
            Channel::Vote => about("vote", ["", " votes '", "'\n\r"]).noisy(),
        }
    }
}

/// What the channels need besides telling and the world.
pub trait Listening: Talking {
    /// Of the body that somebody is in.
    fn blocked(&self, who: CharacterId) -> Blocked;
    fn block(&mut self, who: CharacterId, blocked: Blocked);
    /// What stands behind the name of a player.
    fn title(&self, who: CharacterId) -> Text;
    /// The number of the guild that somebody is in, if there still is one with it.
    fn guild(&self, who: CharacterId) -> Option<i32>;
    /// Whether the gods have quests on: `questinfo`.
    fn has_quests(&self) -> bool;
    fn set_quests(&mut self, on: bool);
}

/// From whom something on a channel comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Of(CharacterId),
    /// It is no sound then, and also reaches whoever sleeps, writes or cannot hear.
    OfTheGame,
}

/// Who hears what this voice says now, the one who connected last first. Nobody hears themselves.
pub fn who_hears(game: &impl Listening, channel: Channel, voice: Voice) -> Vec<CharacterId> {
    let mut all = game.playing();
    all.retain(|who| listens(game, channel, voice, *who));
    if let Voice::Of(speaker) = voice {
        all.retain(|who| *who != speaker && game.attention(*who) != Attention::Writes);
    }
    all
}

/// Whether somebody who plays has this channel on, and it can reach them there.
fn listens(game: &impl Listening, channel: Channel, voice: Voice, who: CharacterId) -> bool {
    let reaches = match voice {
        Voice::Of(speaker) => reaches(game, channel, speaker, who),
        Voice::OfTheGame => true,
    };
    reaches && game.blocked(who).hears(channel)
}

/// Whether what one says on it can reach the other, whatever that one has blocked: the functions
/// `flt_*`.
fn reaches(
    game: &impl Listening,
    channel: Channel,
    speaker: CharacterId,
    who: CharacterId,
) -> bool {
    let world = game.world();
    let (Some(speaks), Some(hears)) = (world.character(speaker), world.character(who)) else {
        return false;
    };
    let zone = |who| Some(world.room(world.room_of(who)?)?.zone);
    let has_ears = || world.room_of(who).is_some() && !is_deaf(world, who);
    let is_awake = || {
        let now = hears.life().position().number();
        has_ears() && now >= Position::Resting as i8
    };
    match channel {
        Channel::Think | Channel::Log => game.rank(who).trust != 0,
        Channel::Imp => trust(hears, &game.rank(who)) > TRUST_GRGOD,
        Channel::Guild => {
            let guild = game.guild(speaker);
            guild.is_some() && guild == game.guild(who)
        }
        Channel::Brujah => game.rank(speaker).brujah && game.rank(who).brujah,
        Channel::Auction | Channel::Vote => has_ears(),
        Channel::Holler => is_awake() && zone(speaker) == zone(who),
        Channel::Rumor => speaks.life().level() > NO_RUMORS && is_awake(),
        Channel::Quest => game.has_quests() && is_awake(),
        Channel::Shout
        | Channel::Swear
        | Channel::Trivia
        | Channel::RumorInCharacter
        | Channel::Newbie => is_awake(),
    }
}

/// Somebody types the command of a channel, and this behind it: `do_comm`.
///
/// Whoever has blocked the channel listens to it again, whatever they say. Whoever says nothing
/// blocks it, and with `who` they read who listens.
pub fn speak(game: &mut impl Listening, who: CharacterId, channel: Channel, argument: &[u8]) {
    if game.world().obeys(who).is_some() {
        return game.tell(who, "You are charmed!\n\r");
    }
    if game.manners(who).may_not_shout {
        return game.tell(who, "You've been noshouted, remember?\n\r");
    }
    let start = argument.iter().position(|byte| *byte != b' ');
    let words = &argument[start.unwrap_or(argument.len())..];

    let mut blocked = game.blocked(who);
    let name = channel.about().name;
    if !blocked.hears(channel) {
        blocked.listen(channel);
        game.block(who, blocked);
        let text = format!("You will now hear the {name} channel.\n\r");
        game.tell(who, &text);
    } else if words.is_empty() {
        blocked.block(channel);
        game.block(who, blocked);
        let text = format!("You will not hear the {name} channel anymore.\n\r");
        game.tell(who, &text);
    }
    if !reaches(game, channel, who, who) {
        return game.tell(who, "You wouldn't be able to hear yourself.\n\r");
    }
    match words {
        b"" => {}
        b"who" => list(game, who, channel),
        _ => say(game, who, channel, words),
    }
}

/// `tell_channel`
fn say(game: &mut impl Listening, who: CharacterId, channel: Channel, words: &[u8]) {
    let Some(is) = game.world().character(who) else {
        return;
    };
    let is_god = is_immortal(is, &game.rank(who));
    let mana = is.energy().mana();
    let about = channel.about();
    if !is_god {
        if about.is_noisy
            && let Some(silence) = silence(game, who)
        {
            return game.tell(who, silence.text());
        }
        if i32::from(mana) < about.mana {
            return game.tell(who, "You are too low on energy to do that.\n\r");
        }
        game.world_mut().pay_mana(who, about.mana);
    }
    if game.manners(who).reads_own_words {
        let before = [b"$CgYou ", about.name.as_bytes(), b"$Cy '"].concat();
        let text = [&before, words, b"'$CN\n\r"].concat();
        game.tell(who, Line::Colored(&text));
    }
    let said = Said::new(game, who, words);
    for other in who_hears(game, channel, Voice::Of(who)) {
        let text = said.to(game, channel, other);
        game.tell(other, Line::Colored(&text));
    }
}

/// What somebody says on a channel.
struct Said {
    by: CharacterId,
    /// What mortals read of who it is, and what gods do.
    name: Vec<u8>,
    name_for_gods: Vec<u8>,
    words: Vec<u8>,
}

impl Said {
    fn new(game: &impl Listening, who: CharacterId, words: &[u8]) -> Said {
        let world = game.world();
        let is = world.character(who);
        let shown = is.map_or(&b""[..], |is| is.about().short_description.as_bytes());
        let real = real_names(game.world(), who);
        let is_monster = is.is_some_and(|is| matches!(is.kind(), Kind::Monster(_)));
        let is_god = is.is_some_and(|is| is_immortal(is, &game.rank(who)));
        let name = if is_monster || is_god { shown } else { real };
        let name_for_gods = match is_monster {
            true => [real, b"$Cg (", shown, b")$CN"].concat(),
            false => real.to_vec(),
        };
        Said {
            by: who,
            name: name.to_vec(),
            name_for_gods,
            words: without_codes(words),
        }
    }

    fn to(&self, game: &impl Listening, channel: Channel, who: CharacterId) -> Vec<u8> {
        let is = game.world().character(who);
        let is_god = is.is_some_and(|is| is_immortal(is, &game.rank(who)));
        let (name, color) = if !can_see(game, who, self.by) {
            (&b"Someone"[..], &b"$Cm"[..])
        } else if is_god {
            (&self.name_for_gods[..], &b""[..])
        } else {
            (&self.name[..], &b"$Cm"[..])
        };
        let [before, behind, after] = channel.about().text.map(str::as_bytes);
        [before, name, color, behind, &self.words, after].concat()
    }
}

/// So that nothing in what a player typed is a code: `escape`.
fn without_codes(words: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(words.len());
    for byte in words {
        out.push(*byte);
        if *byte == b'$' {
            out.push(b'$');
        }
    }
    out
}

/// Who listens to a channel and could hear them now, of those whom they see: `who_channel`.
fn list(game: &mut impl Listening, who: CharacterId, channel: Channel) {
    let is_god = game.rank(who).trust != 0;
    for other in game.playing() {
        if !listens(game, channel, Voice::Of(who), other) || !can_see(game, who, other) {
            continue;
        }
        let real = real_names(game.world(), other);
        let is = game.world().character(other);
        let text = match is.map(|is| (is.kind(), &is.about().short_description)) {
            Some((Kind::Monster(_), shown)) if is_god => {
                [shown.as_bytes(), b" (", real, b")\n\r"].concat()
            }
            Some((Kind::Monster(_), _)) => [real, b"\n\r"].concat(),
            _ => [real, b" ", game.title(other).as_bytes(), b"\n\r"].concat(),
        };
        game.tell(who, &text);
    }
}

/// Somebody types `channels`: `do_channels`.
pub fn channels(game: &mut impl Listening, who: CharacterId) {
    let blocked = game.blocked(who);
    for channel in Channel::ALL {
        if reaches(game, channel, who, who) {
            let is = if blocked.hears(channel) {
                "heard"
            } else {
                "blocked"
            };
            let text = format!("{:-15} {is}\n\r", channel.about().name);
            game.tell(who, &text);
        }
    }
}

/// Somebody types `deafen`: `do_deafen`. Whoever has blocked one of the channels for all hears all
/// of them again.
pub fn deafen(game: &mut impl Listening, who: CharacterId) {
    let mut blocked = game.blocked(who);
    let text = match blocked.deafen() {
        true => "You will not hear mortal channels now\n\r",
        false => "You will hear mortal channels now\n\r",
    };
    game.block(who, blocked);
    game.tell(who, text);
}

/// What is said of an auction or an election: `talk_auction` and `talk_vote`.
pub fn announce(game: &mut impl Listening, what: Announced, text: &[u8]) {
    let (channel, before) = match what {
        Announced::Auction => (Channel::Auction, &b"$CC[AUCTION]:$CN "[..]),
        Announced::Vote => (Channel::Vote, &b"$CC[VOTE]: $CN "[..]),
    };
    let text = [before, text].concat();
    for who in who_hears(game, channel, Voice::OfTheGame) {
        game.tell(who, Line::Colored(&text));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Announced {
    Auction,
    Vote,
}

/// A god types `qcontrol` and this behind it: `do_qcontrol`.
pub fn control_quests(game: &mut impl Listening, who: CharacterId, argument: &[u8]) {
    let (word, _) = first_that_counts(argument);
    let is = |whole: &str| !word.is_empty() && whole.as_bytes().starts_with(&word);
    if argument.is_empty() || is("help") {
        for line in [
            "qcontrol help -- Shows this page.\n\r",
            "qcontrol activate -- Turns quest functions on.\n\r",
            "qcontrol deactivate -- Turns quest functions off.\n\r",
        ] {
            game.tell(who, line);
        }
    } else if is("activate") {
        game.set_quests(true);
        game.tell(who, "The quest functions are now activated.\n\r");
    } else if is("deactivate") {
        game.set_quests(false);
        game.tell(who, "The quest functions are now de-activated.\n\r");
    }
}
