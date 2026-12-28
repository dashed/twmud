//! All that there is to know of a room, of somebody or of something: `stat`, which is `do_stat` in
//! act.wizard.c.

use std::fmt::{Arguments, Display};

use super::whom::trust;
use crate::calendar::{Clock, Span, UnixTime};
use crate::commands::whole;
use crate::drinks::Drink;
use crate::effects::change::On;
use crate::effects::lasting::{Effect, Lasts};
use crate::effects::race;
use crate::find::{self, People, Things, Wanted, first_letters};
use crate::oneself::name_of_effect;
use crate::program::{Owner, Value};
use crate::recovery;
use crate::sight::can_see;
use crate::skills::Skill;
use crate::slot::Slot;
use crate::spells::identify;
use crate::telling::{Attention, Stage, Telling};
use crate::who::Crowd;
use crate::world::code::{Coded, ItemKind, Sex, UNDEFINED, name_of_change};
use crate::world::flags::{Immunities, MonsterFlags, Worded, names};
use crate::world::live::money::Purse;
use crate::world::live::{
    Character, CharacterId, Condition, Item, ItemId, ItemTraits, Kind, Place, RoomId, World,
};
use crate::world::number::{ItemNumber, RoomNumber};
use crate::world::template;

/// `MAX_TRUST`: only the highest of all gods reads how far somebody is trusted.
const HIGHEST: i32 = 10;

/// What `stat` needs besides telling.
pub trait Scene: Crowd + Stage + Clock {
    /// Whether something in the program of the server itself is done by this one, or for it: a special
    /// procedure.
    fn has_procedure(&self, of: Owner<CharacterId, ItemId, RoomId>) -> bool;
}

/// `room` is the room of the god, and anything else is the name of somebody whom they see, or else of
/// something. A god in another body reads nothing.
pub fn stat(game: &mut impl Scene, who: CharacterId, argument: &[u8]) {
    let world = game.world();
    if world.character(who).is_none_or(|is| is.player().is_none()) {
        return;
    }
    let word = whole(argument);
    let wanted = Wanted::read(word);
    let sheet = if word.is_empty() {
        return game.tell(who, "Stats on who or what?\n\r");
    } else if word.eq_ignore_ascii_case(b"room") {
        world
            .room_of(who)
            .and_then(|room| of_a_room(game, who, room))
    } else if let Some(other) = find::person(game, who, wanted, People::World) {
        of_somebody(game, who, other)
    } else {
        let item = find::item(game, who, wanted, Things::World);
        item.and_then(|item| of_something(game, item))
    };
    match sheet {
        Some(Sheet(text)) => game.page(who, &text),
        None => game.tell(who, "No mobile or object by that name in the world\n\r"),
    }
}

/// What a god reads, as it grows.
#[derive(Default)]
struct Sheet(Vec<u8>);

impl Sheet {
    fn put(&mut self, text: impl AsRef<[u8]>) {
        self.0.extend(text.as_ref());
    }

    fn form(&mut self, text: Arguments) {
        self.put(text.to_string());
    }

    fn line(&mut self, text: Arguments) {
        self.form(text);
        self.put("\n\r");
    }

    /// A line that ends with a text of the world or of a player.
    fn named(&mut self, what: &str, text: impl AsRef<[u8]>) {
        self.put(what);
        self.put(text);
        self.put("\n\r");
    }

    /// One under the other.
    fn list<T: AsRef<[u8]>>(&mut self, texts: impl IntoIterator<Item = T>) {
        texts.into_iter().for_each(|text| self.named("", text));
    }
}

fn exists(is_so: bool) -> &'static str {
    if is_so { "Exists" } else { "No" }
}

/// The number, or -1 for what is in no table and in no room.
fn or_none(number: Option<impl Display>) -> String {
    number.map_or("-1".to_owned(), |number| number.to_string())
}

fn name_of(world: &World, who: CharacterId) -> &[u8] {
    let is = world.character(who);
    is.map_or(b"", |is| is.about().short_description.as_bytes())
}

