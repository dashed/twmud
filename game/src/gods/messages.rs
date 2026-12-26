//! What players leave for the gods to read, and the command `page` for it: page.c.
//!
//! The list is in memory alone. At most one message waits from the same one for the same god, so it is no
//! longer than there are players and gods. [`Messages`] is the only one who has it, and shows and gives what
//! is in it to a [`God`], or gives somebody back what they have left themselves. So nobody can take away
//! what somebody else has left for the gods. A god is whoever is trusted with something, in any body:
//!
//! ```compile_fail,E0451
//! let god = game::gods::messages::God { name: b"Ann".to_vec(), trust: 1 };
//! ```

use super::whom::{trust, trust_of_player};
use crate::calendar::Dates;
use crate::channels::log::{Entry, Gods, Subject, logs};
use crate::commands::{Whose, first_that_counts, whole};
use crate::find::unseen::{self, real_names};
use crate::session::Name;
use crate::sight::is_player;
use crate::telling::{Attention, Telling, padded};
use crate::world::live::{CharacterId, World};
use crate::world::trust::{GRUNT, IMPLEMENTOR, Trust};

/// Whom a message is for.
#[derive(Clone, Debug)]
pub enum For {
    /// Whichever god reads it first.
    Any,
    One(Vec<u8>),
}

impl For {
    fn typed(name: &[u8]) -> For {
        match name.eq_ignore_ascii_case(b"any") {
            true => For::Any,
            false => For::One(name.to_vec()),
        }
    }

    fn name(&self) -> &[u8] {
        match self {
            For::Any => b"any",
            For::One(name) => name,
        }
    }

    /// Whether it is for exactly the same.
    fn is(&self, other: &For) -> bool {
        match (self, other) {
            (For::Any, For::Any) => true,
            (For::One(one), For::One(other)) => one.eq_ignore_ascii_case(other),
            _ => false,
        }
    }
}

/// `struct page`
#[derive(Debug)]
pub struct Message {
    from: Vec<u8>,
    to: For,
    /// When it was left, as `ctime` writes it.
    left: Vec<u8>,
    /// As it was typed. It can be empty.
    text: Vec<u8>,
}

impl Message {
    fn is_from(&self, name: &[u8]) -> bool {
        self.from.eq_ignore_ascii_case(name)
    }

    fn is_for(&self, god: &God) -> bool {
        match &self.to {
            For::Any => true,
            For::One(name) => name.eq_ignore_ascii_case(&god.name),
        }
    }
}

/// A god who asks for messages, or comes to read them.
#[derive(Debug)]
pub struct God {
    name: Vec<u8>,
    trust: i32,
}

impl God {
    /// Whoever types this line. None if it has not the rights of a god.
    pub fn asks(world: &World, body: CharacterId, line: Whose) -> Option<God> {
        God::of(world, body, line.counts(body, world.who_is(body)))
    }

    /// Whoever comes into the game, or back into this body.
    pub fn comes(world: &World, body: CharacterId) -> Option<God> {
        God::of(world, body, world.who_is(body))
    }

    /// With the rights of the last one: this body, or the player in it.
    fn of(world: &World, body: CharacterId, with: CharacterId) -> Option<God> {
        let trust = trust(world, with);
        (trust != 0).then(|| God {
            name: real_names(world, body).to_vec(),
            trust,
        })
    }

    /// Whether they read what is for others, too.
    fn reads_all(&self) -> bool {
        self.trust >= IMPLEMENTOR
    }
}

/// One from the same sender for the same god waits already.
#[derive(Debug, PartialEq, Eq)]
pub struct Waits;

/// All that wait, the oldest first: `gPageList`.
#[derive(Debug, Default)]
pub struct Messages(Vec<Message>);

impl Messages {
    pub fn has_one(&self, from: &[u8], to: &For) -> bool {
        (self.0.iter()).any(|message| message.is_from(from) && message.to.is(to))
    }

    pub fn leave(&mut self, message: Message) -> Result<(), Waits> {
        if self.has_one(&message.from, &message.to) {
            return Err(Waits);
        }
        self.0.push(message);
        Ok(())
    }

    /// The oldest one that somebody has left, for this one if they say for whom.
    pub fn take_back(&mut self, from: &[u8], to: Option<&For>) -> Option<Message> {
        self.takes(|message| message.is_from(from) && to.is_none_or(|to| message.to.is(to)))
    }

    /// The oldest one that this god may read, from this one if they say from whom.
    pub fn answer(&mut self, god: &God, from: Option<&[u8]>) -> Option<Message> {
        self.takes(|message| message.is_for(god) && from.is_none_or(|from| message.is_from(from)))
    }

    /// What this god may read.
    pub fn waiting_for(&self, god: &God) -> impl Iterator<Item = &Message> {
        self.0.iter().filter(move |message| message.is_for(god))
    }

    /// All, for whoever may read what is for others.
    pub fn all(&self, god: &God) -> Option<impl Iterator<Item = &Message>> {
        god.reads_all().then(|| self.0.iter())
    }

    fn takes(&mut self, is_it: impl Fn(&Message) -> bool) -> Option<Message> {
        let at = self.0.iter().position(is_it)?;
        Some(self.0.remove(at))
    }
}

pub trait Paging: Telling + Dates {
    fn messages(&mut self) -> &mut Messages;
    /// What somebody is trusted with by their save. None if there is none that can be read.
    fn trust_in_save(&mut self, who: &Name) -> Option<Trust>;
}

