//! What somebody or something is called and what others read of it. `do_string` in modify.c.

use super::places::is_a_monster;
use super::whom::{self, right, trust};
use crate::commands::{begins, first_that_counts, whole};
use crate::find::{self, People, Things, Wanted};
use crate::session::Surface;
use crate::session::surface::At;
use crate::channels::log::all_gods_read;
use crate::player::saving::{Saving, save};
use crate::session::NotRenamed;
use crate::telling::{Attention, Telling};
use crate::world::live::{Character, CharacterId, ItemId};
use crate::world::template::{Extra, ROOM_TEXT as MAX_TEXT_LENGTH};
use crate::world::text::Text;
use crate::world::trust::{IMPLEMENTOR, LORD, Title};

pub trait Scene: Saving {
    fn begins(&mut self, who: CharacterId, on: Surface, most: usize);

    /// Changing a player's name must also move their files.
    fn renaming(&mut self, to: CharacterId, text: &[u8]) -> Result<(), NotRenamed<String>>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Field {
    Name,
    Short,
    Long,
    Description,
    Title,
    Delete,
    Unknown,
}

impl Field {
    fn named(word: &[u8]) -> Self {
        // old_search_block picks the first match. In particular, `d` and `de`
        // mean description. Only an absent word gives zero.
        let mut names = [
            ("name", Self::Name),
            ("short", Self::Short),
            ("long", Self::Long),
            ("description", Self::Description),
            ("title", Self::Title),
            ("delete-description", Self::Delete),
        ]
        .into_iter();
        names
            .find_map(|(name, field)| begins(word, name).then_some(field))
            .unwrap_or(Self::Unknown)
    }

