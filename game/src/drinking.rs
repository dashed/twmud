//! What somebody types about food and drink: `eat`, `drink`, `pour`, `sip` and `taste` of act.obj2.c in the
//! C++ server, and what a fountain does, `Fountain` in spec_rooms.c.
//!
//! What there is to drink, and how it goes from one container into another, is in
//! [`drinks`](crate::drinks). What a container weighs follows from what is in it:
//! [`Weight`](crate::world::live::Weight).

use crate::channels::log::all_gods_read;
use rules::experience;

use crate::color::colored;
use crate::commands::{CommandNumber, first_that_counts, whole};
use crate::drinks::{self, Cup, Drink};
use crate::effects::change::Change;
use crate::effects::lasting::{Effect, Joining, Lasts};
use crate::find::{self, Among, Found, Things, Wanted};
use crate::gods::Field;
use crate::lent::lends;
use crate::looking::Eyes;
use crate::newcomers::Making;
use crate::random::Random;
use crate::sight::is_immortal;
use crate::skills::Skill;
use crate::spells::harm::DRAINS_LIFE;
use crate::spells::{LetsOut, within};
use crate::telling::{Act, Phrase, Telling, To};
use crate::world::code::{ItemKind, Liquid};
use crate::world::flags::AffectFlags;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{Alms, CharacterId, Condition, ItemId, ItemTraits, World};
use crate::world::number::RoomNumber;
use crate::world::trust;

/// The values of a container for drinks, and that of food which says how much there is of it.
const HOLDS: usize = 0;
const HAS: usize = 1;
const LIQUID: usize = 2;
/// Of both: whether it is poisoned, and never gets empty.
const MARKS: usize = 3;
const POISONED: i32 = 1 << 0;
const NEVER_EMPTY: i32 = 1 << 1;
const FOOD: usize = 0;

/// `APPLY_*` in structs.h.
const NOTHING: i8 = 0;
const EAT_SPELL: i16 = 31;

const FILL: CommandNumber = CommandNumber::of("fill");
const DRINK: CommandNumber = CommandNumber::of("drink");
const BEG: CommandNumber = CommandNumber::of("beg");
/// `Fountain` in spec_assign.c.
pub const FOUNTAINS: [RoomNumber; 15] = [
    RoomNumber(453),
    RoomNumber(1514),
    RoomNumber(1819),
    RoomNumber(3005),
    RoomNumber(3141),
    RoomNumber(3606),
    RoomNumber(5234),
    RoomNumber(8071),
    RoomNumber(10204),
    RoomNumber(10315),
    RoomNumber(10400),
    RoomNumber(10500),
    RoomNumber(11014),
    RoomNumber(13518),
    RoomNumber(35036),
];
/// How much more quenched, or full, somebody is by a fountain.
const FROM_A_FOUNTAIN: i32 = 12;

/// What else happens when somebody eats.
pub trait Scene: Making + Eyes + LetsOut {}

impl<S: Making + Eyes + LetsOut> Scene for S {}

/// Somebody types `drink` and this behind it: `do_drink`.
pub fn drink(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let name = Wanted::read(whole(argument));
    let Some(item) = find::item(game, who, name, Things::AtHand) else {
        return reads(game, who, "You can't find it!");
    };
    if !is_a(game.world(), item, ItemKind::DrinkContainer) {
        return reads(game, who, "You can't drink from that!");
    }
    if !has_room(game, who) {
        return;
    }
    let Some(is) = game.world().item(item).filter(|is| is.values[HAS] > 0) else {
        return reads(game, who, "It's empty already.");
    };
    let (has, marks, drink) = (is.values[HAS], is.values[MARKS], Drink::of(is.liquid()));
    let others = Phrase::from("$n drinks ")
        .words(drink.called.as_bytes())
        .then(" from $p");
    game.act(&Act::new(others, who).with(item).hidden(), To::Room);
    game.tell(who, &format!("You drink the {}.\n\r", drink.called));
    let wanted = drink.at_once(feels(game, who, Condition::Quenched));
    let amount = wanted.unwrap_or_else(|| game.random().number(3, 10));
    let amount = amount.min(has);
    for which in [Condition::Drunk, Condition::Full, Condition::Quenched] {
        gains(
            game,
            who,
            which,
            drink.gives(which).wrapping_mul(amount) / 4,
        );
    }
    says_how_it_is(game, who);
    if marks & POISONED != 0 {
        reads(game, who, "Oops, it tasted rather strange ?!!?");
        let text = "$n chokes and utters some strange sounds.";
        game.act(&Act::new(text, who).hidden(), To::Room);
        // It lasts longer for whoever is poisoned already.
        poisons(game, who, amount.wrapping_mul(3), Joins::Longer);
    }
    is_drunk(game.world_mut(), item, amount);
}