fn of_a_room(game: &impl Scene, who: CharacterId, here: RoomId) -> Option<Sheet> {
    let world = game.world();
    let room = world.room(here)?;
    let mut sheet = Sheet::default();
    sheet.put("Room name: ");
    sheet.put(room.name.as_bytes());
    let (zone, number) = (room.zone, room.number());
    // C++ knows a room by its number alone, so both are the same.
    sheet.line(format_args!(
        ", Of zone : {zone}. V-Number : {number}, R-number : {number}"
    ));
    sheet.line(format_args!(
        "Sector type : {} Special procedure : {}",
        room.sector.name(),
        exists(game.has_procedure(Owner::Room(here)))
    ));
    sheet.line(format_args!("Room flags: {}", room.flags.names()));
    if let Some(teleport) = room.teleport.filter(|teleport| teleport.time > 0) {
        let (time, flags) = (teleport.time, teleport.flags.0);
        sheet.line(format_args!("Ttime: {time}  Ttype: {flags}"));
    }
    sheet.put("Description:\n\r");
    sheet.put(room.description.as_bytes());
    sheet.put("Extra description keywords(s): ");
    if room.extras.is_empty() {
        sheet.put("None");
    } else {
        sheet.put("\n\r");
        sheet.list(room.extras.iter().map(|extra| extra.keywords.as_bytes()));
    }
    sheet.put("\n\r");

    sheet.put("------- Chars present -------\n\r");
    for other in world
        .people(here)
        .filter(|other| can_see(game, who, *other))
    {
        sheet.put(name_of(world, other));
        let is = world.character(other)?;
        if is.is_shape() {
            sheet.put(" (");
            sheet.put(name_of(world, world.who_is(other)));
            sheet.put(") (PC)\n\r");
        } else {
            sheet.put(if is.is_player() {
                "(PC)\n\r"
            } else {
                "(MOB)\n\r"
            });
        }
    }
    sheet.put("\n\r--------- Contents ---------\n\r");
    let items = world.items_in(Place::Room(here));
    sheet.list(items.filter_map(|item| Some(world.item(item)?.name.as_bytes())));
    sheet.put("\n\r------- Exits defined -------\n\r");
    for (direction, exit) in room.exits.iter() {
        if let Some(exit) = exit {
            leads(&mut sheet, direction.name(), exit);
        }
    }
    Some(sheet)
}

fn leads(sheet: &mut Sheet, direction: &str, exit: &template::Exit) {
    sheet.form(format_args!("Direction {direction} . Keyword : "));
    sheet.named("", exit.keyword.present().unwrap_or(b"None"));
    sheet.put("Description:\n\r  ");
    sheet.put(exit.description.present().unwrap_or(b"UNDEFINED\n\r"));
    let (flags, key, to) = (exit.flags.names(), exit.key, exit.to);
    sheet.line(format_args!(
        "Exit flag: {flags} \n\rKey no: {key}\n\rTo room (R-Number): {to}"
    ));
}

