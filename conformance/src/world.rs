//! The world as `game` has it, in the words of `drive/world.c`: what the two print must be the
//! same, line for line.

use std::collections::BTreeSet;
use std::fmt::{Display, Write};
use std::ops::RangeInclusive;
use std::path::Path;
use std::sync::OnceLock;
use std::{fs, io};

use game::calendar::UnixTime;
use game::class::ClassSet;
use game::newcomers::{self, Parts};
use game::pulse::Heart;
use game::random::Random;
use game::skills::Skill;
use game::world::code::Code;
use game::world::flags::{AffectFlags, MonsterFlags, PlayerFlags};
use game::world::live::money::{Coins, MOST, Outside, Purse};
use game::world::live::{self, CharacterId, Condition, Item, Kind, Newcomer, Place, World};
use game::world::making::{self, GivenLevel, Rolled};
use game::world::number::{MonsterNumber, PerDirection, RoomNumber, ZoneNumber};
use game::world::template::{
    self, Action, Constant, Definitions, Extra, Files, Function, OldProgram, Room, Script, Shop,
    Table, Target, Trigger, Zone,
};
use game::world::text::Text;

use crate::land::changes;
use crate::shops::Goods;

/// The time in tests that need one, and in `drive/world.c`. An hour of the game begins.
pub const NOW: UnixTime = UnixTime(1_749_999_990);

/// What something new takes at [`NOW`], for a world without a heart.
pub fn parts<'a, R: Random>(world: &'a mut World, random: &'a mut R) -> Parts<'a, R> {
    Parts::new(world, &Heart::<()>::start(NOW), random)
}

/// The rooms of [`small`] that a test uses have the numbers from here on.
pub(crate) const FIRST_ROOM: usize = 3001;
/// The last of them: `RM_MORGUE_HOLDING`.
pub(crate) const MORGUE: usize = 3032;
/// One of the arenas in which a shape goes on after a death.
pub(crate) const FIELD: usize = 33_300;

/// The room that a test counts as this one.
pub(crate) fn room_number(room: usize) -> RoomNumber {
    RoomNumber((FIRST_ROOM + room) as i64)
}

/// The entry of a kind of monster with this number, as the file has it.
pub(crate) fn body(number: u32) -> String {
    format!(
        "#{number}\nbody~\na body~\nA body.\n~\n~\n0 0 0 S\n1 20 10 1d1+4 1d2+0\n10 50\n8 8 0\n"
    )
}

/// A world to try things in: rooms enough for a test, two more in two other zones, one kind of item,
/// and these kinds of monsters, as their file has them. One more is behind them that no test uses,
/// because no server starts without any. No zone is ever swept.
pub(crate) fn small(monsters: &str) -> Definitions {
    small_of(1..=1, monsters)
}

/// The same with these rooms as well.
fn small_of(rooms: RangeInclusive<usize>, monsters: &str) -> Definitions {
    with_rooms(rooms, monsters, &Goods::default())
}

/// [`small`] with these kinds of items, and with the [`FIELD`].
pub(crate) fn small_with(monsters: &str, items: &str) -> Definitions {
    let goods = Goods {
        items: items.to_owned(),
        ..Goods::default()
    };
    with_rooms([FIELD], monsters, &goods)
}

/// [`small`] with these kinds of items and shops, and with more rooms than those that are always there.
pub(crate) fn with_rooms(
    more: impl IntoIterator<Item = usize>,
    monsters: &str,
    goods: &Goods,
) -> Definitions {
    let unused = body(99_998);
    let room = |n| format!("#{n}\nA room~\n~\n0 0 0\nS\n");
    let rooms = (1..=8).chain([1000]).chain(FIRST_ROOM..=MORGUE);
    let rooms: BTreeSet<_> = rooms.chain(more).collect();
    let rooms: String = rooms.into_iter().map(room).collect();
    let mut files = Files::default();
    for (name, text) in [
        (
            "tinyworld.zon",
            "#1\nTown~\n999 30 6\nS\n#2\nWood~\n1999 30 6\nS\n#3\nField~\n33999 30 6\nS\n$~\n",
        ),
        ("tinyworld.wld", &format!("{rooms}$~\n")),
        ("tinyworld.mob", &format!("{monsters}{unused}$~\n")),
        ("tinyworld.obj", &Goods::file(&goods.items)),
        ("tinyworld.shp", &Goods::file(&goods.shops)),
        ("mobprogs/mobprog.ini", "1 none"),
        ("progs/mobprog.ini", ""),
        ("progs/objprog.ini", ""),
        ("progs/roomprog.ini", ""),
        ("progs/zoneprog.ini", ""),
    ] {
        files.insert(name, text.into());
    }
    let loaded = template::load(&files).unwrap_or_else(|e| panic!("{e}"));
    loaded.definitions
}