/// Somebody types `sip` and this behind it: `do_sip`.
pub fn sip(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let Some(item) = carried(game, who, argument) else {
        return;
    };
    if !is_a(game.world(), item, ItemKind::DrinkContainer) {
        return reads(game, who, "You can't sip from that!");
    }
    if feels(game, who, Condition::Drunk) > 10 {
        reads(game, who, "You simply fail to reach your mouth!");
        let text = "$n tries to sip, but fails!";
        return game.act(&Act::new(text, who).hidden(), To::Room);
    }
    let Some(is) = game.world().item(item).filter(|is| is.values[HAS] != 0) else {
        return reads(game, who, "But there is nothing in it?");
    };
    let (marks, drink) = (is.values[MARKS], Drink::of(is.liquid()));
    let act = Act::new("$n sips from the $o", who).with(item).hidden();
    game.act(&act, To::Room);
    game.tell(who, &format!("It tastes like {}.\n\r", drink.called));
    for which in [Condition::Drunk, Condition::Full, Condition::Quenched] {
        gains(game, who, which, drink.gives(which) / 4);
    }
    says_how_it_is(game, who);
    if marks & POISONED != 0 && !is_poisoned(game.world(), who) {
        reads(game, who, "But it also had a strange taste!");
        poisons(game, who, 3, Joins::Drains(50));
    }
    is_drunk(game.world_mut(), item, 1);
}

/// Somebody types `taste` and this behind it: `do_taste`.
pub fn taste(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let Some(item) = carried(game, who, argument) else {
        return;
    };
    if is_a(game.world(), item, ItemKind::DrinkContainer) {
        return sip(game, who, argument);
    }
    if !is_a(game.world(), item, ItemKind::Food) {
        return reads(game, who, "Taste that?!? Your stomach refuses!");
    }
    let act = |text| Act::new(text, who).with(item);
    game.act(&act("$n tastes the $o"), To::Room);
    game.act(&act("You taste the $o"), To::Actor);
    gains(game, who, Condition::Full, 1);
    if feels(game, who, Condition::Full) > 20 {
        reads(game, who, "You are full.");
    }
    let marks = game.world().item(item).map_or(0, |is| is.values[MARKS]);
    if marks != 0 && !is_poisoned(game.world(), who) {
        reads(game, who, "Ooups, it did not taste good at all!");
        poisons(game, who, 2, Joins::Not);
    }
    let left = game.world_mut().item_mut(item).map(|is| {
        is.values[FOOD] = is.values[FOOD].wrapping_sub(1);
        is.values[FOOD]
    });
    if left == Some(0) {
        reads(game, who, "There is nothing left now.");
        game.world_mut().remove_item(item);
    }
}