    fn most(self) -> usize {
        match self {
            Self::Name => 30,
            Self::Short | Self::Title => 60,
            Self::Long => 256,
            Self::Description => 240,
            Self::Delete | Self::Unknown => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
enum Body {
    Player,
    Shape,
    Monster,
}

impl Body {
    fn of(who: &Character) -> Self {
        if who.is_shape() {
            Self::Shape
        } else if who.is_player() {
            Self::Player
        } else {
            Self::Monster
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    PlayerName,
    MonsterName,
    Short,
    Long,
    Description,
    Title,
}

/// Which bodies have this field and who can set it, before asking `whom`.
fn change(field: Field, target: Body, own: i32, empty: bool) -> Result<Change, &'static str> {
    const MONSTERS: &str = "That field is for monsters only.\n\r";
    match field {
        Field::Name if empty => Err("You have to supply a name!\n\r"),
        Field::Name if target == Body::Monster => Ok(Change::MonsterName),
        Field::Name if own < IMPLEMENTOR => Err("You can't change that field for players."),
        Field::Name if target == Body::Shape => Err("You can't change that field for polies."),
        Field::Name => Ok(Change::PlayerName),
        Field::Short if target == Body::Player && own < LORD => Err(MONSTERS),
        Field::Short if empty => Err("You have to supply a description!\n\r"),
        Field::Short => Ok(Change::Short),
        Field::Long if target == Body::Player => Err(MONSTERS),
        Field::Long => Ok(Change::Long),
        Field::Description => Ok(Change::Description),
        Field::Title if target != Body::Player => Err("Monsters have no titles.\n\r"),
        Field::Title => Ok(Change::Title),
        Field::Delete | Field::Unknown => Err("That field is undefined for monsters.\n\r"),
    }
}

pub fn string(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    if is_a_monster(game.world(), who) || game.attention(who) == Attention::Away {
        return;
    }
    let (what, behind) = first_that_counts(argument);
    let character = begins(&what, "char");
    if !character && !begins(&what, "obj") {
        return game.tell(
            who,
            "Syntax:\n\rstring ('obj'|'char') <name> <field> [<string>].\n\r",
        );
    }
    let (name, behind) = first_that_counts(behind);
    let (word, behind) = first_that_counts(behind);
    if word.is_empty() {
        return game.tell(who, "No field by that name. Try 'help string'.\n\r");
    }
    let (wanted, field, text) = (Wanted::read(&name), Field::named(&word), whole(behind));
    if character {
        let Some(to) = find::person(game, who, wanted, People::HereOrInTheWorld) else {
            return game.tell(who, "I don't know anyone by that name...\n\r");
        };
        person(game, who, to, field, text);
    } else {
        let Some(thing) = find::item(game, who, wanted, Things::Anywhere) else {
            return game.tell(who, "Can't find such a thing here..\n\r");
        };
        item(game, who, thing, field, text);
    }
}

fn person(game: &mut impl Scene, who: CharacterId, to: CharacterId, field: Field, text: &[u8]) {
    let world = game.world();
    let Some(target) = world.character(to) else {
        return;
    };
    let change = change(field, Body::of(target), trust(world, who), text.is_empty());
    let on = match change {
        Err(why) => return game.tell(who, why),
        Ok(Change::PlayerName) => {
            let old = target.name().to_vec();
            let reply = match game.renaming(to, text) {
                Ok(()) => {
                    let new = game.world().name_of(to).unwrap_or_default();
                    let line = [old.as_slice(), b" is called ", new, b" now."].concat();
                    all_gods_read(game, &line);
                    // The file already belongs to them even if this save fails.
                    save(game, to, true);
                    "WARNING: You have changed the name of a player.\n\r"
                }
                Err(NotRenamed::Unsettled(_)) => return,
                Err(NotRenamed::NotAName) => "That's not a legal character name!",
                Err(NotRenamed::Taken) => "There is already a player by that name.\n\r",
                Err(why) => {
                    if let NotRenamed::Files(line) = why {
                        all_gods_read(game, &line);
                    }
                    "Their save cannot be renamed, so they keep their name.\n\r"
                }
            };
            return game.tell(who, reply);
        }
        Ok(Change::MonsterName) => {
            let words = cut(game, who, field, text);
            if game.world_mut().name_monster(to, words.into()) {
                game.tell(who, "Ok.\n\r");
            }
            return;
        }
        Ok(Change::Short) => {
            let Ok(allowed) = right::<whom::Short>(world, who, to) else {
                return;
            };
            let words = cut(game, allowed.by(), field, text);
            if let Some(about) = game.world_mut().about_mut(allowed.to()) {
                about.short_description = words.into();
                game.tell(allowed.by(), "Ok.\n\r");
            }
            return;
        }
        Ok(Change::Long) => At::Long(to),
        Ok(Change::Description) => {
            let Ok(allowed) = right::<whom::Describe>(world, who, to) else {
                return;
            };
            At::Description(allowed.to())
        }
        Ok(Change::Title) => {
            let Some(title) = Title::begin(world, who, to) else {
                return game.tell(
                    who,
                    "Sorry, can't set the title of someone of higher level.\n\r",
                );
            };
            At::Title(title)
        }
    };
    write(game, who, on, field, text);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemEdit {
    Name,
    Short,
    Long,
    Extra,
    Delete,
}

fn for_item(field: Field, empty: bool) -> Result<ItemEdit, &'static str> {
    match field {
        Field::Long => Ok(ItemEdit::Long),
        Field::Delete if empty => Err("You must supply a field name.\n\r"),
        Field::Title | Field::Unknown => Err("That field is undefined for objects.\n\r"),
        _ if empty => Err("You have to supply a keyword.\n\r"),
        Field::Name => Ok(ItemEdit::Name),
        Field::Short => Ok(ItemEdit::Short),
        Field::Description => Ok(ItemEdit::Extra),
        Field::Delete => Ok(ItemEdit::Delete),
    }
}

fn item(game: &mut impl Scene, who: CharacterId, thing: ItemId, field: Field, text: &[u8]) {
    let edit = match for_item(field, text.is_empty()) {
        Err(why) => return game.tell(who, why),
        Ok(ItemEdit::Long) => return write(game, who, At::ItemLong(thing), field, text),
        Ok(edit @ (ItemEdit::Extra | ItemEdit::Delete)) => {
            return extra(game, who, thing, text, edit == ItemEdit::Delete);
        }
        Ok(edit) => edit,
    };
    let words = cut(game, who, field, text);
    let Some(item) = game.world_mut().item_mut(thing) else {
        return;
    };
    if edit == ItemEdit::Name {
        item.name = words.into();
    } else {
        item.short_description = words.into();
    }
    game.tell(who, "Ok.\n\r");
}

fn extra(game: &mut impl Scene, who: CharacterId, thing: ItemId, text: &[u8], delete: bool) {
    let Some(item) = game.world_mut().item_mut(thing) else {
        return;
    };
    let descriptions = &mut item.extras;
    let found = descriptions
        .iter()
        .position(|extra| extra.keywords.as_bytes().eq_ignore_ascii_case(text));
    if delete {
        let Some(index) = found else {
            return game.tell(who, "No field with that keyword.\n\r");
        };
        descriptions.remove(index);
        return game.tell(who, "Field deleted.\n\r");
    }
    let (key, told) = match found {
        Some(index) => {
            let extra = &mut descriptions[index];
            extra.description = Text::default();
            (extra.keywords.clone(), "Modifying description.\n\r")
        }
        None => {
            let key = Text::from(text);
            descriptions.insert(
                0,
                Extra {
                    keywords: key.clone(),
                    description: Text::default(),
                },
            );
            (key, "New field.\n\r")
        }
    };
    game.begins(who, Surface(At::Extra(thing, key)), MAX_TEXT_LENGTH);
    game.tell(who, told);
}

fn cut<'a>(game: &mut impl Telling, who: CharacterId, field: Field, text: &'a [u8]) -> &'a [u8] {
    match text.get(..field.most()) {
        Some(words) if words.len() < text.len() => {
            game.tell(who, "String too long - truncated.\n\r");
            words
        }
        _ => text,
    }
}

fn write(game: &mut impl Scene, who: CharacterId, at: At, field: Field, text: &[u8]) {
    let on = Surface(at);
    let words = cut(game, who, field, text);
    let first = (!words.is_empty()).then(|| words.to_vec());
    if !on.set(game.world_mut(), Some(who), first) {
        return;
    }
    if words.is_empty() {
        game.tell(who, "Enter string. terminate with '@'.\n\r");
        game.begins(who, on, field.most());
    } else {
        game.tell(who, "Ok.\n\r");
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn only_a_long_item_description_can_begin_without_words() {
        let field: Field = kani::any();
        let empty = kani::any();
        let writes = for_item(field, empty).ok();
        kani::cover!(writes == Some(ItemEdit::Long) && empty);
        kani::cover!(writes == Some(ItemEdit::Extra));
        kani::cover!(writes == Some(ItemEdit::Delete));
        kani::cover!(empty && field == Field::Delete && writes.is_none());
        assert_eq!(writes == Some(ItemEdit::Long), field == Field::Long);
        assert_eq!(
            writes == Some(ItemEdit::Name),
            field == Field::Name && !empty
        );
        assert_eq!(
            writes == Some(ItemEdit::Short),
            field == Field::Short && !empty
        );
        assert_eq!(
            writes == Some(ItemEdit::Extra),
            field == Field::Description && !empty
        );
        assert_eq!(
            writes == Some(ItemEdit::Delete),
            field == Field::Delete && !empty
        );
        assert_eq!(
            field.most(),
            match field {
                Field::Name => 30,
                Field::Short | Field::Title => 60,
                Field::Long => 256,
                Field::Description => 240,
                Field::Delete | Field::Unknown => 0,
            }
        );
        assert_eq!(MAX_TEXT_LENGTH, 4092);
    }

    #[kani::proof]
    fn the_body_and_the_rank_decide_which_field() {
        let (field, body, own, empty): (Field, Body, i32, bool) = kani::any();
        let done = change(field, body, own, empty).ok();
        kani::cover!(done == Some(Change::PlayerName) && own == 9);
        kani::cover!(done == Some(Change::Short) && body == Body::Player && own == 8);
        kani::cover!(body == Body::Shape && done == Some(Change::Long));
        kani::cover!(body == Body::Player && done == Some(Change::Title));
        kani::cover!(body == Body::Monster && done == Some(Change::MonsterName));
        kani::cover!(empty && done == Some(Change::Description));
        assert_eq!(
            done == Some(Change::PlayerName),
            field == Field::Name && !empty && body == Body::Player && own >= 9
        );
        assert_eq!(
            done == Some(Change::MonsterName),
            field == Field::Name && !empty && body == Body::Monster
        );
        assert_eq!(
            done == Some(Change::Short),
            field == Field::Short && !empty && (body != Body::Player || own >= 8)
        );
        assert_eq!(
            done == Some(Change::Title),
            field == Field::Title && body == Body::Player
        );
        assert_eq!(
            done == Some(Change::Long),
            field == Field::Long && body != Body::Player
        );
        assert_eq!(
            done == Some(Change::Description),
            field == Field::Description
        );
    }
}