/// [`small_of`] with these goods, but these zones sleep as the server starts. The store in which bodies wait is in
/// a zone of its own, which never sleeps, as that of the game does not.
pub(crate) fn with_zones_asleep(
    rooms: RangeInclusive<usize>,
    monsters: &str,
    asleep: &[usize],
    goods: &Goods,
) -> Definitions {
    let mut small = with_rooms(rooms, monsters, goods);
    let zones = asleep.iter().map(|zone| zone + 1).max();
    let zones = small.zones.len().max(zones.unwrap_or(0));
    let more = small.zones.last().unwrap().clone();
    small.zones.resize(zones, more);
    for zone in asleep {
        small.zones[*zone].can_swap = true;
    }
    let store = small
        .rooms
        .get_mut(&RoomNumber::STORAGE)
        .expect("a small world has it");
    store.zone = ZoneNumber(small.zones.len() as u16);
    small.zones.push(small.zones[0].clone());
    small.zones.last_mut().unwrap().can_swap = false;
    small
}

/// The names of the world's files in `lib`, and of no other.
pub fn names(lib: &Path) -> Vec<String> {
    fn add(names: &mut Vec<String>, dir: &Path, prefix: &str) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                if Files::may_hold(&name) {
                    add(names, &entry.path(), &format!("{name}/"))?;
                }
            } else if Files::is_wanted(&name) {
                names.push(name);
            }
        }
        Ok(())
    }
    let mut names = Vec::new();
    add(&mut names, lib, "").unwrap_or_else(|e| panic!("{}: {e}", lib.display()));
    names
}

/// The world's files in `lib`. No player's file is opened.
pub fn files(lib: &Path) -> Files {
    let mut files = Files::default();
    for name in names(lib) {
        let bytes = fs::read(lib.join(&name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        files.insert(name, bytes);
    }
    files
}

/// What the shipped files say of the world, read once for all who run in this program: that takes seconds in a
/// build for tests.
pub fn shipped() -> &'static Definitions {
    static SHIPPED: OnceLock<Definitions> = OnceLock::new();
    SHIPPED.get_or_init(|| {
        let loaded = template::load(&files(&crate::repo().join("lib")));
        loaded.unwrap_or_else(|e| panic!("{e}")).definitions
    })
}

/// All kinds of items of the [`shipped`] world and these of its rooms, with nobody there and without programs. For
/// whoever begins one world after the other: one with everything takes seconds each time.
pub fn shipped_items(rooms: &[RoomNumber]) -> Definitions {
    let all = shipped();
    let mut zones = all.zones.clone();
    for zone in &mut zones {
        zone.commands.clear();
    }
    let rooms = rooms.iter().map(|room| (*room, all.rooms[room].clone()));
    Definitions {
        zones,
        rooms: rooms.collect(),
        items: all.items.clone(),
        ..small("")
    }
}

/// The random numbers of the server for a seed, from both of its generators, as `drive/world.c`
/// makes them: `random` of the C library is SplitMix64 there, and the clock with which `init_mm`
/// begins is the seed.
pub struct Seeded {
    seed: u64,
    /// How often `random` was asked.
    pub drawn: u32,
    mitchell_moore: [i32; 55],
    at: (usize, usize),
}

impl Seeded {
    pub fn new(seed: u64) -> Seeded {
        const BITS_30: i32 = (1 << 30) - 1;
        let mut state = [1; 55];
        state[0] = (seed & BITS_30 as u64) as i32;
        for i in 2..55 {
            state[i] = (state[i - 1] + state[i - 2]) & BITS_30;
        }
        Seeded {
            seed,
            drawn: 0,
            mitchell_moore: state,
            at: (0, 31),
        }
    }

    /// `random` in stdlib.h.
    fn random(&mut self) -> i64 {
        self.drawn += 1;
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.seed ^ (self.seed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 33) as i64
    }

    /// `number_mm` in xrand.c.
    fn number_mm(&mut self) -> i32 {
        let (one, other) = self.at;
        let sum = self.mitchell_moore[one] + self.mitchell_moore[other];
        self.mitchell_moore[one] = sum & ((1 << 30) - 1);
        self.at = ((one + 1) % 55, (other + 1) % 55);
        self.mitchell_moore[one] >> 6
    }
}

impl Random for Seeded {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        match i64::from(to) - i64::from(from) + 1 {
            0 => from,
            count => (self.random() % count) as i32 + from,
        }
    }

    fn number_range(&mut self, from: i32, to: i32) -> i32 {
        let count = to - from + 1;
        if count <= 1 {
            return from;
        }
        let mask = (count as u32).next_power_of_two().max(2) as i32 - 1;
        loop {
            let number = self.number_mm() & mask;
            if number < count {
                return from + number;
            }
        }
    }
}