/// Somebody types `eat` and this behind it: `do_eat`.
pub fn eat(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let Some(item) = carried(game, who, argument) else {
        return;
    };
    let eats_all = game.world().rank(who).trust >= trust::DEMIGOD;
    if !is_a(game.world(), item, ItemKind::Food) && !eats_all {
        return reads(game, who, "Your stomach refuses to eat that!?!");
    }
    if feels(game, who, Condition::Full) > 20 {
        return reads(game, who, "You are too full to eat more!");
    }
    let act = |text| Act::new(text, who).with(item);
    game.act(&act("$n eats $p").hidden(), To::Room);
    game.act(&act("You eat the $o."), To::Actor);
    let Some(is) = game.world().item(item) else {
        return;
    };
    let (gives, marks, effects) = (is.values[FOOD], is.values[MARKS], is.effects);
    let words = is.name.clone();
    gains(game, who, Condition::Full, gives);
    if feels(game, who, Condition::Full) > 20 {
        reads(game, who, "You are full.");
    }
    for effect in effects.iter().filter(|effect| effect.on == EAT_SPELL) {
        if game.world().character(who).is_none() {
            break;
        }
        match within::of_food(effect.by, who) {
            Some(spell) => game.lets_out(spell),
            None => {
                let text = format!("Illegal EAT_SPELL: {} on ", effect.by);
                all_gods_read(game, &[text.as_bytes(), words.as_bytes()].concat());
            }
        }
    }
    let world = game.world();
    let is = world.character(who);
    let gets_ill = is.is_some_and(|is| !is_immortal(is, &world.rank(who)));
    if marks != 0 && gets_ill {
        reads(game, who, "That tasted rather strange !!");
        let text = "$n coughs and utters some strange sounds.";
        game.act(&Act::new(text, who), To::Room);
        poisons(game, who, gives.wrapping_mul(2), Joins::Longer);
    }
    game.world_mut().remove_item(item);
}

/// Somebody types `pour` and this behind it: `do_pour`.
pub fn pour(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let (from, rest) = first_that_counts(argument);
    let (to, _) = first_that_counts(rest);
    if from.is_empty() {
        return reads(game, who, "What do you want to pour from?");
    }
    let find = |game: &_, name| find::item(game, who, Wanted::read(name), Things::Carried);
    let Some(from) = find(game, &from) else {
        return reads(game, who, "You can't find it!");
    };
    if !is_a(game.world(), from, ItemKind::DrinkContainer) {
        return reads(game, who, "You can't pour from that!");
    }
    let Some(is) = game.world().item(from).filter(|is| is.values[HAS] != 0) else {
        return game.act(&Act::new("The $p is empty.", who).with(from), To::Actor);
    };
    let (liquid, marks) = (is.values[LIQUID], is.values[MARKS]);
    let (source, drink) = (cup(is), Drink::of(is.liquid()));
    if to.is_empty() {
        return reads(game, who, "Where do you want it? Out or in what?");
    }
    if to == b"out" {
        let act = |text| Act::new(text, who).with(from);
        game.act(&act("$n empties $p").hidden(), To::Room);
        game.act(&act("You empty the $p."), To::Actor);
        return empties(game.world_mut(), from);
    }
    let name = to;
    let Some(to) = find(game, &name) else {
        return reads(game, who, "You can't find it!");
    };
    if !is_a(game.world(), to, ItemKind::DrinkContainer) {
        return reads(game, who, "You can't pour anything into that.");
    }
    let Some(is) = game.world().item(to) else {
        return;
    };
    let target = cup(is);
    if target.has != 0 && is.values[LIQUID] != liquid {
        return reads(game, who, "There is already another liquid in it!");
    }
    if target.has >= target.holds {
        return reads(game, who, "There is no room for more.");
    }
    if to == from {
        let what = is.short_description.as_bytes();
        let text = [b"You juggle ", what, b" a bit.\n"].concat();
        return game.tell(who, &text);
    }
    let text = [
        b"You pour the ",
        drink.called.as_bytes(),
        b" into the ",
        &name,
        b".\n\r",
    ];
    game.tell(who, &text.concat());
    let (stays, comes) = drinks::pour(source, target);
    let world = game.world_mut();
    if let Some(is) = world.item_mut(to) {
        if target.has == 0 {
            is.name = drink.named(&is.name);
        }
        is.values[HAS] = comes.has;
        is.values[LIQUID] = liquid;
        is.values[MARKS] = (is.values[MARKS] != 0 || marks != 0).into();
    }
    if let Some(is) = world.item_mut(from) {
        // Whatever was in it, its marks stay with it.
        is.values[HAS] = stays.has;
        // One that holds nothing, and had something, spills what is left and keeps the name of it.
        if i64::from(source.has) + i64::from(target.has) <= target.holds.into() {
            is.name = drinks::unnamed(&is.name);
        }
    }
}

