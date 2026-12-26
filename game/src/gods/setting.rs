//! What a god sets by hand, for the whole game or for one: `do_set` in act.wizard.c, as patches 0372 and 0393
//! have it. Which numbers go where is in [`Field`], and what each of them changes belongs to the world.

use super::favors::by_name;
use super::system::tells_all;
use super::{Field, Number, between};
use crate::calendar::hour::Calendar;
use crate::channels::log::all_gods_read;
use crate::class::ClassSet;
use crate::commands::{Group, Groups, begins, first_that_counts};
use crate::effects::race;
use crate::find::{People, Wanted, person};
use crate::idle;
use crate::player::MOST_TRUST;
use crate::session::RACES;
use crate::telling::Telling;
use crate::world::flags::PlayerFlags;
use crate::world::live::money::Purse;
use crate::world::live::{
    Alms, Character, CharacterId, Condition, Duels, Energy, GuildEntry, Mark, World,
};
use crate::world::trust;
use rules::effects::numbers::{Strength, YEAR};

pub trait Setting: idle::Scene {
    fn calendar(&mut self) -> &mut Calendar;
}

/// What is so for everybody. The server looks for these first, in this order.
const EVERYBODYS: [Field; 9] = [
    Field::Chaos,
    Field::PlayersKill,
    Field::FountainLevel,
    Field::FountainGold,
    Field::Groups,
    Field::DeadlyAreas,
    Field::Disaster,
    Field::Pirates,
    Field::CasinoBank,
];

/// What somebody has. All but the first are no numbers of a [`Field`].
#[derive(Clone, Copy)]
enum Has {
    Number(Field),
    Race,
    /// No list of gods has them.
    Unlisted,
    Denied,
    /// On, or off if it was on.
    Chosen(&'static str, PlayerFlags),
    Trackless,
    Marks,
}

impl Has {
    const fn name(self) -> &'static str {
        match self {
            Has::Number(field) => field.name(),
            Has::Race => "race",
            Has::Unlisted => "nowiz",
            Has::Denied => "deny",
            Has::Chosen(name, _) => name,
            Has::Trackless => "notrack",
            Has::Marks => "delete",
        }
    }
}

/// In the order in which the server looks for them, which counts for whoever types half a word.
const ONES: [Has; 46] = {
    use Field::*;
    use Has::*;
    [
        Number(SeesInvisible),
        Number(GuildLevel),
        Number(SeemsOfGuild),
        Number(Guild),
        Number(GuildFlags),
        Number(Idle),
        Unlisted,
        Number(Alignment),
        Number(Classes),
        Number(Experience),
        Number(Level),
        Number(Sex),
        Race,
        Number(HitPoints),
        Number(MostHitPoints),
        Number(HitBonus),
        Number(DamageBonus),
        Number(Armor),
        Number(Bank),
        Number(Gold),
        Number(Practices),
        Number(Age),
        Number(Strength),
        Number(MoreStrength),
        Number(Intelligence),
        Number(Wisdom),
        Number(Dexterity),
        Number(Constitution),
        Number(Charisma),
        Denied,
        Number(Peaceful),
        Chosen("brujah", PlayerFlags::BRUJAH),
        Chosen("summon", PlayerFlags::SUMMON),
        Chosen("showdam", PlayerFlags::SHOW_DAM),
        Trackless,
        Number(Mana),
        Number(Movement),
        Number(MostMovement),
        Number(BareHandDice),
        Number(BareHandSides),
        Number(Quenched),
        Number(Full),
        Number(Drunk),
        Number(Trust),
        Number(Home),
        Marks,
    ]
};

const NOT_A_MONSTER: &str = "You can't do this to a mob!\n\r";