/// Bytes as `text` in drive/world.c prints them.
fn readable(bytes: &[u8]) -> String {
    let mut value = String::new();
    for byte in bytes {
        match byte {
            b'\\' => value.push_str("\\x5c"),
            b' '..=b'~' => value.push(char::from(*byte)),
            _ => write!(value, "\\x{byte:02x}").unwrap(),
        }
    }
    value
}

/// The letter of a command as `letter` there prints it.
fn letter(action: Action) -> String {
    readable(&[action.letter()])
}

/// Lines with a kind of thing, which one it is, the name of a field and its value.
struct Lines<'a> {
    text: String,
    kind: &'a str,
    which: i64,
}

impl Lines<'_> {
    fn put(&mut self, field: &str, value: impl Display) {
        writeln!(self.text, "{}\t{}\t{field}\t{value}", self.kind, self.which).unwrap();
    }

    fn text(&mut self, field: &str, text: &Text) {
        self.put(field, readable(text.as_bytes()));
    }

    fn extras(&mut self, extras: &[Extra]) {
        for extra in extras {
            self.text("extra.keyword", &extra.keywords);
            self.text("extra.description", &extra.description);
        }
    }

    fn script(&mut self, script: Option<&Script>) {
        let Some(script) = script else { return };
        for function in &script.functions {
            self.text("program.name", &function.name);
            self.text("program.arguments", &function.parameters);
            self.text("program.code", &function.code);
        }
        // The server has the last one first.
        for (which, constant) in script.constants.iter().enumerate().rev() {
            self.text("define.name", &constant.name);
            match value(constant, &script.constants[..which], &script.functions) {
                Some(number) => self.put("define.number", number),
                None => self.put(NOT_WORKED_OUT, 1),
            }
        }
    }
}

/// What the server makes of a `#define` in the shipped programs: a number, or two of them, or
/// constants from before, with `<<` or `*` between them. It takes the name of a function for a call,
/// also if that is a number: with a function `1`, no `1` is one.
fn value(constant: &Constant, before: &[Constant], functions: &[Function]) -> Option<i64> {
    let text = constant.expression.to_string();
    let one = |word: &str| {
        let word = word.trim();
        let called = |function: &Function| {
            let word = word.trim_start_matches('-').as_bytes();
            function.name.as_bytes().eq_ignore_ascii_case(word)
        };
        if functions.iter().any(called) {
            return None;
        }
        let named = |constant: &Constant| constant.name.as_bytes() == word.as_bytes();
        word.parse().ok().or_else(|| {
            let which = before.iter().rposition(named)?;
            value(&before[which], &before[..which], functions)
        })
    };
    let two = |sign: &str, combine: fn(i64, i64) -> Option<i64>| {
        let (left, right) = text
            .strip_prefix('(')?
            .strip_suffix(')')?
            .split_once(sign)?;
        combine(one(left)?, one(right)?)
    };
    let value = one(&text).or_else(|| two("<<", |bit, by| bit.checked_shl(by.try_into().ok()?)));
    value.or_else(|| two("*", i64::checked_mul))
}

/// The field of a constant with an expression that is not one of the shipped files': working those
/// out belongs to running programs.
pub const NOT_WORKED_OUT: &str = "not_worked_out";

/// What the first monster of each kind has as it is made, a line for each, as `world begins SEED` says it.
pub fn beginners(world: Definitions, seed: u64) -> Vec<String> {
    let kinds: Vec<MonsterNumber> = world.monsters.iter().map(|kind| kind.number).collect();
    let mut world = World::new(world);
    let beginner = |kind: MonsterNumber| {
        let mut random = Seeded::new(seed.wrapping_add_signed(kind.0.into()));
        let Ok(who) = newcomers::monster(kind, &mut parts(&mut world, &mut random)) else {
            return format!("{} is not found", kind.0);
        };
        let is = world.character(who).unwrap();
        let numbers = world.numbers_of(who).unwrap();
        let classes = world.classes_of(who).unwrap();
        let levels = classes.levels.0.map(|level| format!(" {level}")).concat();
        let items = world.items_in(Place::Carried(who));
        let items = items.map(|item| format!(" {}", world.item(item).unwrap().number().0));
        let skills = world.skills_of(who).unwrap();
        let knows = Skill::ALL.iter().filter_map(|what| {
            let known = skills.percent(*what);
            (known != 0).then(|| format!(" {}:{known}", what.number()))
        });
        format!(
            "{} is {} of{levels} mana {} more {} movement {} more {} gold {} has{} knows{} drawn {}",
            kind.0,
            classes.set.0,
            is.energy().mana(),
            numbers.more_mana,
            is.energy().movement(),
            numbers.more_movement,
            world.gold_in(Purse::Hand(who)).unwrap(),
            items.collect::<String>(),
            knows.collect::<String>(),
            random.drawn,
        )
    };
    kinds.into_iter().map(beginner).collect()
}