/// Somebody types something in one of the [`FOUNTAINS`]. Whether it is for that, and answered: `Fountain`.
pub fn at_a_fountain(
    game: &mut impl Scene,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    match command {
        FILL => fills(game, who, argument),
        DRINK => {
            let what = whole(argument);
            let is_it = |word: &[u8]| what.eq_ignore_ascii_case(word);
            let is_for_it = is_it(b"fountain") || is_it(b"water");
            if is_for_it && has_room(game, who) {
                drinks_from_a_fountain(game, who);
            }
            is_for_it
        }
        BEG => begs(game, who),
        _ => false,
    }
}

/// Whoever has learned nothing yet gets what the gods have set for that, and in a night of chaos everybody
/// is [lent](crate::lent) things, each time. False for a monster, and for somebody in its shape.
fn begs(game: &mut impl Scene, who: CharacterId) -> bool {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return false;
    }
    let (Alms { level, gold }, is_chaos) = (world.alms(), world.is_chaos_night());
    if is_chaos {
        lends(game, who, level);
    }
    let experience: i64 = (0..level).map(experience::for_next).sum();
    let most = i64::from(*Field::Experience.bounds().end());
    if !game.world_mut().begins_with(who, experience.min(most)) {
        if !is_chaos {
            game.tell(who, "You are not a newbie.  Go away!\n\r");
        }
        return true;
    }
    let new = Purse::Outside(Outside::New);
    game.world_mut().pay_what_fits(new, who, gold);
    let text = b"$CbThe gods take pity and answer your plea.\n\r\t\tPlease visit your guild(s).";
    let mut text = colored(text, game.world().sees_colors(who));
    text.extend_from_slice(b"\n\r");
    game.tell(who, &text);
    true
}

/// They fill something with water. What has another drink in it has slime in it from then on, and nobody
/// reads that. False if they have no such thing.
fn fills(game: &mut impl Scene, who: CharacterId, argument: &[u8]) -> bool {
    let (name, _) = first_that_counts(argument);
    let among = Among {
        worn: true,
        things: Some(Things::AtHand),
        ..Among::default()
    };
    let Some(Found::Item(item)) = find::person_or_item(game, who, &name, among) else {
        return false;
    };
    if !is_a(game.world(), item, ItemKind::DrinkContainer) {
        game.tell(who, "Thats not a drink container!\n\r");
        return true;
    }
    let Some(is) = game.world_mut().item_mut(item) else {
        return true;
    };
    let becomes = |is: &mut ItemTraits, liquid: Liquid| {
        is.values[LIQUID] = liquid as i32;
        is.name = Drink::of(liquid).named(&drinks::unnamed(&is.name));
    };
    let Cup { holds, has } = cup(is);
    if is.values[LIQUID] != Liquid::Water as i32 && has != 0 {
        becomes(is, Liquid::SlimeMold);
    } else if has < holds {
        is.values[HAS] = holds;
        becomes(is, Liquid::Water);
        let act = |text| Act::new(text, who).with(item);
        game.act(&act("$p is filled."), To::Actor);
        game.act(&act("$n fills $p with water."), To::Room);
    }
    true
}

/// It quenches them, or feeds whoever is not thirsty.
fn drinks_from_a_fountain(game: &mut impl Scene, who: CharacterId) {
    for (which, text, much) in [
        (
            Condition::Quenched,
            "You drink from the fountain.\n\r",
            "You do not feel thirsty.\n\r",
        ),
        (
            Condition::Full,
            "You munch on food provided from the holy fountain.\n\r",
            "You are full.\n\r",
        ),
    ] {
        let before = feels(game, who, which);
        if before == -1 || before >= 24 {
            continue;
        }
        // They come to more than nothing by it.
        let _ = game.world_mut().gain_condition(who, which, FROM_A_FOUNTAIN);
        game.tell(who, text);
        if feels(game, who, which) > 20 {
            game.tell(who, much);
        }
        return;
    }
    game.tell(who, "You are already full!\n\r");
}

