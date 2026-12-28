//! How items are shown, alone and in lists.

use super::{Eyes, Pages};
use crate::random::Random;
use crate::sight::can_see_item;
use crate::skills::Skill;
use crate::spells::traps::armed;
use crate::telling::Telling;
use crate::world::code::{ItemKind, Liquid};
use crate::world::flags::ItemFlags;
use crate::world::live::{CharacterId, Item, ItemId, Place, RoomId};
use crate::world::text::Text;

/// What is said of an item in front of what one sees of it, such as a glow. The numbers are the
/// server's `mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Words {
    /// How it lies there: 0.
    Lying,
    /// What it is called: 1 and 2.
    Name,
    /// Its writing, or that there is nothing to say: 5.
    Closely,
    /// 6
    None,
}

/// More kinds than these are not counted.
const MOST_KINDS: usize = 50;

pub(super) fn show(game: &mut impl Pages, who: CharacterId, item: ItemId, words: Words) {
    show_some(game, who, item, words, 1, false);
}

/// One item that stands for so many of its kind: `show_obj_to_char_info` for one, and
/// `show_mult_obj_to_char_info` for more, which leaves out what may differ among them.
fn show_some(
    game: &mut impl Pages,
    who: CharacterId,
    id: ItemId,
    words: Words,
    count: usize,
    with_level: bool,
) {
    let world = game.world();
    let Some(item) = world.item(id) else {
        return;
    };
    let sees_auras = super::sees_auras(world, who);
    let mut line = Vec::new();
    if with_level {
        // The server prints 32 bits of it.
        line.extend(format!("[lvl {:3}] ", item.level as i32).bytes());
    }
    line.extend_from_slice(match words {
        Words::Lying => item.description(),
        Words::Name => item.short_description.as_bytes(),
        Words::Closely => match item.kind.known() {
            Some(ItemKind::Note) if item.action_description.as_bytes().is_empty() => b"It's blank.",
            Some(ItemKind::Note) => b"There is something written upon it:\n\r\n\r",
            Some(ItemKind::DrinkContainer) => b"It looks like a drink container.",
            _ => b"You see nothing special..",
        },
        Words::None => b"",
    });
    if words == Words::Closely && item.kind.known() == Some(ItemKind::Note) {
        line.extend_from_slice(item.action_description.as_bytes());
    }
    let has = |flag| item.flags.has(flag);
    for (shown, mark) in [
        (count == 1 && has(ItemFlags::TWO_HANDED), " (two-handed)"),
        (has(ItemFlags::INVISIBLE), " (invisible)"),
        (sees_auras && has(ItemFlags::ANTI_GOOD), " (dark aura)"),
        (sees_auras && has(ItemFlags::ANTI_EVIL), " (light aura)"),
        (sees_auras && has(ItemFlags::MAGIC), " (blue aura)"),
        (has(ItemFlags::GLOW), " (glowing)"),
        (has(ItemFlags::HUM), " (humming)"),
    ] {
        if shown {
            line.extend_from_slice(mark.as_bytes());
        }
    }
    if count > 1 {
        line.extend(format!("[{count}]").bytes());
    } else if item.kind.known() == Some(ItemKind::Armor) {
        line.extend_from_slice(condition(item).as_bytes());
    }
    line.extend_from_slice(b"\n\r");
    game.page(who, &line);
}

/// How much of an armor is left.
fn condition(armor: &Item) -> &'static str {
    let [left, whole, ..] = armor.values;
    if left < whole / 4 {
        " (falling apart)"
    } else if left < whole / 3 {
        " (much repair)"
    } else if left < whole / 2 {
        " (fair condition)"
    } else if left < whole {
        " (good condition)"
    } else {
        " (excellent condition)"
    }
}

/// `color_liquid`
fn color(liquid: Liquid) -> &'static str {
    use Liquid::*;
    match liquid {
        Water | Wine | LocalSpecialty | SaltWater => "clear",
        Beer | Ale | Tea => "brown",
        DarkAle => "dark",
        Whisky => "golden",
        Lemonade | Blood => "red",
        Firebreather => "green",
        SlimeMold => "light green",
        Milk => "white",
        Coffee | Coke => "black",
    }
}

/// What is in something to drink from, or nothing if that is so. No file has one that holds more
/// than there is room for, or something that is not on the list.
pub(super) fn contents(item: &Item) -> Option<String> {
    let [room, left, _, _] = item.values;
    if left <= 0 {
        return None;
    }
    let full = match i64::from(left) * 3 / i64::from(room.max(1)) {
        0 => "less than half ",
        1 => "about half ",
        2 => "more than half ",
        _ => "",
    };
    let color = color(item.liquid());
    Some(format!("It's {full}full of a {color} liquid.\n\r"))
}