fn of_somebody(game: &mut impl Scene, who: CharacterId, other: CharacterId) -> Option<Sheet> {
    let now = game.now();
    // What an hour gives them depends on chance, and is drawn in this order.
    let body = recovery::body(game, other, now);
    let most = body.map(|body| body.most()).unwrap_or_default();
    let [mana, hit_points, movement] = body.map_or([0; 3], |body| {
        let random = game.random();
        let mana = body.mana_gain(random);
        let hit_points = body.hit_gain(random).points;
        [mana, hit_points, body.movement_gain(random)]
    });

    let world = game.world();
    let is = world.character(other)?;
    let (numbers, abilities) = (world.numbers_of(other)?, world.abilities_of(other)?);
    let (life, energy, player) = (is.life(), is.energy(), is.player());
    let mut sheet = Sheet::default();
    who_they_are(&mut sheet, world, other, trust(world, who) == HIGHEST)?;

    let papers = world.guild_papers(other);
    let (guild, flags) = papers.map_or((0, 0), |papers| (papers.number, papers.flags));
    sheet.line(format_args!(
        "Guild Information -  Guild: [{guild}] -  Flags: [{flags}]."
    ));
    let levels = life.levels().0;
    let each = ["M", "C", "W", "T", "K", "D", "S", "R", "H", "O", "B"];
    let each = each.iter().zip(levels);
    let each: Vec<_> = each
        .map(|(class, level)| format!("{class}:{level}"))
        .collect();
    sheet.line(format_args!("Level [{}]", each.join(" / ")));
    let (alignment, seems) = (is.traits().alignment, numbers.guild);
    let in_guild = is.guild_level();
    sheet.line(format_args!(
        "Align[{alignment}] Guild[{seems}] GuildLevel[{in_guild}]"
    ));
    let system = match player.map_or(0, |player| player.learned.hit_point_rule) {
        0 => "0 - UN_DEFINED".to_owned(),
        1 => "1 - NEW_SYSTEM".to_owned(),
        rule => format!("{rule} - OLD_SYSTEM"),
    };
    let state = is.program_state();
    sheet.line(format_args!("Hp System: {system}\tMpstate: {state}"));
    let least = levels.into_iter().filter(|level| *level > 0).min();
    let (highest, lowest) = (life.level(), least.unwrap_or(0));
    sheet.line(format_args!("MaxLevel : {highest}, Min Level :{lowest}"));

    let play = is.plays();
    let (since, before) = (play.since.0, play.earlier);
    let born = numbers.born;
    sheet.line(format_args!(
        "Birth : [{born}]secs, Logon[{since}]secs, Played[{before}]secs"
    ));
    let age = Span::between(UnixTime(born), now);
    sheet.line(format_args!(
        "Age: [{}] Years,  [{}] Months,  [{}] Days,  [{}] Hours",
        age.years, age.months, age.days, age.hours
    ));
    let (height, weight) = (numbers.height, numbers.weight);
    sheet.line(format_args!(
        "Height [{height}]cm  Weight [{weight}]pounds "
    ));
    sheet.line(format_args!(
        "Str:[{}/{}]  Int:[{}]  Wis:[{}]  Dex:[{}]  Con:[{}]  Cha:[{}]",
        abilities.strength(),
        abilities.strength_percent(),
        abilities.intelligence(),
        abilities.wisdom(),
        abilities.dexterity(),
        abilities.constitution(),
        abilities.charisma()
    ));
    sheet.line(format_args!(
        "Mana p.:[{}/{}+{mana}]  Hit p.:[{}/{}+{hit_points}]  Move p.:[{}/{}+{movement}]",
        energy.mana(),
        most.mana,
        life.hit_points(),
        most.hit_points,
        energy.movement(),
        most.movement
    ));
    let money = world.money(other)?;
    sheet.line(format_args!(
        "AC:[{}/10]  Coins: [{}]  Exp: [{}]  Hitroll: [{}]  Damroll: [{}]",
        numbers.armor,
        money.in_hand(),
        life.experience(),
        numbers.hit_bonus,
        numbers.damage_bonus
    ));

    sheet.form(format_args!(
        "Position: {}, Fighting: ",
        life.position().name()
    ));
    let opponent = world.opponent(other);
    sheet.put(opponent.map_or(&b"Nobody"[..], |opponent| name_of(world, opponent)));
    // Whoever is in the world and has a connection plays: the other states are before that.
    sheet.put(match game.attention(other) {
        Attention::Away => "\n\r",
        Attention::Reads | Attention::Writes => ", Connected: Playing\n\r",
    });
    sheet.line(format_args!(
        "Default position: {}",
        is.traits().default_position.name()
    ));
    sheet.line(format_args!("NPC flags: {}", is.traits().flags.names()));
    sheet.line(format_args!("PC flags: {}", world.chosen(other).names()));
    sheet.line(format_args!("Timer [{}] ", game.idle(other)));
    let wimpy = world.weak_at(other);
    sheet.line(format_args!("Wimpy Value: {wimpy} "));
    if place_of_kind(world, is).is_some() {
        let has = game.has_procedure(Owner::Character(other));
        let has = if has { "Exists" } else { "None" };
        sheet.line(format_args!("\n\rMobile Special procedure : {has}"));
    }
    let (dice, sides) = (numbers.dice, numbers.sides);
    sheet.line(format_args!("Bare Hand Damage {dice}d{sides}."));

    let (weight, count) = (world.carried_weight(other), world.carried_count(other));
    sheet.line(format_args!(
        "Carried weight: {weight}   Carried items: {count}"
    ));
    let worn = Slot::ALL.into_iter();
    let worn = worn
        .filter(|slot| world.worn(other, *slot).is_some())
        .count();
    sheet.line(format_args!(
        "Items in inventory: {count}, Items in equipment: {worn}"
    ));
    if let Some(player) = player {
        let (bank, practices) = (money.in_bank(), player.learned.practices);
        sheet.line(format_args!(
            "Money in bank: {bank}.         Practices left: {practices}."
        ));
    }
    let throws = numbers.saving_throws.map(|throw| format!("[{throw}]"));
    sheet.line(format_args!("Apply saving throws: {}", throws.join(" ")));
    let feels = |which| is.conditions().of(which);
    sheet.line(format_args!(
        "Thirst: {}, Hunger: {}, Drunk: {}",
        feels(Condition::Quenched),
        feels(Condition::Full),
        feels(Condition::Drunk)
    ));
    sheet.put("Master is '");
    let leader = world.leader(other);
    sheet.put(leader.map_or(&b"NOBODY"[..], |leader| name_of(world, leader)));
    sheet.put("'\n\rFollowers are:\n\r");
    sheet.list(world.followers(other).map(|one| name_of(world, one)));
    variables(&mut sheet, world, other);

    let flags = world.flags_of(other)?;
    let kinds = flags.immunity;
    sheet.line(format_args!("Immune to:{}", kinds.immune.names()));
    sheet.line(format_args!("Resistant to:{}", kinds.resistant.names()));
    sheet.line(format_args!("Susceptible to:{}", kinds.susceptible.names()));
    sheet.form(format_args!("Race: {}", race::name(is.traits().race)));
    if let Some(action) = crate::monsters::procedures::action_number(world, other) {
        sheet.form(format_args!("  Action pointer: {action}"));
    }
    sheet.put("\n\r");
    let (affected, more) = (flags.affected.names(), flags.more.names());
    sheet.line(format_args!("Affected by:\n\r {affected}\n\r And:  {more}"));
    let effects = is.causes().effects().list();
    if !effects.is_empty() {
        sheet.put("\n\rAffecting Spells/Skills:\n\r------------------------\n\r");
    }
    for (_, effect) in effects {
        lasts(&mut sheet, world, effect);
    }
    Some(sheet)
}

