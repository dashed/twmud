//! What somebody tells one other, wherever that one is, or their group: `tell`, `reply` and `gtell`
//! of act.comm.c.

use crate::commands::{halves, without_space};
use crate::find::{self, People, Wanted, unseen};
use crate::sight::trust;
use crate::sounds::{is_deaf, silence};
use crate::telling::{Act, Attention, GREEN, NORMAL, Other, RED, Stage, Telling, To};
use crate::world::live::{CharacterId, Kind};
use crate::world::text::Text;
use rules::position::Position;

/// `TRUST_CREATOR`
const TRUST_CREATOR: i32 = 2;

/// What somebody has chosen, or a god for them, as far as it matters here: flags `PLR_*` of the body
/// that they are in. [`Character`](crate::world::live::Character) does not have them for a player in
/// another shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Manners {
    /// `PLR_NOTELL`: they listen only to gods who are above them.
    pub refuses_tells: bool,
    /// `PLR_AFK`
    pub is_away: bool,
    /// `PLR_ECHO`: they read what they said themselves.
    pub reads_own_words: bool,
    /// `PLR_NOSHOUT`: a god has silenced them.
    pub may_not_shout: bool,
}

/// What this needs besides telling and the world.
pub trait Talking: Stage {
    fn manners(&self, who: CharacterId) -> Manners;
}

/// To whom something is told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Among {
    /// One alone. If they do not hear it, the other one is told why.
    Two,
    /// Each of a group. Nobody is told who of them did not hear it.
    Group,
}

/// Somebody types `tell` and this behind it: `do_tell`.
pub fn tell(game: &mut impl Talking, who: CharacterId, argument: &[u8]) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let (name, words) = halves(argument);
    if name.is_empty() || words.is_empty() {
        return game.tell(who, "Who do you wish to tell what??\n\r");
    }
    if name == b"group" {
        return tell_group(game, who, words);
    }
    match find::person(game, who, Wanted::read(name), People::HereOrInTheWorld) {
        Some(other) => tell_one(game, who, other, words, Among::Two),
        None => game.tell(who, "No-one by that name here..\n\r"),
    }
}

/// Somebody types `reply` and this behind it: `do_reply`. It goes to the player who told them
/// something last, if that one is still in the game and they see them.
pub fn reply(game: &mut impl Talking, who: CharacterId, argument: &[u8]) {
    if let Some(silence) = silence(game, who) {
        game.tell(who, silence.text());
        return game.tell(who, "Its very quiet here, you can't make a sound.\n\r");
    }
    if game.manners(who).may_not_shout {
        let text = "You have been No Silenced from annoying people.\n\r";
        return game.tell(who, text);
    }
    // The space before it, or a byte of it: a line has nothing else there.
    let Some((_, words)) = argument.split_first() else {
        return game.tell(who, "Tell them what exactly ??\n\r");
    };
    let is = game.world().character(who);
    let Some(name) = is.and_then(|is| is.heard_from().cloned()) else {
        return game.tell(who, "But you have no one to reply to!.\n\r");
    };
    let wanted = Wanted::read(name.as_bytes());
    if unseen::person(game.world(), wanted).is_none() {
        let left = b"' seems to have left the game.\n\r";
        let text = [b"Player '", name.as_bytes(), left].concat();
        game.tell(who, &text);
        game.world_mut().hears_from(who, None);
        return;
    }
    match find::person(game, who, wanted, People::HereOrInTheWorld) {
        Some(other) => tell_one(game, who, other, words, Among::Two),
        None => game.tell(who, "No-one by that name here..\n\r"),
    }
}

/// Somebody types `gtell` and this behind it: `do_tell_group`. The leader hears it, also one who is
/// not in the group.
pub fn tell_group(game: &mut impl Talking, who: CharacterId, argument: &[u8]) {
    let Some(group) = game.world().group_of(who) else {
        return game.tell(who, "You should try to join a group first.\n");
    };
    let words = without_space(argument);
    if words.is_empty() {
        return game.tell(who, "Tell them what?\n\r");
    }
    let own = Act::new("You tell the group '$T'", who).other(Other::Text(words));
    game.act(&own, To::Actor);
    let others = group.members.iter().filter(|one| **one != group.leader);
    for one in [group.leader].iter().chain(others) {
        tell_one(game, who, *one, words, Among::Group);
    }
}