/// `@set`
pub fn set(game: &mut impl Setting, who: CharacterId, argument: &[u8]) {
    if !game.world().is_themselves(who) {
        return game.tell(who, "Siwwy Wabbit. @set is for gods.\n\r");
    }
    if argument.is_empty() {
        return game.tell(who, "Usage: @set <field> <char> <value>\n\r");
    }
    let (word, behind) = first_that_counts(argument);
    let (name, behind) = first_that_counts(behind);
    let (typed, behind) = first_that_counts(behind);
    if begins(&word, "help") {
        return explains(game, who);
    }
    let mut all = EVERYBODYS.into_iter();
    if let Some(field) = all.find(|field| begins(&word, field.name())) {
        return sets_for_all(game, who, field, &name);
    }
    let Some(other) = person(game, who, Wanted::read(&name), People::HereOrInTheWorld) else {
        return game.tell(who, "I don't see that person here \n\r");
    };
    let mut ones = ONES.into_iter();
    match ones.find(|has| begins(&word, has.name())) {
        None => explains(game, who),
        Some(Has::Number(Field::Strength)) => sets_strength(game, who, other, &typed),
        Some(Has::Number(Field::Age)) => sets_age(game, who, other, &typed),
        Some(Has::Number(Field::Level)) => sets_level(game, who, other, &typed, behind),
        Some(Has::Number(Field::Trust)) => sets_trust(game, who, other, &typed),
        Some(Has::Number(field)) => {
            if let Some(number) = asks(game, who, field, &typed) {
                sets(game, who, other, number);
            }
        }
        Some(Has::Race) => sets_race(game, who, other, &typed),
        Some(Has::Unlisted) => {
            let is = game.world().character(other);
            if !is.is_some_and(Character::is_player) {
                return game.tell(who, "You can't do that to a mob!\n\r");
            }
            let is_listed = typed.eq_ignore_ascii_case(b"off");
            let flag = PlayerFlags::NOWIZ;
            game.world_mut().choose(other, flag, !is_listed);
            let text = match is_listed {
                true => "Player will now be listed as a god.\n\r",
                false => "Player will no longer be listed as a god.\n\r",
            };
            game.tell(who, text);
        }
        Some(Has::Denied) if game.world().is_themselves(other) => {
            turns(game.world_mut(), other, PlayerFlags::DENY);
        }
        Some(Has::Marks) if game.world().is_themselves(other) => marks(game, who, other, &typed),
        Some(Has::Denied | Has::Marks) => game.tell(who, NOT_A_MONSTER),
        Some(Has::Chosen(name, flag)) => {
            let is_on = turns(game.world_mut(), other, flag);
            says_flag(game, who, name, is_on, "\n\r");
        }
        Some(Has::Trackless) => {
            let is_on = game.world_mut().turns_trackless(other);
            says_flag(game, who, "notrack", is_on, "\n");
        }
    }
}

/// On, or off if it was on. Says which.
fn turns(world: &mut World, who: CharacterId, flag: PlayerFlags) -> bool {
    let is_on = !world.has_chosen(who, flag);
    world.choose(who, flag, is_on);
    is_on
}

fn says_flag(game: &mut impl Telling, who: CharacterId, name: &str, is_on: bool, end: &str) {
    let done = if is_on { "added" } else { "removed" };
    game.tell(who, format!("{name} flag {done}{end}").as_bytes());
}

/// The number that they typed for this. If it does not go there, they read which ones do.
fn asks(game: &mut impl Telling, who: CharacterId, field: Field, typed: &[u8]) -> Option<Number> {
    match field.number(typed) {
        Ok(number) => Some(number),
        Err(why) => {
            game.tell(who, why.to_string().as_bytes());
            None
        }
    }
}

fn explains(game: &mut impl Telling, who: CharacterId) {
    for line in [
        "Use one of these fields:\n\r",
        "fountlev   fountgold    chaos       disaster     pirate\n\r",
        "casino     alignment    class       experience   level\n\r",
        "sex        race         hitpts      mhitpts      board\n\r",
        "tohit      todam        armorclass  bank         gold\n\r",
        "practice   age          str         stradd       int\n\r",
        "wis        dex          con         chr          peaceful\n\r",
        "mana       thirst       hunger      drunk        home\n\r",
        "delete     move         maxmove     nowiz        bhhit\n\r",
        "bhsize     bhdice       housed      trust        pkill\n\r",
        "seeinvis   guild        glevel      gnumber      gflags\n\r",
        "deny       showdam      protect     summon       notrack\n\r",
        "timer      group        areafx\n\r",
    ] {
        game.tell(who, line);
    }
}

// ---- For everybody ----