/// Somebody types `page` and this behind it: `do_page`.
pub fn page(game: &mut impl Paging, who: CharacterId, argument: &[u8], whose: Whose) {
    let world = game.world();
    if !world.character(who).is_some_and(is_player) {
        return game.tell(who, "What would a mob care about messages...\n\r");
    }
    let god = God::asks(world, who, whose);
    let (word, behind) = first_that_counts(argument);
    let rest = whole(behind);
    match word.as_slice() {
        b"" | b"help" => game.tell(who, &help(god.as_ref())),
        b"list" => match god {
            None => for_mortals(game, who),
            Some(god) => {
                let list = list(game.messages().waiting_for(&god));
                match list.is_empty() {
                    true => game.tell(who, "Nobody loves you!\n\r"),
                    false => game.tell(who, &list),
                }
            }
        },
        b"cancel" => {
            let from = real_names(game.world(), who).to_vec();
            let to = (!rest.is_empty()).then(|| For::typed(rest));
            let taken = game.messages().take_back(&from, to.as_ref());
            says_if_none(game, who, taken);
        }
        b"answer" => match god {
            None => for_mortals(game, who),
            Some(god) => {
                let from = (!rest.is_empty()).then_some(rest);
                let taken = game.messages().answer(&god, from);
                says_if_none(game, who, taken);
            }
        },
        b"all" => {
            let messages = game.messages();
            let all = god.and_then(|god| messages.all(&god).map(list));
            match all {
                None => game.tell(who, "Only imps are allowed to be nosy\n\r"),
                Some(list) => {
                    game.tell(who, &list);
                    game.tell(who, "OK\n\r");
                }
            }
        }
        _ => leaves(game, who, &word, rest),
    }
}

/// Somebody comes into the game or back to it, and reads what waits for them if they are a god:
/// `list_pages`.
pub fn comes(game: &mut impl Paging, who: CharacterId) {
    if let Some(god) = God::comes(game.world(), who) {
        let list = list(game.messages().waiting_for(&god));
        game.tell(who, &list);
    }
}

fn for_mortals(game: &mut impl Paging, who: CharacterId) {
    game.tell(who, "No messages for mortals...\n\r");
}

fn says_if_none(game: &mut impl Paging, who: CharacterId, taken: Option<Message>) {
    if taken.is_none() {
        game.tell(who, "No appropriate pages.\n\r");
    }
}

fn help(god: Option<&God>) -> Vec<u8> {
    let lines = [
        (true, "page help - get this message\n\r"),
        (true, "page any <message> - send a message to any god\n\r"),
        (
            true,
            "page <god> <message> - send a message to a specific god\n\r",
        ),
        (true, "page cancel <to> - cancel a message you sent\n\r"),
        (
            god.is_some(),
            "page answer <from> - cancel a message to you\n\r",
        ),
        (
            true,
            "  omitting <to> or <from> will cancel the oldest page\n\r",
        ),
        (
            god.is_some(),
            "page list - show messages waiting for you\n\r",
        ),
        (
            god.is_some_and(God::reads_all),
            "page all - show all messages in the system\n\r",
        ),
    ];
    let shown = lines.iter().filter(|(is_for_them, _)| *is_for_them);
    shown.flat_map(|(_, line)| line.bytes()).collect()
}

/// `show_a_page` for each.
fn list<'a>(messages: impl Iterator<Item = &'a Message>) -> Vec<u8> {
    let mut list = Vec::new();
    for (number, message) in (1..).zip(messages) {
        list.extend(format!("{number:2} ").bytes());
        padded(&mut list, &message.from, 20);
        let text = match message.text.as_slice() {
            b"" => b"No Message...",
            text => text,
        };
        let to = message.to.name();
        list.extend([b" ", to, b"    ", &message.left, b"\n\r    ", text, b"\n\r"].concat());
    }
    list
}

const WAITS: &str = "You already have a page waiting for that person.\n\r";
const LEFT: &str =
    "Your message has been left and will be answered in the order it was received\n\r";

/// `add_page`
fn leaves(game: &mut impl Paging, who: CharacterId, name: &[u8], text: &[u8]) {
    let from = real_names(game.world(), who).to_vec();
    let to = For::typed(name);
    if game.messages().has_one(&from, &to) {
        return game.tell(who, WAITS);
    }
    match &to {
        For::Any => {
            let line = [b"Page: ", &from[..], b" ", name, b" ", text].concat();
            let entry = Entry::new(Subject::Errors, Gods::From(GRUNT), &line);
            logs(game, entry.unwritten());
        }
        For::One(name) => {
            if let Err(why) = reaches(game, &from, name, text) {
                return game.tell(who, why);
            }
        }
    }
    let message = Message {
        from,
        to,
        left: game.ctime(game.now()),
        text: text.to_vec(),
    };
    let left = game.messages().leave(message);
    game.tell(who, left.map_or(WAITS, |()| LEFT));
}

/// There is a god of this name, who reads it at once if they are in the game. What the sender reads if not.
fn reaches(
    game: &mut impl Paging,
    from: &[u8],
    name: &[u8],
    text: &[u8],
) -> Result<(), &'static str> {
    let world = game.world();
    let body = unseen::player(world, name).map(|who| world.body_of(who));
    // Whoever has lost their link reads it when they come back.
    if let Some(body) = body.filter(|body| game.attention(*body) != Attention::Away) {
        if trust_of_player(game.world(), body) == 0 {
            return Err("No pages for mortals...\n\r");
        }
        let line = [b"[Page: ", from, b" ", name, b" ", text, b"]\n\r"].concat();
        game.tell(body, &line);
        return Ok(());
    }
    match Name::typed(name).and_then(|name| game.trust_in_save(&name)) {
        None => Err("No such player\n\r"),
        Some(trust) if !trust.is_god() => Err("No pages for mortals\n\r"),
        Some(_) => Ok(()),
    }
}