/// Everything that the files define, and then, for each seed, copies of every monster and item.
pub fn describe(world: &Definitions, seeds: &[u64]) -> String {
    let mut lines = Lines {
        text: String::new(),
        kind: "",
        which: 0,
    };
    lines.kind = "zone";
    for (which, zone) in world.zones.iter().enumerate() {
        lines.which = which as i64;
        describe_zone(&mut lines, zone, world);
    }
    for (which, zone) in world.zones.iter().enumerate() {
        lines.which = which as i64;
        for command in &zone.commands {
            lines.put("found", found(command.action, world));
        }
    }
    lines.kind = "room";
    for room in world.rooms.values() {
        lines.which = room.number().0;
        describe_room(&mut lines, room, world);
    }
    lines.kind = "mob_index";
    for (place, monster) in world.monsters.iter().enumerate() {
        lines.which = monster.number.0.into();
        let programs = world.programs.old.get(&monster.number);
        let programs = programs.map_or(&[][..], Vec::as_slice);
        let name = index_name(monster.number.0, &monster.name);
        // Nothing reaches a kind that is not in order in its file, not even a command with a limit.
        let is_found = world.monsters.place(monster.number) == Some(place);
        let limit = world.limit(Target::Monster(monster.number));
        let limit = if is_found { limit } else { -1 };
        describe_kind(&mut lines, place, &name, limit, programs);
        lines.script(world.programs.monsters.get(&monster.number));
    }
    lines.kind = "obj_index";
    for (place, item) in world.items.iter().enumerate() {
        lines.which = item.number.0.into();
        let name = index_name(item.number.0, &item.name);
        let is_found = world.items.place(item.number) == Some(place);
        let limit = world.limit(Target::Item(item.number));
        let limit = if is_found { limit } else { -1 };
        describe_kind(&mut lines, place, &name, limit, &[]);
        lines.script(world.programs.items.get(&item.number));
    }
    lines.kind = "shop";
    for (which, shop) in world.shops.iter().enumerate() {
        lines.which = which as i64;
        describe_shop(&mut lines, shop, world);
    }
    lines.kind = "total";
    lines.which = 0;
    let last = world.rooms.keys().next_back();
    lines.put("top_of_world", last.map_or(0, |last| last.0));
    for seed in seeds {
        describe_copies(&mut lines, world, *seed);
    }
    lines.text
}

fn describe_zone(lines: &mut Lines, zone: &Zone, world: &Definitions) {
    lines.text("name", &zone.name);
    lines.put("top", zone.last_room);
    lines.put("lifespan", zone.lifespan);
    lines.put("reset_mode", zone.reset_mode);
    lines.put("can_swap", u8::from(zone.can_swap));
    // Those of a zone that was reset already.
    lines.put("swapped", 0);
    lines.put("age", 0);
    lines.put("reset_cycle", 0);
    let programs = &world.programs.zones;
    let script = programs
        .iter()
        .find(|(number, _)| lines.which == i64::from(number.0));
    lines.script(script.map(|(_, script)| script));
    for command in &zone.commands {
        let action = command.action;
        let mut value = format!("{} {}", letter(action), command.only_after);
        for number in numbers(action) {
            write!(value, " {number}").unwrap();
        }
        lines.put("command", value);
    }
}

/// The numbers of a command, as the file has them.
fn numbers(action: Action) -> Vec<i64> {
    match action {
        Action::Monster {
            monster,
            limit,
            room,
        } => vec![monster.0.into(), limit.into(), room.0],
        Action::Follower {
            monster,
            limit,
            flags,
        } => vec![monster.0.into(), limit.into(), (flags.0 as i32).into()],
        Action::Item { item, limit, room } => vec![item.0.into(), limit.into(), room.0],
        Action::Put { item, limit, into } => vec![item.0.into(), limit.into(), into.0.into()],
        Action::Give { item, limit } | Action::Limit { item, limit } => {
            vec![item.0.into(), limit.into()]
        }
        Action::Equip { item, limit, at } => vec![item.0.into(), limit.into(), at.into()],
        Action::Door { room, exit, state } => vec![room.0, exit.into(), state.into()],
        Action::TakeAway { item, room } => vec![item.0.into(), room.0],
        Action::Chance { percent } => vec![percent.into()],
        Action::Hate { what, which } | Action::Fear { what, which } => {
            vec![what.into(), which.into()]
        }
        Action::Unknown { first, second, .. } => vec![first.into(), second.into()],
    }
}