fn sets_for_all(game: &mut impl Setting, who: CharacterId, field: Field, typed: &[u8]) {
    let Some(number) = asks(game, who, field, typed) else {
        let choices = match field {
            Field::Groups => [
                "1 - Turns group restrictions off.\n\r",
                "2 - Turns group restrictions on.\n\r",
            ],
            Field::DeadlyAreas => [
                "1 - Makes Area FX safe for players.\n\r",
                "2 - Makes Area FX hurt players not following.\n\r",
            ],
            _ => return,
        };
        game.tell(who, "You must provide one of the following values:\n\r");
        for choice in choices {
            game.tell(who, choice);
        }
        return;
    };
    let (field, number) = (number.field(), number.number());
    match field {
        Field::Chaos => sets_chaos(game, who, number == 1),
        Field::PlayersKill => sets_duels(game, who, Duels::from_number(number)),
        Field::FountainLevel => {
            let alms = game.world().alms();
            let level = number as u8;
            game.world_mut().set_alms(Alms { level, ..alms });
            let text = format!("The fountain will now give experience up to level {level}.\n\r");
            game.tell(who, text.as_bytes());
        }
        Field::FountainGold => {
            let alms = game.world().alms();
            let gold = number as u32;
            game.world_mut().set_alms(Alms { gold, ..alms });
            let text = format!("The fountain will now give {gold} coins.\n\r");
            game.tell(who, text.as_bytes());
        }
        Field::Groups => {
            let are_open = number == 1;
            game.world_mut().opens_groups(are_open);
            let (text, news) = match are_open {
                true => (
                    "Group restrictions have been turned off.\n\r",
                    "$CWThe gods favor the young and inexperienced - $CRTrains are GO!.$CN",
                ),
                false => (
                    "Group restrictions have been turned on.\n\r",
                    "$CWThe gods demand more exploration - Trains are $CRDEAD$CW.$CN",
                ),
            };
            game.tell(who, text);
            tells_all(game, who, news.as_bytes());
        }
        Field::DeadlyAreas => {
            let are_deadly = number == 2;
            game.world_mut().makes_areas_deadly(are_deadly);
            let (text, news) = match are_deadly {
                true => (
                    "Area FX is now Deadly!.\n\r",
                    "$CRThe gods demand new souls. Beware of powerful area effects that spread destruction in \
                     our lands, as they will destroy you!$CN",
                ),
                false => (
                    "Area FX is now harmless to players.\n\r",
                    "$CWThe gods have claimed enough deaths, you may now travel in peace, unharmed from area \
                     effects.$CN",
                ),
            };
            game.tell(who, text);
            tells_all(game, who, news.as_bytes());
        }
        Field::Disaster => {
            game.calendar().disaster_ordered = number;
            let text = match number {
                1 => "An earthquake will occur at 11am game time.\n\r",
                2 => "A volcano will errupt  upon the land at 2am game time.\n\r",
                3 => "A lightning storm will scorch the land at 11pm game time.\n\r",
                4 => "A tornado will rip across the land at 12am game time.\n\r",
                5 => "A dark cloud will decend upon the land at 1am game time.\n\r",
                _ => return,
            };
            game.tell(who, text);
        }
        Field::Pirates => {
            game.calendar().pirates_ordered = number;
            let difficulty = match number {
                1 => "HARD",
                2 => "EASY",
                3 => "MEDIUM",
                _ => return,
            };
            let text = format!(
                "Ok.  A pirate quest of {difficulty} difficulty will occur at 4am game time.\n\r"
            );
            game.tell(who, text.as_bytes());
        }
        Field::CasinoBank => {
            game.world_mut().casino_has(number);
            game.tell(who, "Casino bank set.\n\r");
        }
        _ => {}
    }
}

fn sets_chaos(game: &mut impl Setting, who: CharacterId, is_on: bool) {
    game.world_mut().set_chaos(is_on);
    if is_on {
        for line in [
            "Chaos Night variables set.  This will turn on auto-restore for deaths,\n\r",
            "and in the future, it will undoubtedly do more.\n\r",
        ] {
            game.tell(who, line);
        }
        all_gods_read(game, "Chaos variables turned on.");
    } else {
        game.tell(who, "Chaos Night variables inactivated.\n\r");
        all_gods_read(game, "Chaos variables turned off.");
    }
}

fn sets_duels(game: &mut impl Setting, who: CharacterId, duels: Duels) {
    game.world_mut().allow_duels(duels);
    let (text, log, news) = match duels {
        Duels::Guilds => (
            "Pkill is now turned on for players.\n\r",
            "Pkill turned on.",
            "$CWClan Pkill turned on. Enjoy.$CN",
        ),
        Duels::Everybody => (
            "Arena Pkill is now turned on for players.\n\r",
            "Arena Pkill turned on.",
            "$CWArena Pkill turned on. GO HOUSE!$CN",
        ),
        Duels::Off => (
            "Pkill is now turned off.\n\r",
            "Pkill turned off.",
            "$CWAs the gods wave the Pansey Wand, Peace spreads across the land...$CN",
        ),
    };
    game.tell(who, text);
    all_gods_read(game, log);
    tells_all(game, who, news.as_bytes());
}

// ---- For one ----

