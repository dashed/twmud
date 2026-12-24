//! A player in the world of `game`, as the C++ server (`drive/save.c`) says it.

use std::collections::BTreeMap;
use std::fmt::Display;

use game::effects::change::Change;
use game::effects::numbers::skill;
use game::player::{Lore, SkillLore};
use game::save::Skills;
use game::slot::Slot;
use game::world::live::{CharacterId, Conditions, ItemId, Place, World};
use game::world::number::ItemNumber;

use crate::saved::Server;

/// The tables that the server fills at its start.
pub struct Tables {
    pub skills: BTreeMap<usize, SkillLore>,
    pub dexterity: BTreeMap<i16, i8>,
}

impl Tables {
    pub fn of(server: &mut Server) -> Tables {
        let numbers = |line: &str| -> Vec<i32> {
            let words = line.split([' ', '\t']).skip(1);
            words.map(|word| word.parse().unwrap()).collect()
        };
        let races = server.ask("races").unwrap();
        let races = races.iter().map(|line| numbers(line));
        let spells = server.ask("spells").unwrap();
        let spells = spells.iter().map(|line| numbers(line));
        let skill = |line: Vec<i32>| {
            let levels: Vec<u8> = line[2..].iter().map(|level| *level as u8).collect();
            let is_skill = line[1] == 1;
            let levels = levels.try_into().unwrap();
            (line[0] as usize, SkillLore { is_skill, levels })
        };
        Tables {
            skills: spells.map(skill).collect(),
            dexterity: races.map(|line| (line[0] as i16, line[1] as i8)).collect(),
        }
    }
}

impl Lore for Tables {
    fn skill(&self, number: usize) -> Option<SkillLore> {
        self.skills.get(&number).copied()
    }

    /// A race that nobody can choose is like a human.
    fn most_dexterity(&self, race: i16) -> i8 {
        *(self.dexterity.get(&race)).unwrap_or(&self.dexterity[&0])
    }
}

/// The lines of a login or a save, without the first, which says how it went.
///
/// One of them the world does not have: where the server keeps the guild of somebody while an item
/// shows another. The world has their own one, and works out the other.
pub fn comparable(answer: Vec<String>) -> Vec<String> {
    let lines = answer.into_iter().skip(1);
    lines
        .filter(|line| !line.starts_with("saved guild\t"))
        .collect()
}

#[derive(Default)]
struct Lines(Vec<String>);

impl Lines {
    fn line(&mut self, name: &str, value: impl Display) {
        self.0.push(format!("{name}\t{value}"));
    }

    fn number(&mut self, name: &str, value: impl Into<i64>) {
        self.line(name, value.into());
    }

    fn text(&mut self, name: &str, text: &[u8]) {
        let mut shown = String::new();
        for byte in text {
            match byte {
                b'\\' | ..b' ' | 127.. => shown += &format!("\\x{byte:02x}"),
                _ => shown.push(char::from(*byte)),
            }
        }
        self.line(name, shown);
    }
}

/// What these weigh in the server, with all that is in them. A sum that is too large starts again
/// from below there, and in the world, which says `here`, it ends at the largest: only a damaged save
/// has such weights.
fn weight(world: &World, items: impl Iterator<Item = ItemId>, here: i32) -> i32 {
    let all = items.flat_map(|item| world.with_all_inside(item));
    let weights = all.map(|item| i64::from(world.item(item).unwrap().weight));
    let (sum, most) = weights.fold((0, 0), |(sum, most), w| (sum + w, most + w.abs()));
    if most <= i32::MAX.into() {
        assert_eq!(i64::from(here), sum);
    }
    sum as i32
}