/// Which monsters and items a command finds.
fn found(action: Action, world: &Definitions) -> String {
    let monster = |number| place(&world.monsters, number, |found| found.number.0);
    let item = |number| place(&world.items, number, |found| found.number.0);
    let letter = letter(action);
    match action {
        Action::Monster { monster: kind, .. } | Action::Follower { monster: kind, .. } => {
            format!("{letter}{}", monster(kind))
        }
        Action::Put {
            item: kind, into, ..
        } if world.items.find(kind).is_some() => format!("{letter}{}{}", item(kind), item(into)),
        Action::Put { item: kind, .. }
        | Action::Limit { item: kind, .. }
        | Action::Item { item: kind, .. }
        | Action::Give { item: kind, .. }
        | Action::Equip { item: kind, .. }
        | Action::TakeAway { item: kind, .. } => format!("{letter}{}", item(kind)),
        _ => letter,
    }
}

fn place<T: game::world::template::Numbered>(
    table: &Table<T>,
    number: T::Number,
    show: impl Fn(&T) -> i32,
) -> String {
    let found = table.find(number);
    found.map_or(" -".to_owned(), |found| format!(" {}", show(found)))
}

fn describe_room(lines: &mut Lines, room: &Room, world: &Definitions) {
    lines.text("name", &room.name);
    lines.text("description", &room.description);
    lines.put("zone", room.zone);
    lines.put("room_flags", room.flags.0);
    lines.put("sector_type", room.sector.number());
    let teleport = room.teleport;
    lines.put("tele_time", teleport.map_or(0, |to| to.time));
    lines.put("tele_targ", teleport.map_or(0, |to| to.to.0));
    lines.put("tele_mask", teleport.map_or(0, |to| to.flags.0));
    lines.put("tele_cnt", teleport.map_or(0, |to| to.count));
    lines.put("river_speed", room.river.map_or(0, |river| river.speed));
    lines.put("river_dir", room.river.map_or(0, |river| river.direction));
    lines.put("moblim", room.most_monsters.unwrap_or(0));
    describe_exits(lines, &room.exits);
    lines.extras(&room.extras);
    lines.script(world.programs.rooms.get(&room.number()));
    lines.put("nothing_else", 1);
}

fn describe_exits(lines: &mut Lines, exits: &PerDirection<Option<game::world::template::Exit>>) {
    for (direction, exit) in exits.iter() {
        let Some(exit) = exit else { continue };
        lines.put("exit", direction.number());
        lines.text("exit.description", &exit.description);
        lines.text("exit.keyword", &exit.keyword);
        lines.put("exit.info", exit.flags.0);
        lines.put("exit.key", exit.key);
        lines.put("exit.to_room", exit.to);
    }
}

/// The name in the server's table, which nobody sees. It is read by another function than the
/// name of the monster or item itself (`fread_string`, and not `ss_fread`): an empty line in it
/// has one byte less, and what is longer than 4,096 bytes ends after the last line that fits. The
/// server does not look it up for large numbers.
fn index_name(number: i32, name: &Text) -> Text {
    if number >= 99_999 {
        return "omega".into();
    }
    let mut kept = Vec::new();
    for line in name.as_bytes().split_inclusive(|byte| *byte == b'\r') {
        let line = line.strip_prefix(b"\n").unwrap_or(line);
        // In the file there is a `~` and the end of the line behind the last one, and no `\r`.
        let in_the_file = match line {
            [line @ .., b'\r'] => line.len(),
            last => last.len() + 2,
        };
        if kept.len() + in_the_file + 2 > 4_096 {
            break;
        }
        kept.extend_from_slice(line);
    }
    kept.into()
}

fn describe_kind(
    lines: &mut Lines,
    place: usize,
    name: &Text,
    limit: i32,
    programs: &[OldProgram],
) {
    lines.put("place", place);
    lines.text("name", name);
    lines.put("limit", limit);
    lines.put("number", 0);
    lines.put("loaded", 0);
    let all = programs.iter().fold(0, |all, one| all | bit(one.trigger));
    lines.put("progtypes", all);
    for program in programs {
        lines.put("old_program.type", bit(program.trigger));
        lines.text("old_program.arglist", &program.argument);
        lines.text("old_program.comlist", &program.commands);
    }
}