/// Their variables, beginning with the last one added. For a reference the
/// kind and a single digit say whether there is anything in it.
fn variables(sheet: &mut Sheet, world: &World, other: CharacterId) {
    let list = world.variables_of(Owner::Character(other));
    let mut variables = list.iter().peekable();
    if variables.peek().is_none() {
        return;
    }
    sheet.put("Variables are:\n\r");
    for (name, value) in variables {
        sheet.put("  ");
        sheet.put(name);
        sheet.put(&b"          "[name.len().min(10)..]);
        sheet.put(": ");
        match value {
            Value::None => sheet.put("-NULL-"),
            Value::Number(n) => sheet.form(format_args!("{n}")),
            Value::Text(text) => sheet.put(text.bytes()),
            Value::Character(id) => {
                let held = id.and_then(|id| world.character(id)).is_some();
                sheet.form(format_args!("(char){}", u8::from(held)));
            }
            Value::Item(id) => {
                let held = id.and_then(|id| world.item(id)).is_some();
                sheet.form(format_args!("(obj){}", u8::from(held)));
            }
            Value::Room(id) => sheet.form(format_args!("(room){}", u8::from(id.is_some()))),
        }
        sheet.put("\n\r");
    }
}

/// Up to their classes.
fn who_they_are(
    sheet: &mut Sheet,
    world: &World,
    other: CharacterId,
    shows_trust: bool,
) -> Option<()> {
    let (is, numbers) = (world.character(other)?, world.numbers_of(other)?);
    let (player, about) = (is.player(), is.about());
    sheet.put(match Coded::from_number(numbers.sex).known() {
        Some(Sex::Neutral) => "NEUTRAL-SEX",
        Some(Sex::Male) => "MALE",
        Some(Sex::Female) => "FEMALE",
        None => "ILLEGAL-SEX!!",
    });
    let place = place_of_kind(world, is);
    sheet.put(match (is.traits().flags.has(MonsterFlags::ISNPC), place) {
        (false, _) => " PC - Name : ",
        (true, None) => " NPC - Name : ",
        (true, Some(_)) => " MOB - Name : ",
    });
    sheet.put(about.short_description.as_bytes());
    let room = world.room_of(other).and_then(|room| world.room(room));
    let room = room.map_or(RoomNumber::NOWHERE, |room| room.number());
    // A player has the place of the first kind, and it says nothing.
    let place = match is.kind() {
        Kind::Player => "0".to_owned(),
        Kind::Monster(_) => or_none(place),
    };
    sheet.form(format_args!(" [R-Number{place}], In room [{room}]"));
    let deletion = player.map_or(0, |player| player.account.deletion);
    for (bit, name) in [(1, " DELETE"), (2, " PROTECTED"), (4, " HOUSED")] {
        if deletion & bit != 0 {
            sheet.put(name);
        }
    }
    sheet.put("\n\r");
    if let Kind::Monster(number) = is.kind() {
        sheet.line(format_args!("V-Number [{number}]"));
    }
    let version = player.map_or(0, |_| savefile::VERSION);
    sheet.form(format_args!("File version: {version}"));
    if shows_trust {
        let trust = player.map_or(0, |player| player.rank.trust);
        sheet.form(format_args!("   Trust [{trust}]"));
    }
    sheet.put("\n\r");
    sheet.named("Short description: ", about.short_description.as_bytes());
    let title = player.and_then(|is| is.title.as_ref());
    sheet.named(
        "Title: ",
        title.map_or(&b"None"[..], |text| text.as_bytes()),
    );
    let long = about.long_description.as_ref();
    sheet.named(
        "Long description: ",
        long.map_or(&b"None"[..], |text| text.as_bytes()),
    );
    let classes = world.classes_of(other)?.set;
    sheet.line(format_args!("Class: {} {}", classes.0, classes.names()));
    Some(())
}