/// A number that goes there, whoever they are.
fn sets(game: &mut impl Setting, who: CharacterId, other: CharacterId, value: Number) {
    let (field, number) = (value.field(), value.number());
    let mine = game.world().rank(who).trust;
    let world = game.world_mut();
    let (byte, word) = (number as i8, number as i16);
    match field {
        Field::SeesInvisible => {
            let up_to = number.min(mine.number().into());
            world.lets_see(other, up_to);
            let name = world
                .character(other)
                .map(|is| &is.about().short_description);
            let name = name.map_or(&b""[..], |name| name.as_bytes());
            let text = format!(" can now see to invis level {up_to}\n\r");
            let text = [name, text.as_bytes()].concat();
            game.tell(who, &text);
        }
        Field::GuildLevel => world.has_papers(other, GuildEntry::Level(byte)),
        Field::SeemsOfGuild => world.seems_of_guild(other, number),
        Field::Guild => world.has_papers(other, GuildEntry::Number(number)),
        Field::GuildFlags => world.has_papers(other, GuildEntry::Flags(number)),
        Field::Idle => game.absent().is_idle_for(other, number),
        Field::Alignment => world.has_alignment(other, number),
        Field::Classes => world.has_classes(other, ClassSet(number as u16)),
        Field::Experience => world.has_experience(other, number),
        Field::Sex => world.is_seen_with(other, |seen| seen.sex = byte),
        Field::HitPoints => world.sets_hit_points(other, number),
        Field::MostHitPoints => {
            world.is_seen_with(other, |seen| seen.most_hit_points = number);
            // Whoever lay there stunned and has hit points gets up.
            let _ = world.heal(other, 0, 0);
        }
        Field::HitBonus => world.is_seen_with(other, |seen| seen.hit_bonus = word),
        Field::DamageBonus => world.is_seen_with(other, |seen| seen.damage_bonus = word),
        Field::Armor => world.is_seen_with(other, |seen| seen.armor = word),
        Field::Bank => {
            let _ = world.has_gold(Purse::Bank(other), number as u32);
        }
        Field::Gold => {
            let _ = world.has_gold(Purse::Hand(other), number as u32);
        }
        Field::Practices => world.has_practices(other, byte),
        Field::MoreStrength => {
            let is = world.character(other);
            if is.is_none_or(|is| is.causes().own().strength.points != 18) {
                return game.tell(who, "Str must be 18 to set this.\n\r");
            }
            let (points, percent) = (18, word);
            world.has_strength(other, Strength { points, percent });
        }
        Field::Intelligence => world.is_seen_with(other, |seen| seen.intelligence = byte),
        Field::Wisdom => world.is_seen_with(other, |seen| seen.wisdom = byte),
        Field::Dexterity => world.is_seen_with(other, |seen| seen.dexterity = byte),
        Field::Constitution => world.is_seen_with(other, |seen| seen.constitution = byte),
        Field::Charisma => world.is_seen_with(other, |seen| seen.charisma = byte),
        Field::Peaceful => world.keeps_peace(number == 1),
        Field::Mana => {
            world.is_seen_with(other, |seen| seen.more_mana = word);
            has_energy(world, other, |left| Energy::new(word, left.movement()));
        }
        Field::Movement => has_energy(world, other, |left| Energy::new(left.mana(), word)),
        Field::MostMovement => world.is_seen_with(other, |seen| seen.more_movement = word),
        Field::BareHandDice => world.is_seen_with(other, |seen| seen.dice = byte),
        Field::BareHandSides => world.is_seen_with(other, |seen| seen.sides = byte),
        Field::Quenched => world.has_condition(other, Condition::Quenched, byte),
        Field::Full => world.has_condition(other, Condition::Full, byte),
        Field::Drunk => world.has_condition(other, Condition::Drunk, byte),
        Field::Home => world.has_a_home(other, number),
        // These have a function of their own, or are for everybody.
        _ => {}
    }
}

fn has_energy(world: &mut World, who: CharacterId, change: impl FnOnce(&Energy) -> Energy) {
    if let Some(energy) = world.character(who).map(|is| change(is.energy())) {
        world.has_energy(who, energy);
    }
}

/// `18+50` is 18 with 50 more on top of it.
fn sets_strength(game: &mut impl Setting, who: CharacterId, other: CharacterId, typed: &[u8]) {
    let plus = typed.iter().position(|letter| *letter == b'+');
    let (typed, percent) = match plus.filter(|at| *at > 0) {
        Some(at) => match asks(game, who, Field::MoreStrength, &typed[at + 1..]) {
            Some(percent) => (&typed[..at], percent.number()),
            None => return,
        },
        None => (typed, 0),
    };
    if let Some(points) = asks(game, who, Field::Strength, typed) {
        let points = points.number();
        let strength = Strength {
            points: points as i8,
            percent: if points == 18 { percent as i16 } else { 0 },
        };
        game.world_mut().has_strength(other, strength);
    }
}

