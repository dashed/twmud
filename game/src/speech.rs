//! What somebody says to those around them: `say`, `rpsay`, `whisper` and `ask` of act.comm.c, `report` of
//! act.other.c, and `write` on something that they carry.

use crate::calendar::UnixTime;
use crate::color::{GREEN, NORMAL, RED};
use crate::commands::{first_that_counts, halves, whole, without_blanks};
use crate::find::{self, People, Things, Wanted};
use crate::recovery::body;
use crate::sight::is_immortal;
use crate::sounds::{is_deaf, silence};
use crate::telling::{Act, Attention, Line, Phrase, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::PlayerFlags;
use crate::world::live::{CharacterId, ItemId};

/// What speaking needs besides telling and the world.
pub trait Speaking: Stage {
    /// The programs of the monsters and of the room hear what somebody has said there, with the
    /// space before it.
    fn overhear(&mut self, speaker: CharacterId, words: &[u8]);
    /// Somebody writes on something from now on: what they type is the text of it.
    fn write_on(&mut self, who: CharacterId, paper: ItemId);
}

/// How somebody says something to all in the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// As the one whose role they play: `rpsay`.
    InCharacter,
}

/// Somebody types `say` or `rpsay` and this behind it: `do_say` and `do_rpsay`.
pub fn say(game: &mut impl Speaking, who: CharacterId, argument: &[u8], tone: Tone) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let start = argument.iter().position(|byte| *byte != b' ');
    let words = &argument[start.unwrap_or(argument.len())..];
    let (nothing, says, own) = match tone {
        Tone::Plain => (
            "You must type something to say.\n\r",
            "$Cg$n$CN says $CY'",
            &b"$CgYou say$CN$Cy '"[..],
        ),
        Tone::InCharacter => (
            "You must type something to say in character.\n\r",
            "$Cg$n$CN says $Cm(IC) $CY'",
            &b"$CgYou say (IC)$CN$Cy '"[..],
        ),
    };
    if words.is_empty() {
        return game.tell(who, nothing);
    }
    let text = Phrase::from(says).words(words).then("'$CN");
    game.act(&Act::new(text, who).unnoticed(), To::Room);
    if game.world().has_chosen(who, PlayerFlags::ECHO) {
        let text = [own, words, b"'\n\r"].concat();
        game.tell(who, Line::Colored(&text));
    }
    game.overhear(who, argument);
}

/// Somebody does what these words say, behind their name: `do_emote`.
pub fn emote(game: &mut impl Speaking, who: CharacterId, argument: &[u8]) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let words = whole(argument);
    if words.is_empty() {
        return game.tell(who, "Yes.. But what?\n\r");
    }
    let does = Act::new(Phrase::from("$n ").words(words), who);
    game.act(&does, To::Room);
    if game.world().has_chosen(who, PlayerFlags::ECHO) {
        game.act(&does, To::Actor);
    } else {
        game.tell(who, "Ok.\n\r");
    }
}

/// `echo` alone says whether somebody reads their own words again. What a god types behind it everybody in
/// the room reads, without a word of whose it is: `do_echo`. For whoever is no god nothing comes of that.
pub fn echo(game: &mut impl Stage, who: CharacterId, argument: &[u8]) {
    let words = whole(argument);
    let world = game.world();
    let reads_it = world.has_chosen(who, PlayerFlags::ECHO);
    if words.is_empty() {
        game.world_mut().choose(who, PlayerFlags::ECHO, !reads_it);
        return game.tell(
            who,
            if reads_it {
                "echo off\n\r"
            } else {
                "echo on\n\r"
            },
        );
    }
    let (rank, is) = (world.rank(who), world.character(who));
    if !is.is_some_and(|is| is_immortal(is, &rank)) {
        return;
    }
    if let Some(room) = world.room_of(who) {
        let text = [words, b"\n\r"].concat();
        let but: &[_] = if reads_it { &[] } else { &[who] };
        game.tell_room(room, Line::Colored(&text), but);
    }
    game.tell(who, "Ok.\n\r");
}

/// How somebody says something to one in the room, so that the others do not hear what.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aside {
    Whisper,
    Ask,
}