/// Which entry of the table its kind is. A player is of no kind.
fn place_of_kind(world: &World, who: &Character) -> Option<usize> {
    world.monster_kinds().place(who.monster_entry()?)
}

fn lasts(sheet: &mut Sheet, world: &World, effect: &Effect) {
    sheet.put(name_of_effect(effect.of));
    let (change, bonus) = (effect.change, effect.bonus);
    let what = name_of_change(change.on.into());
    match On::of(change.on) {
        On::Nothing if change.on == 0 => {}
        // To what they are resistant, susceptible or immune.
        On::Resistant | On::Susceptible | On::Immune => {
            let kinds = names::<Immunities>(change.by.cast_unsigned());
            sheet.line(format_args!("     {what} to {kinds}"));
        }
        _ => sheet.line(format_args!("     Modifies {what} by {} points", change.by)),
    }
    if change.flags != 0 {
        let flags = names::<crate::world::flags::AffectFlags>(change.flags.cast_unsigned());
        sheet.line(format_args!("     Bits Set: {flags}"));
    }
    match effect.lasts {
        Lasts::Mana { cost, .. } if cost != 0 => {
            sheet.form(format_args!("     Mana: {cost}  Caster: "));
            let caster = effect
                .caster
                .filter(|caster| world.character(*caster).is_some());
            let caster = caster.map_or(&b"disconnected..."[..], |caster| name_of(world, caster));
            sheet.named("", caster);
        }
        Lasts::Hours | Lasts::Mana { .. } | Lasts::Rounds => {
            sheet.line(format_args!("     Expires in {} hours", effect.left));
        }
    }
    sheet.line(format_args!("     Save Bonus: {bonus}"));
}