/// A player in the world as the driver prints them.
pub fn lines(world: &World, who: CharacterId) -> Vec<String> {
    let c = world.character(who).unwrap();
    let (about, traits, effects) = (c.about(), c.traits(), c.causes().effects());
    let (life, energy, money) = (c.life(), c.energy(), c.money());
    let p = c.player().unwrap();
    let worn = world.worn_changes(who);
    let seen = world.numbers_of(who).unwrap();
    let flags = world.flags_of(who).unwrap();
    let mut lines = Lines::default();
    let l = &mut lines;
    for tongue in p.learned.tongues.0 {
        l.number("tongue", tongue);
    }
    l.number("rent", p.home.rent);
    // The server has it once.
    assert_eq!(p.name.as_bytes(), about.name.as_bytes());
    l.text("name", p.name.as_bytes());
    l.text("short", about.short_description.as_bytes());
    l.text("description", about.description.as_bytes());
    l.text("title", p.title.as_bytes());
    l.text("password", p.account.password.0.as_bytes());
    l.number("birth", seen.birth);
    l.number("played", p.account.played);
    l.number("logon", p.account.logon);
    l.number("home", p.home.town);
    l.number("room", p.home.room);
    l.number("weight", seen.weight);
    l.number("height", seen.height);
    l.number("sex", seen.sex);
    l.number("classes", p.learned.classes);
    let levels = &p.learned.levels;
    levels
        .now
        .iter()
        .for_each(|level| l.number("level", *level));
    levels
        .highest
        .iter()
        .for_each(|level| l.number("highest level", *level));
    let of_classes = levels.now[..11].iter().copied().filter(|level| *level > 0);
    l.number("maxlevel", life.level());
    l.number("minlevel", of_classes.fold(life.level(), u8::min));
    l.number("race", traits.race);
    l.number("strength", seen.strength.points);
    l.number("strength added", seen.strength.percent);
    l.number("intelligence", seen.intelligence);
    l.number("wisdom", seen.wisdom);
    l.number("dexterity", seen.dexterity);
    l.number("constitution", seen.constitution);
    l.number("charisma", seen.charisma);
    l.number("mana", energy.mana());
    l.number("most mana", seen.more_mana);
    l.number("hit", life.hit_points());
    l.number("most hit", seen.most_hit_points);
    l.number("move", energy.movement());
    l.number("most move", seen.more_movement);
    l.number("armor", seen.armor);
    l.number("gold", money.in_hand());
    l.number("bank", money.in_bank());
    l.number("experience", life.experience());
    l.number("hitroll", seen.hit_bonus);
    l.number("damroll", seen.damage_bonus);
    l.number("bare hand size", p.hands.sides);
    l.number("bare hand number", p.hands.dice);
    l.number("dice", seen.dice);
    l.number("sides", seen.sides);
    l.number("hero", p.learned.hero);
    l.number("alignment", traits.alignment);
    l.number("practices", p.learned.practices);
    l.number("flags", p.settings.flags as i64);
    l.number("invisible", p.rank.invisible);
    l.number("trust", p.rank.trust);
    let changes = effects.changes(&worn);
    for n in 0..Skills::MOST {
        let own = p.learned.skills.get(n);
        let learned = skill(n, own.learned, &changes);
        if learned != 0 || own.recognised {
            l.line(
                &format!("skill {n}"),
                format!("{learned} {}", i32::from(own.recognised)),
            );
        }
    }
    seen.saving_throws
        .iter()
        .for_each(|throw| l.number("saving throw", *throw));
    let Conditions {
        drunk,
        full,
        thirst,
    } = about.conditions;
    for condition in [drunk, full, thirst] {
        l.number("condition", condition);
    }
    for (n, e) in effects.kept().iter().enumerate() {
        let Change { on, by, flags } = e.change;
        l.line(
            &format!("affect {n}"),
            format!("{} {} {by} {on} {flags}", e.of, e.left),
        );
    }
    l.number("affected", flags.affected.0 as i64);
    l.number("affected 2", flags.more.0 as i64);
    l.number("immune", flags.immunity.resistant.0);
    l.number("meta immune", flags.immunity.immune.0);
    l.number("susceptible", flags.immunity.susceptible.0);
    let poofs = &p.rank.poofs;
    l.number("poof mask", poofs.set);
    l.text("poofin", poofs.arrival.as_bytes());
    l.text("poofout", poofs.departure.as_bytes());
    l.number("delete", p.account.deletion);
    l.text("prompt", p.settings.prompt.as_bytes());
    l.number("guild", seen.guild);
    l.number("guild level", p.guild.level);
    l.number("channels", p.settings.channels);
    l.text("host", p.account.host.0.as_bytes());
    let death = p.learned.death.clone().unwrap_or_default();
    l.number("reserve", p.learned.death.is_some());
    l.number("reserve class", death.class);
    l.number("reserve level", death.level);
    l.number("reserve experience", death.experience as i32);
    l.number("wimpy", p.settings.wimpy);
    l.number("mother", p.youth.mother);
    l.number("father", p.youth.father);
    l.number("upbringing", p.youth.upbringing);
    l.number("age 12", p.youth.age_12);
    l.number("age 13", p.youth.age_13);
    l.number("age 14", p.youth.age_14);
    l.number("guild number", p.guild.papers.number);
    l.number("guild flags", p.guild.papers.flags);
    l.number("guild spare", p.guild.papers.spare);
    l.number("god position", p.rank.god.position);
    l.number("god commands", p.rank.god.commands);
    l.number("log", p.rank.log);
    l.number("pkill flags", p.kills.flags);
    l.number("pkill count", p.kills.count);
    l.number("pkill killed", p.kills.killed);
    l.number("hp system", p.learned.hit_point_rule);
    l.number("dropped", p.account.dropped);
    for alias in p.settings.aliases.iter() {
        l.text("alias", alias.word().as_bytes());
        l.text("for", alias.line().as_bytes());
    }
    l.number("position", life.position().number());
    let carried = world.items_in(Place::Carried(who));
    l.number(
        "carried weight",
        weight(world, carried, world.carried_weight(who)),
    );
    l.number("carried items", world.carried_count(who) as i64);
    items(world, who, l);
    // Nothing that this does not know.
    l.number("nothing else", 1);
    lines.0
}