/// So many years older, or younger.
fn sets_age(game: &mut impl Setting, who: CharacterId, other: CharacterId, typed: &[u8]) {
    let now = game.now().0;
    let Some(born) = game.world().numbers_of(other).map(|numbers| numbers.born) else {
        return;
    };
    let years = now.wrapping_sub(born) / YEAR;
    match Field::Age.added(typed, years) {
        Ok(more) => {
            let more = YEAR * i64::from(more.number());
            let world = game.world_mut();
            world.is_seen_with(other, |seen| seen.born = seen.born.wrapping_sub(more));
        }
        Err(why) => game.tell(who, why.to_string().as_bytes()),
    }
}

/// `mage`, say, or `all`.
fn sets_level(
    game: &mut impl Setting,
    who: CharacterId,
    other: CharacterId,
    typed: &[u8],
    behind: &[u8],
) {
    let (word, _) = first_that_counts(behind);
    let class = by_name(&word);
    if class.is_none() && !begins(&word, "all") {
        for line in [
            "Usage: @set level <char> <level> <class>\n\r",
            "Where <class> is an abbreviation for a valid class, or the word all\n\r",
        ] {
            game.tell(who, line);
        }
        return;
    }
    let Some(level) = asks(game, who, Field::Level, typed) else {
        return;
    };
    let world = game.world();
    let mine = world.rank(who).trust;
    if world.is_themselves(other) {
        if world.rank(other).trust > mine && other != who {
            let name = world.character(who).map(|is| &is.about().short_description);
            let name = name.map_or(&b""[..], |name| name.as_bytes());
            let text = [name, b" just tried to change your level.\n\r"].concat();
            return game.tell(other, &text);
        }
        if mine < trust::IMPLEMENTOR {
            return game.tell(who, "You can't do that quite yet\n\r");
        }
    }
    game.world_mut()
        .has_level(other, class, level.number() as u8);
}

/// A race has a name, and a mortal has one of those that a newcomer can choose.
fn sets_race(game: &mut impl Setting, who: CharacterId, other: CharacterId, typed: &[u8]) {
    let number = match between("race", typed, 0..=race::LAST.into()) {
        Ok(number) => number,
        Err(why) => return game.tell(who, why.to_string().as_bytes()),
    };
    let world = game.world();
    let is_mortal = world.is_themselves(other) && !world.rank(other).trust.is_god();
    let mut chosen = RACES.iter();
    if is_mortal && !chosen.any(|race| race.number == number) {
        return game.tell(who, "A mortal can only have a player race.\n\r");
    }
    game.world_mut().is_of_race(other, number as i16);
}

/// Only the highest gods make others gods.
fn sets_trust(game: &mut impl Setting, who: CharacterId, other: CharacterId, typed: &[u8]) {
    let world = game.world();
    let me = world.character(who).and_then(|is| is.player());
    let may = me.is_some_and(|me| {
        let groups = Groups(me.rank.god.commands.into());
        groups.has(Group::Wizset) && me.rank.trust >= MOST_TRUST
    });
    if !may {
        return game.tell(who, "The IMPs laugh at you.\n\r");
    }
    let Some(trust) = asks(game, who, Field::Trust, typed) else {
        return;
    };
    let trust = trust.number();
    let world = game.world_mut();
    if !world.is_trusted(other, trust as i8) {
        return game.tell(who, super::ONLY_PLAYERS);
    }
    let name = world
        .character(other)
        .map(|is| &is.about().short_description);
    let name = name.map_or(&b""[..], |name| name.as_bytes());
    let text = [name, format!(" trust set to {trust}.\n\r").as_bytes()].concat();
    game.tell(who, &text);
}

/// Whether somebody may be deleted.
fn marks(game: &mut impl Setting, who: CharacterId, other: CharacterId, typed: &[u8]) {
    const MARKS: [(&str, Mark, &str); 3] = [
        ("delete", Mark::Delete, "Delete"),
        ("protect", Mark::Protect, "Protect"),
        ("housed", Mark::Housed, "Housed"),
    ];
    let Some((_, mark, name)) = MARKS.into_iter().find(|(word, ..)| begins(typed, word)) else {
        for line in [
            "Usage @set delete <player> [delete | protect]\n\r",
            "  to toggle the delete or protect flags\n\r",
        ] {
            game.tell(who, line);
        }
        return;
    };
    let Some(is_on) = game.world_mut().turns_mark(other, mark) else {
        let text = "This character is protected, you must remove the protect flag first.\n\r";
        return game.tell(who, text);
    };
    let done = if is_on { "set" } else { "removed" };
    game.tell(who, format!("{name} flag {done}.\n\r").as_bytes());
}