fn of_something(game: &impl Scene, item: ItemId) -> Option<Sheet> {
    let world = game.world();
    let is = world.item(item)?;
    let mut sheet = Sheet::default();
    sheet.put("Object name: [");
    sheet.put(is.name.as_bytes());
    let place = world.item_kinds().place(is.entry());
    let number = place.map_or(ItemNumber(0), |_| is.number());
    let place = or_none(place);
    sheet.line(format_args!(
        "], R-number: [{place}], V-number: [{number}] Item type: {}",
        is.kind.name()
    ));
    sheet.named("Short description: ", is.short_description.as_bytes());
    let long = is.description.as_ref();
    sheet.named(
        "Long description:\n\r",
        long.map_or(&b"None"[..], |text| text.as_bytes()),
    );
    if is.extras.is_empty() {
        sheet.put("Extra description keyword(s): None\n\r");
    } else {
        sheet.put("Extra description keyword(s):\n\r----------\n\r");
        sheet.list(is.extras.iter().map(|extra| extra.keywords.as_bytes()));
        sheet.put("----------\n\r");
    }
    sheet.line(format_args!("Can be worn on :{}", is.wear.names()));
    sheet.line(format_args!("Extra flags: {}", is.flags.names()));
    let inside = world.weight(item).saturating_sub(is.weight());
    sheet.line(format_args!(
        "Weight: {}, Value: {}, Cost/day: {}, Timer: {}, CWeight: {inside}",
        is.weight(),
        is.cost,
        is.rent.number(),
        is.hours()
    ));
    sheet.line(format_args!(
        "Level: {}, Durability: {}, Encumbrance: {}",
        is.level, is.durability, is.encumbrance
    ));

    let at = world.place(item)?;
    let room = match at {
        Place::Room(room) => world.room(room).map(|room| room.number()),
        Place::Carried(_) | Place::Worn(..) | Place::Inside(_) | Place::Lot(_) => None,
    };
    let room = room.map_or("Nowhere".to_owned(), |room| room.to_string());
    sheet.form(format_args!("In room: {room} ,In object: "));
    let first = |item: ItemId| world.item(item).map(|is| first_letters(is.name.as_bytes()));
    sheet.put(match at {
        Place::Inside(other) => first(other)?,
        Place::Room(_) | Place::Carried(_) | Place::Worn(..) | Place::Lot(_) => b"None",
    });
    let mut numbers = is.values;
    if let Some(coins) = world.gold_in(Purse::Pile(item)) {
        numbers[0] = coins as i32;
    }
    sheet.put(values(is, numbers));
    sheet.line(format_args!(
        "\n\rEquipment Status: {}",
        match at {
            Place::Room(_) | Place::Inside(_) | Place::Lot(_) => "NONE",
            Place::Carried(_) => "Inventory",
            Place::Worn(_, slot) => worn_on(slot),
        }
    ));
    let has = game.has_procedure(Owner::Item(item));
    let has = if has { "exists" } else { "No" };
    sheet.line(format_args!("Special procedure : {has}"));
    sheet.put("Contains :\n\r");
    let inside = world.items_in(Place::Inside(item));
    let inside: Vec<_> = inside.filter_map(first).collect();
    if inside.is_empty() {
        sheet.put("Contains : Nothing\n\r");
    }
    sheet.list(inside);
    gives(&mut sheet, is);
    Some(sheet)
}