/// What everybody reads of an [`Aside`].
struct Texts {
    to_nobody: &'static str,
    to_oneself: [&'static str; 2],
    /// Behind the name of who says it.
    heard: &'static str,
    /// Before the name of the other one, and behind it.
    own: [&'static str; 2],
    seen: &'static str,
}

impl Aside {
    fn texts(self) -> Texts {
        match self {
            Aside::Whisper => Texts {
                to_nobody: "Who do you want to whisper to.. and what??\n\r",
                to_oneself: [
                    "$n whispers quietly to $mself.",
                    "You can't seem to get your mouth close enough to your ear...\n\r",
                ],
                heard: " whispers to you, '",
                own: ["You whisper to ", ", '"],
                seen: "$n whispers something to $N.",
            },
            Aside::Ask => Texts {
                to_nobody: "Who do you want to ask something.. and what??\n\r",
                to_oneself: [
                    "$n quietly asks $mself a question.",
                    "You think about it for a while...\n\r",
                ],
                heard: " asks you '",
                own: ["You ask ", ", '"],
                seen: "$n asks $N a question.",
            },
        }
    }
}

/// Somebody types `whisper` or `ask` and this behind it: `do_whisper` and `do_ask`.
pub fn aside(game: &mut impl Speaking, who: CharacterId, argument: &[u8], how: Aside) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let texts = how.texts();
    let (name, words) = halves(argument);
    if name.is_empty() || words.is_empty() {
        return game.tell(who, texts.to_nobody);
    }
    let Some(other) = find::person(game, who, Wanted::read(name), People::Here) else {
        return game.tell(who, "No-one by that name here..\n\r");
    };
    if other == who {
        let [seen, own] = texts.to_oneself;
        game.act(&Act::new(seen, who), To::Room);
        return game.tell(who, own);
    }
    if is_deaf(game.world(), other) {
        return;
    }
    let text = match game.world().sees_colors(other) {
        true => Phrase::from(RED).then("$n").then(GREEN).then(texts.heard),
        false => Phrase::from("$n").then(texts.heard),
    };
    let end = if game.world().sees_colors(other) {
        NORMAL
    } else {
        ""
    };
    let text = text.words(words).then("'").then(end);
    game.act(&Act::new(text, who).towards(other), To::Other);

    let is = game.world().character(other);
    let name = is.map_or(&b""[..], |is| is.about().short_description.as_bytes());
    let own = if game.world().has_chosen(other, PlayerFlags::AFK) {
        let delivered = b"Your message was delivered, but ";
        Some([delivered, name, b" is AFK\n\r"].concat())
    } else if game.world().has_chosen(who, PlayerFlags::ECHO) {
        let [before, behind] = texts.own.map(str::as_bytes);
        Some([before, name, behind, words, b"'\n\r"].concat())
    } else {
        None
    };
    if let Some(text) = own {
        game.tell(who, &text);
    }
    game.act(&Act::new(texts.seen, who).towards(other), To::Room);
}

/// Somebody types `write` and this behind it: `do_write`. The paper has the text that they type
/// then, up to [`LONGEST_NOTE`].
pub fn write(game: &mut impl Speaking, who: CharacterId, argument: &[u8]) {
    let (paper, rest) = first_that_counts(argument);
    let (pen, _) = first_that_counts(rest);
    if game.attention(who) == Attention::Away {
        return;
    }
    if paper.is_empty() || pen.is_empty() {
        return game.tell(who, "write (on) papername (with) penname.\n\r");
    }
    let carried = |name: &[u8]| {
        let item = find::item(game, who, Wanted::read(name), Things::Carried);
        item.ok_or(name.to_vec())
    };
    let both = carried(&paper).and_then(|paper| Ok((paper, carried(&pen)?)));
    let (paper, pen) = match both {
        Ok(both) => both,
        Err(name) => {
            let text = [b"You have no ", &name[..], b".\n\r"].concat();
            return game.tell(who, &text);
        }
    };
    let world = game.world();
    let is = |item, kind| {
        world
            .item(item)
            .is_some_and(|item| item.kind.known() == Some(kind))
    };
    if !is(pen, ItemKind::Pen) {
        let text = Act::new("$p is no good for writing with.", who).with(pen);
        return game.act(&text, To::Actor);
    }
    if !is(paper, ItemKind::Note) {
        let text = Act::new("You can't write on $p.", who).with(paper);
        return game.act(&text, To::Actor);
    }
    let text = world.item(paper).map(|paper| &paper.action_description);
    if text.is_some_and(|text| !text.is_empty()) {
        return game.tell(who, "There's something written on it already.\n\r");
    }
    game.tell(who, "Ok.. go ahead and write.. end the note with a @.\n\r");
    let text = Act::new("$n begins to jot down a note.", who).hidden();
    game.act(&text, To::Room);
    game.write_on(who, paper);
}

/// The most bytes of a note: `MAX_NOTE_LENGTH`.
pub const LONGEST_NOTE: usize = 1000;

/// Somebody types `report`, and maybe something behind it: the others read what they have left of their
/// strength. `do_report`.
pub fn report(game: &mut impl Stage, who: CharacterId, argument: &[u8], now: UnixTime) {
    if let Some(silence) = silence(game, who) {
        return game.tell(who, silence.text());
    }
    let (Some(is), Some(body)) = (game.world().character(who), body(game, who, now)) else {
        return;
    };
    let (hit, mana, moves) = (
        is.life().hit_points(),
        is.energy().mana(),
        is.energy().movement(),
    );
    let mut words = format!(
        "{hit}/{}Hp {mana}/{}Mana {moves}/{}Move",
        body.most_hit_points(),
        body.most_mana(),
        body.most_movement()
    )
    .into_bytes();
    let more = without_blanks(argument);
    if !more.is_empty() {
        words.extend(b". ");
        words.extend(more);
    }
    for (says, to) in [("$n reports '", To::Room), ("You report '", To::Actor)] {
        let text = Phrase::from(says).words(&words).then("'");
        game.act(&Act::new(text, who), to);
    }
}