/// What somebody wears and carries, each item followed by what is in it, and numbered in this order.
fn items(world: &World, who: CharacterId, l: &mut Lines) {
    let worn = Slot::ALL.into_iter().filter_map(|slot| {
        let item = world.worn(who, slot)?;
        Some((format!("worn {}", slot.number()), item))
    });
    let carried = world.items_in(Place::Carried(who));
    let all = worn.chain(carried.map(|item| ("carried".to_owned(), item)));
    let mut left: Vec<(String, ItemId)> = all.collect();
    left.reverse();
    for index in 0.. {
        let Some((at, id)) = left.pop() else { break };
        let item = world.item(id).unwrap();
        l.line(&format!("item {index}"), at);
        l.number(
            "number",
            if item.number() == ItemNumber::NONE {
                65_535
            } else {
                item.number().0
            },
        );
        l.number("kind", item.kind.number());
        l.number("wear", item.wear.0);
        item.values
            .iter()
            .for_each(|value| l.number("value", *value));
        l.number("flags", item.flags.0 as i64);
        l.number("weight", item.weight);
        let all = weight(world, [id].into_iter(), world.weight(id));
        l.number("weight inside", all.wrapping_sub(item.weight));
        l.number("timer", item.kept.timer);
        l.number("cost", item.cost);
        l.number("rent", item.rent);
        l.number("level", item.level);
        l.number("durability", item.durability);
        l.number("encumbrance", item.encumbrance);
        l.number("no loot", item.kept.no_loot);
        l.text("name", item.name.as_bytes());
        l.text("short", item.short_description.as_bytes());
        l.text("description", item.description.as_bytes());
        l.text("action", item.action_description.as_bytes());
        for effect in &item.effects {
            l.line("effect", format!("{} {}", effect.on, effect.by));
        }
        let mut inside: Vec<_> = world.items_in(Place::Inside(id)).collect();
        inside.reverse();
        left.extend(inside.into_iter().map(|item| (format!("in {index}"), item)));
    }
}