/// Whether they can drink anything. If not, they have read why.
fn has_room(game: &mut impl Scene, who: CharacterId) -> bool {
    let is_thirsty_no_more = feels(game, who, Condition::Quenched) > 0;
    if feels(game, who, Condition::Drunk) > 15 && is_thirsty_no_more {
        reads(game, who, "You're just sloshed.");
        game.act(&Act::new("$n looks really drunk.", who).hidden(), To::Room);
        return false;
    }
    if feels(game, who, Condition::Full) > 20 && is_thirsty_no_more {
        reads(game, who, "Your stomach can't contain anymore!");
        return false;
    }
    true
}

/// What they carry by this name. If they have no such thing, they have read so.
fn carried(game: &mut impl Scene, who: CharacterId, argument: &[u8]) -> Option<ItemId> {
    let (name, _) = first_that_counts(argument);
    let item = find::item(game, who, Wanted::read(&name), Things::Carried);
    if item.is_none() {
        reads(game, who, "You can't find it!");
    }
    item
}

/// So much has been drunk of it, if it can get empty.
fn is_drunk(world: &mut World, item: ItemId, amount: i32) {
    let Some(is) = world.item_mut(item) else {
        return;
    };
    if is.values[MARKS] & NEVER_EMPTY == 0 {
        is.values[HAS] = is.values[HAS].wrapping_sub(amount);
    }
    if is.values[HAS] == 0 {
        empties(world, item);
    }
}

/// Nothing is in it any more, and no poison.
fn empties(world: &mut World, item: ItemId) {
    if let Some(is) = world.item_mut(item) {
        is.values = [is.values[HOLDS], 0, 0, 0];
        is.name = drinks::unnamed(&is.name);
    }
}

fn cup(is: &ItemTraits) -> Cup {
    Cup {
        holds: is.values[HOLDS],
        has: is.values[HAS],
    }
}

fn is_a(world: &World, item: ItemId, kind: ItemKind) -> bool {
    let is = world.item(item);
    is.is_some_and(|is| is.kind.known() == Some(kind))
}

/// They read this line.
fn reads(game: &mut impl Telling, who: CharacterId, text: &'static str) {
    game.act(&Act::new(text, who), To::Actor);
}

fn feels(game: &impl Scene, who: CharacterId, which: Condition) -> i8 {
    let is = game.world().character(who);
    is.map_or(0, |is| is.conditions().of(which))
}

fn gains(game: &mut impl Scene, who: CharacterId, which: Condition, by: i32) {
    if let Some(feels) = game.world_mut().gain_condition(who, which, by) {
        game.tell(who, feels.words());
    }
}

fn says_how_it_is(game: &mut impl Scene, who: CharacterId) {
    for (which, most, text) in [
        (Condition::Drunk, 10, "You feel drunk."),
        (Condition::Quenched, 20, "You do not feel thirsty."),
        (Condition::Full, 20, "You are full."),
    ] {
        if feels(game, who, which) > most {
            reads(game, who, text);
        }
    }
}

/// What poison does besides.
enum Joins {
    /// Nothing.
    Not,
    /// It takes this much of their life.
    Drains(i64),
    /// If they are poisoned already, it lasts so much longer.
    Longer,
}

fn is_poisoned(world: &World, who: CharacterId) -> bool {
    let flags = world.flags_of(who).unwrap_or_default();
    flags.affected.has(AffectFlags::POISON)
}

fn poisons(game: &mut impl Scene, who: CharacterId, hours: i32, joins: Joins) {
    let (on, by) = match joins {
        Joins::Drains(by) => (DRAINS_LIFE, by),
        Joins::Not | Joins::Longer => (NOTHING, 0),
    };
    let poison = Effect {
        of: Skill::Poison.number() as i16,
        // As much as the server has room for.
        left: hours as i16,
        change: Change {
            on,
            by,
            flags: AffectFlags::POISON.0.cast_signed(),
        },
        lasts: Lasts::Hours,
        bonus: 0,
        caster: None,
    };
    let Some(mut effects) = game.world_mut().effects_mut(who) else {
        return;
    };
    match joins {
        Joins::Longer => effects.join(poison, Joining::default()),
        Joins::Not | Joins::Drains(_) => effects.begin(poison),
    };
}