/// Several items that look the same count as one line.
struct Kinds {
    /// The first of each, and how many.
    counted: Vec<(ItemId, usize)>,
    /// What came when there were as many kinds as are counted.
    beyond: Vec<ItemId>,
}

type Grouping = fn(&Item) -> Option<&Text>;

impl Kinds {
    /// All that `who` sees there. `text` is what has to be the same, or nothing if each stands for
    /// itself.
    fn seen(game: &impl Pages, who: CharacterId, place: Place, text: Option<Grouping>) -> Kinds {
        let world = game.world();
        let mut kinds = Kinds {
            counted: Vec::new(),
            beyond: Vec::new(),
        };
        for id in world.items_in(place) {
            let Some(item) = world.item(id) else {
                continue;
            };
            if !can_see_item(game, who, id) {
                continue;
            }
            if kinds.counted.len() == MOST_KINDS {
                kinds.beyond.push(id);
                continue;
            }
            let same = |(other, _): &&mut (ItemId, usize)| {
                let other = world.item(*other);
                text.zip(other).is_some_and(|(text, other)| {
                    // Both lists compare the real entry. A repeated number
                    // and even the same words need not mean the same kind.
                    let kinds = world.item_kinds();
                    kinds.place(other.entry()) == kinds.place(item.entry())
                        && text(other).zip(text(item)).is_some_and(|(a, b)| a == b)
                })
            };
            match kinds.counted.iter_mut().find(same) {
                Some((_, count)) => *count += 1,
                None => kinds.counted.push((id, 1)),
            }
        }
        kinds
    }
}

/// What lies in a room: `list_obj_in_room`. A trap has to be found.
pub(super) fn list_on_the_floor(game: &mut impl Eyes, who: CharacterId, room: RoomId) {
    let search = i32::from(game.world().skill_of(who, Skill::Search).unwrap_or(0));
    let finds = |number| number < search / 10;
    let kinds = Kinds::seen(
        game,
        who,
        Place::Room(room),
        Some(|item| item.description.as_ref()),
    );
    for id in kinds.beyond {
        if !armed(game.world(), id) || finds(game.random().number(1, 100)) {
            show(game, who, id, Words::Lying);
        }
    }
    let mut numbered = 0;
    for (id, count) in kinds.counted {
        if armed(game.world(), id) && !finds(game.random().number(1, 100)) {
            continue;
        }
        if count > 1 {
            numbered += 1;
            game.tell(who, format!("[{numbered:2}] ").as_bytes());
        }
        show_some(game, who, id, Words::Lying, count, false);
    }
}

/// What is read of an inventory or the contents of something.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Detail {
    Plain,
    /// Gifts are listed one by one.
    Levels,
    /// `show_all_inventory` in act.wizard.c also looks inside containers, one level down.
    Contents,
}

/// What somebody carries, or what is in something: `list_obj_in_heap_info`.
pub(super) fn list(game: &mut impl Pages, who: CharacterId, place: Place, detail: Detail) {
    let with_levels = detail == Detail::Levels;
    let text: Grouping = |item| Some(&item.short_description);
    // Whoever may read the contents here sees all items.
    let kinds = Kinds::seen(game, who, place, (!with_levels).then_some(text));
    for id in kinds.beyond {
        show_some(game, who, id, Words::Name, 1, with_levels);
        if detail == Detail::Contents {
            inside(game, who, id, true);
        }
    }
    let mut number = 1;
    for (id, count) in kinds.counted {
        game.tell(who, format!("[{number:2}] ").as_bytes());
        show_some(game, who, id, Words::Name, count, with_levels);
        if detail == Detail::Contents && count == 1 {
            inside(game, who, id, false);
        }
        number += count;
    }
}

/// Beyond the first fifty kinds the heading names the container and the last line has no newline.
fn inside(game: &mut impl Pages, who: CharacterId, id: ItemId, beyond: bool) {
    let Some(item) = game.world().item(id) else {
        return;
    };
    if item.kind.known() != Some(ItemKind::Container) {
        return;
    }
    let last = if beyond {
        let name = item.short_description.as_bytes();
        let title = [b"-----In ".as_slice(), name, b"-----\n\r"].concat();
        game.tell(who, &title);
        "--------"
    } else {
        game.tell(who, "-----\n\r");
        "-----\n\r"
    };
    list(game, who, Place::Inside(id), Detail::Plain);
    game.tell(who, last);
}