/// Somebody tells this to one whom they have before them, whether they see them or not.
pub(crate) fn tell_to(game: &mut impl Talking, who: CharacterId, other: CharacterId, words: &[u8]) {
    match silence(game, who) {
        Some(silence) => game.tell(who, silence.text()),
        None => tell_one(game, who, other, words, Among::Two),
    }
}

/// `tell_one`
fn tell_one(
    game: &mut impl Talking,
    who: CharacterId,
    other: CharacterId,
    words: &[u8],
    among: Among,
) {
    if let Err(why) = may_tell(game, who, other) {
        if among == Among::Two {
            match why {
                Unheard::Asleep => {
                    let text = Act::new("$E is asleep, shhh.", who).towards(other);
                    game.act(&text, To::Actor);
                }
                Unheard::Because(text) => game.tell(who, text),
            }
        }
        return;
    }
    let text = heard(game, who, other, words, among);
    game.tell(other, &text);

    let manners = game.manners(who);
    let name = |who| {
        let is = game.world().character(who);
        is.map_or(&b""[..], |is| is.about().short_description.as_bytes())
    };
    let to_oneself = if among == Among::Group {
        None
    } else if game.manners(other).is_away {
        let delivered = b"Your message was delivered, but ";
        Some([delivered, name(other), b" is AFK\n\r"].concat())
    } else if manners.reads_own_words {
        Some([b"You tell ", name(other), b" '", words, b"'\n\r"].concat())
    } else {
        None
    };
    if let Some(text) = to_oneself {
        game.tell(who, &text);
    }
    let is = game.world().character(who);
    if let Some(is) = is.filter(|is| is.is_player()) {
        let name = Text::from(is.name().to_vec());
        game.world_mut().hears_from(other, Some(name));
    }
}

/// Why somebody does not hear what one tells them.
enum Unheard {
    Asleep,
    Because(&'static str),
}

fn may_tell(game: &impl Talking, who: CharacterId, other: CharacterId) -> Result<(), Unheard> {
    let world = game.world();
    let (Some(is), Some(others)) = (world.character(who), world.character(other)) else {
        return Err(Unheard::Because("No-one by that name here..\n\r"));
    };
    let trusted = |is, who| trust(is, &game.rank(who));
    let (own, theirs) = (trusted(is, who), trusted(others, other));
    let attention = game.attention(other);
    if who == other {
        let text = "You try to tell yourself something.\n\r";
        Err(Unheard::Because(text))
    } else if others.life().position().known() == Some(Position::Sleeping) {
        Err(Unheard::Asleep)
    } else if game.manners(other).refuses_tells && (own < TRUST_CREATOR || own < theirs) {
        let text = "Sorry, that player is ignoring tells and can't hear you.\n\r";
        Err(Unheard::Because(text))
    } else if attention == Attention::Away {
        Err(Unheard::Because(match others.kind() {
            Kind::Monster(_) => "No-one by that name here..\n\r",
            Kind::Player => "They can't hear you, link dead.\n\r",
        }))
    } else if is_deaf(world, other) {
        Err(Unheard::Because("They can't hear you.\n\r"))
    } else if attention == Attention::Writes {
        let text = "That person is writing a message, and can't hear you.\n\r";
        Err(Unheard::Because(text))
    } else {
        Ok(())
    }
}

/// What the other one reads. Of whoever is in another shape, also the player.
fn heard(
    game: &impl Talking,
    who: CharacterId,
    other: CharacterId,
    words: &[u8],
    among: Among,
) -> Vec<u8> {
    let world = game.world();
    let name = |who| {
        let is = world.character(who);
        is.map_or(&b""[..], |is| is.about().short_description.as_bytes())
    };
    let is_shape = world.character(who).is_some_and(|is| is.is_shape());
    let [red, green, normal] = match game.sees_colors(other) {
        true => [RED, GREEN, NORMAL].map(str::as_bytes),
        false => [&b""[..]; 3],
    };
    let whom = match among {
        Among::Two => &b"you"[..],
        Among::Group => b"the group",
    };
    let mut text = [red, name(who), b" "].concat();
    if is_shape {
        text.extend([b"(", name(world.who_is(who)), b") "].concat());
    }
    text.extend([green, b"tells ", whom, b" '", words, b"'", normal, b"\n\r"].concat());
    text
}