/// What the four values of an item mean, which depends on what it is.
fn values(is: &ItemTraits, [first, second, third, last]: [i32; 4]) -> String {
    let spell = |number: i32| match number {
        1.. => Skill::name_of(number),
        _ => "none".to_owned(),
    };
    match is.kind.known() {
        Some(ItemKind::Light) => {
            format!("Colour : [{first}]\n\rType : [{second}]\n\rHours : [{third}]")
        }
        Some(ItemKind::Scroll | ItemKind::Potion) => {
            let spells = [second, third, last].map(spell).join(", ");
            format!("Level: {first}  Spells : {spells}")
        }
        Some(ItemKind::Wand | ItemKind::Staff) => {
            let spell = Skill::name_of(last);
            format!("Level: {first}\n\rSpell : {spell}\n\rCharges: {third}/{second}")
        }
        Some(ItemKind::Weapon) => {
            format!("Tohit : {first}\n\rDamage: {second}D{third}\n\rType : {last}")
        }
        Some(ItemKind::FireWeapon) => format!(
            "Strength to draw: {first}\n\rTohit: {second}\n\r\
             Max range/Todam: {third}\n\rType: {last}"
        ),
        Some(ItemKind::Missile) => format!(
            "Percentage chance of breaking: {first}\n\r\
             Todam: {second}D{third}\n\rType: {last}"
        ),
        Some(ItemKind::Armor) => {
            format!("AC-apply : [{first}]\n\rFull Strength : [{second}]")
        }
        Some(ItemKind::Trap) => format!(
            "effect flags: {first}, att type: {second}, damage level: {third}, charges: {last}"
        ),
        Some(ItemKind::Container) => {
            let is_corpse = if last != 0 { "Yes" } else { "No" };
            format!(
                "Max-contains : {first}\n\rLocktype : {second}\n\r\
                 Key: {third}\n\rCorpse : {is_corpse}"
            )
        }
        Some(ItemKind::DrinkContainer) => {
            let liquid = is.known_liquid();
            let liquid = liquid.map_or(UNDEFINED, |liquid| Drink::of(liquid).called);
            format!(
                "Max-contains : {first}\n\rContains : {second}\n\r\
                 Poisoned : {last}\n\rLiquid: {liquid}"
            )
        }
        Some(ItemKind::Note) => format!("Tongue : {first}"),
        Some(ItemKind::Key) => format!("Keytype : {first}"),
        Some(ItemKind::Food) => format!("Makes full : {first}\n\rPoisoned : {last}"),
        Some(ItemKind::SpellBook) => format!(
            "\n\rSpell 1: {first}\n\rSpell 2: {second}\n\r\
             Spell 3: {third}\n\rSpell 4: {last}\n\r"
        ),
        _ => format!("Values 0-3 : [{first}] [{second}] [{third}] [{last}]"),
    }
}

/// What it does to whoever wears it.
fn gives(sheet: &mut Sheet, is: &Item) {
    let mut effects = identify::changes(is).peekable();
    if effects.peek().is_some() {
        sheet.put("Can affect char:\n\r");
    }
    for effect in effects {
        let (what, by) = (name_of_change(effect.on), identify::amount(effect));
        sheet.line(format_args!("    Affects : {what} By {by}"));
    }
}

/// `equipment_types` in constants.c.
fn worn_on(slot: Slot) -> &'static str {
    match slot {
        Slot::Light => "Special",
        Slot::RightFinger => "Worn on right finger",
        Slot::LeftFinger => "Worn on left finger",
        Slot::FirstNeck => "First worn around Neck",
        Slot::SecondNeck => "Second worn around Neck",
        Slot::Body => "Worn on body",
        Slot::Head => "Worn on head",
        Slot::Legs => "Worn on legs",
        Slot::Feet => "Worn on feet",
        Slot::Hands => "Worn on hands",
        Slot::Arms => "Worn on arms",
        Slot::Shield => "Worn as shield",
        Slot::About => "Worn about body",
        Slot::Waist => "Worn around waist",
        Slot::RightWrist => "Worn around right wrist",
        Slot::LeftWrist => "Worn around left wrist",
        Slot::Wielded => "Wielded",
        Slot::Held => "Held",
        Slot::Loaded => "Loaded",
    }
}