/// The number of a trigger in structs.h.
fn bit(trigger: Trigger) -> u32 {
    match trigger {
        Trigger::Act => 1,
        Trigger::Speech => 2,
        Trigger::Rand => 4,
        Trigger::Fight => 8,
        Trigger::Death => 16,
        Trigger::Health => 32,
        Trigger::Entry => 64,
        Trigger::Greet => 128,
        Trigger::AllGreet => 256,
        Trigger::Give => 512,
        Trigger::Bribe => 1024,
        Trigger::Spell => 2048,
        Trigger::Weather => 4096,
    }
}

fn describe_shop(lines: &mut Lines, shop: &Shop, world: &Definitions) {
    for item in shop.sells {
        lines.put(
            "producing",
            place(&world.items, item, |found| found.number.0),
        );
    }
    lines.put("profit_buy", seventeen_digits(shop.selling_factor));
    lines.put("profit_sell", seventeen_digits(shop.buying_factor));
    for kind in shop.buys {
        lines.put("type", kind.number());
    }
    let messages = &shop.messages;
    for (what, message) in [
        ("no_such_item1", &messages.shop_has_no_such_item),
        ("no_such_item2", &messages.player_has_no_such_item),
        ("do_not_buy", &messages.does_not_buy_this),
        ("missing_cash1", &messages.shop_has_no_money),
        ("missing_cash2", &messages.player_has_no_money),
        ("message_buy", &messages.sold_to_player),
        ("message_sell", &messages.bought_from_player),
    ] {
        lines.text(what, &message.written().into());
    }
    lines.put("temper1", shop.about_poverty);
    lines.put("temper2", shop.about_attack);
    let keeper = world.keeper(shop);
    let keeper = keeper.map_or(" -".to_owned(), |keeper| format!(" {}", keeper.number));
    lines.put("keeper", keeper);
    lines.put("with_who", shop.trades_with);
    lines.put("in_room", shop.room);
    for (i, hours) in shop.open.iter().enumerate() {
        lines.put(&format!("open{}", i + 1), hours.from);
        lines.put(&format!("close{}", i + 1), hours.to);
    }
    lines.put("gold", shop.gold);
    lines.put("deficit_gold", shop.gold / 10);
}

/// `%.17g` in C.
fn seventeen_digits(number: f64) -> String {
    let written = format!("{number:.16e}");
    let Some((digits, exponent)) = written.split_once('e') else {
        return number.to_string();
    };
    let short = |text: &str| match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text.to_owned(),
    };
    let exponent: i32 = exponent.parse().unwrap();
    if (-4..17).contains(&exponent) {
        return short(&format!("{number:.*}", (16 - exponent) as usize));
    }
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{}e{sign}{:02}", short(digits), exponent.abs())
}

/// How many coins a pile has: some for each text that it can have, and what is next to them.
const PILES: [u32; 18] = [
    1, 2, 9, 10, 11, 99, 100, 101, 999, 1000, 1001, 1999, 2000, 54_321, 99_999, 100_000, 123_456,
    MOST,
];

/// What the kinds of monsters are raised to, one after the other: each from -1 to 254.
pub const LEVELS: usize = 256;

/// What changes the numbers of a monster while it gets a level: `on_it` in `drive/world.c`.
const ON_IT: [i8; 8] = [12, 13, 14, 17, 18, 19, 42, 43];

/// A monster gets a level while it lies there wounded and something changes each of these numbers, and then
/// that ends: `raise_to` in `drive/world.c`.
fn raise(world: &mut World, monster: CharacterId, level: i32, random: &mut Seeded) {
    let mut effects = world.effects_mut(monster).unwrap();
    let on_it = ON_IT.map(|on| effects.begin(changes(on, 7)));
    let has = world.character(monster).unwrap().life().hit_points();
    assert!(world.hurt(monster, has + 8).is_none(), "nobody dies of -8");
    assert!(world.gets_level(monster, GivenLevel::nearest(level), random));
    let mut effects = world.effects_mut(monster).unwrap();
    assert!(on_it.into_iter().all(|effect| effects.end(effect)));
}

fn describe_copies(lines: &mut Lines, definitions: &Definitions, seed: u64) {
    let mut world = World::new(definitions.clone());
    for (place, monster) in definitions.monsters.iter().enumerate() {
        lines.which = monster.number.0.into();
        let mut random = Seeded::new(seed.wrapping_add_signed(lines.which));
        // Neither server finds monster 17001 by its number. The driver has the place of each,
        // and here is its template.
        let hidden = definitions.monsters.place(monster.number) != Some(place);
        let rolled = hidden.then(|| Rolled::new(monster, &mut random));
        for kind in ["first_mob", "second_mob"] {
            lines.kind = kind;
            match rolled {
                Some(rolled) => {
                    let (named, mut made) = making::monster(monster, rolled, NOW, &mut random);
                    // The world takes this from whoever comes into it, and this one does not come.
                    let flags = made.traits.flags;
                    made.traits.flags = flags.without(MonsterFlags::POLYSELF);
                    let name = named.name.as_bytes();
                    describe_monster(
                        lines,
                        name,
                        &made,
                        ClassSet::default(),
                        PlayerFlags::ECHO,
                        place,
                    );
                }
                None => {
                    let made = world.new_monster(monster.number, NOW, &mut random).unwrap();
                    let is = world.character(made).unwrap();
                    assert_eq!(is.kind(), Kind::Monster(monster.number));
                    describe_living(lines, &world, made, place);
                    if kind == "second_mob" {
                        let level = (place % LEVELS) as i32 - 1;
                        raise(&mut world, made, level, &mut random);
                        lines.kind = "raised_mob";
                        describe_living(lines, &world, made, place);
                    }
                }
            }
        }
        lines.put("drawn", random.drawn);
        let count = world.monster_count(monster.number).filter(|_| !hidden);
        lines.put("more", count.map_or(2, |count| count.in_game));
    }
    let (floor, _) = world.rooms().next().expect("a room");
    let floor = live::Place::Room(floor);
    for (place, item) in definitions.items.iter().enumerate() {
        lines.which = item.number.0.into();
        let mut random = Seeded::new(seed.wrapping_add_signed(lines.which));
        let hidden = definitions.items.place(item.number) != Some(place);
        let in_game = |world: &World| world.item_count(item.number).map(|count| count.in_game);
        let before = in_game(&world);
        lines.kind = "exact_obj";
        let exact = making::exact_item(item, &mut random);
        assert_eq!(exact.number(), item.number);
        describe_item(lines, &exact, exact.values, place as i64);
        world.add_item(exact, floor).unwrap();
        lines.kind = "varied_obj";
        let varied = making::varied_item(item, &mut random);
        assert_eq!(varied.number(), item.number);
        describe_item(lines, &varied, varied.values, place as i64);
        lines.put("drawn", random.drawn);
        world.add_item(varied, floor).unwrap();
        let more = (in_game(&world).zip(before)).map(|(now, before)| now - before);
        lines.put("more", more.filter(|_| !hidden).unwrap_or(2));
    }
    for coins in PILES {
        (lines.kind, lines.which) = ("pile", coins.into());
        let mut random = Seeded::new(seed.wrapping_add_signed(lines.which));
        let made = Coins::new(coins).expect("a pile");
        let new = Purse::Outside(Outside::New);
        let pile = world.new_pile(new, made, floor, &mut random);
        let pile = pile.unwrap();
        let values = world.values_as_saved(pile).unwrap();
        describe_item(lines, world.item(pile).unwrap(), values, -1);
        lines.put("drawn", random.drawn);
    }
    assert_eq!(world.check(), Vec::<String>::new());
}

/// The values used to make a character in a comparison. No login or identity is copied.
pub fn as_newcomer(world: &World, who: CharacterId) -> Newcomer {
    let is = world.character(who).unwrap();
    Newcomer {
        about: is.about().clone(),
        traits: is.traits().clone(),
        conditions: *is.conditions(),
        feelings: is.feelings().clone(),
        causes: is.causes().clone(),
        energy: *is.energy(),
        life: *is.life(),
        money: world.money(who).unwrap(),
    }
}

/// `place` is the one in the server's table, here and below.
fn describe_living(lines: &mut Lines, world: &World, monster: CharacterId, place: usize) {
    let classes = world.classes_of(monster).unwrap();
    let chosen = world.chosen(monster);
    let is = world.character(monster).unwrap();
    let made = as_newcomer(world, monster);
    describe_monster(lines, is.name(), &made, classes.set, chosen, place);
}

fn describe_monster(
    lines: &mut Lines,
    name: &[u8],
    mob: &Newcomer,
    classes: ClassSet,
    chosen: PlayerFlags,
    place: usize,
) {
    // It has just come, so nothing else changes them.
    let own = mob.causes.own();
    let own_flags = mob.own_flags();
    let (about, traits) = (&mob.about, &mob.traits);
    let (life, energy) = (mob.life, mob.energy);
    lines.put("player.name", readable(name));
    lines.text("player.short_descr", &about.short_description);
    lines.text("player.long_descr", &about.long_description);
    lines.text("player.description", &about.description);
    let sounds = about.sounds.clone();
    let (here, distant) = sounds.map_or_else(Default::default, |s| (s.in_the_room, s.next_door));
    lines.text("player.sounds", &here);
    lines.text("player.distant_snds", &distant);
    lines.put("nr", place);
    // The driver prints every number as one with a sign.
    lines.put("specials.mob_act", traits.flags.0 as i64);
    lines.put("specials.flags", chosen.0);
    lines.put("specials.affected_by[0]", own_flags.affected.0 as i64);
    // Only effects set these.
    lines.put("specials.affected_by[1]", AffectFlags::default().0);
    lines.put("specials.alignment", traits.alignment);
    lines.put("mult_att", traits.attacks);
    lines.put("player.level[WARRIOR_LEVEL_IND]", life.level());
    // A monster has one class, and its number is 0.
    lines.put("player.maxlevel", life.level());
    lines.put("player.minlevel", life.level());
    lines.put("player.time.birth", own.born);
    lines.put("player.sex", own.sex);
    lines.put("player.clss", 0);
    lines.put("HasClass", classes.0);
    lines.put("player.weight", own.weight);
    lines.put("player.height", own.height);
    lines.put("race", traits.race);
    lines.put("points.hitroll", own.hit_bonus);
    lines.put("points.armor", own.armor);
    lines.put("points.hit", life.hit_points());
    lines.put("points.max_hit", own.most_hit_points);
    lines.put("points.mana", energy.mana());
    lines.put("points.max_mana", own.more_mana);
    lines.put("points.move", energy.movement());
    lines.put("points.max_move", own.more_movement);
    lines.put("points.gold", mob.money.in_hand());
    lines.put("points.exp", life.experience());
    lines.put("points.damroll", own.damage_bonus);
    lines.put("specials.damnodice", own.dice);
    lines.put("specials.damsizedice", own.sides);
    lines.put("specials.position", life.position().number());
    lines.put("specials.default_pos", traits.default_position.number());
    lines.put("immune", own_flags.immunity.resistant.0);
    lines.put("M_immune", own_flags.immunity.immune.0);
    lines.put("susc", own_flags.immunity.susceptible.0);
    for condition in [Condition::Drunk, Condition::Full, Condition::Quenched] {
        lines.put("specials.conditions[i]", mob.conditions.of(condition));
    }
    for saving_throw in own.saving_throws {
        lines.put("specials.apply_saving_throw[i]", saving_throw);
    }
    lines.put("abilities.str", own.strength.points);
    lines.put("abilities.intel", own.intelligence);
    lines.put("abilities.wis", own.wisdom);
    lines.put("abilities.dex", own.dexterity);
    lines.put("abilities.con", own.constitution);
    lines.put("abilities.cha", own.charisma);
    lines.put("specials.tick", traits.beat);
    // The server starts a timer for one that is heard.
    lines.put("sound_timer", u8::from(about.sounds.is_some()));
    lines.put("nothing_else", 1);
}

fn describe_item(lines: &mut Lines, item: &Item, values: [i32; 4], place: i64) {
    lines.text("name", &item.name);
    lines.text("short_description", &item.short_description);
    lines.text("description", &item.description);
    lines.text("action_description", &item.action_description);
    lines.put("item_number", place);
    lines.put("obj_flags.type_flag", item.kind.number());
    lines.put("obj_flags.extra_flags", item.flags.0 as i64);
    lines.put("obj_flags.wear_flags", item.wear.0);
    for value in values {
        lines.put("obj_flags.value[i]", value);
    }
    lines.put("obj_flags.weight", item.weight());
    lines.put("obj_flags.cost", item.cost);
    lines.put("obj_flags.cost_per_day", item.rent.number());
    lines.put("obj_flags.level", item.level);
    lines.put("obj_flags.durability", item.durability);
    lines.put("obj_flags.encumbrance", item.encumbrance);
    lines.put("obj_flags.tick", item.beat);
    for effect in item.effects {
        lines.put("affected", format!("{} {}", effect.on, effect.by));
    }
    lines.extras(&item.extras);
    // The server starts a timer for one that is heard.
    let audio = item.kind.known().is_some_and(|kind| kind.number() == 23);
    lines.put("sound_timer", u8::from(audio && item.values[0] != 0));
    lines.put("nothing_else", 1);
    lines.put("other_flags", 0);
}
