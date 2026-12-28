//! From the world into a save: `SaveChar` in recept.c and `write_player` in db.player.c. Whoever
//! leaves the world with it goes through [`leaving`](crate::leaving).

use crate::calendar::UnixTime;
use crate::class::Class;
use crate::effects::saved;
use crate::save::record::Times;
use crate::save::record::{
    Abilities, Body, Character as Written, Conditions, Guild, Levels, Names, Points,
};
use crate::save::{Effects, Holder, Items, LongText, NotAdded, Private, Save, ShortText, Writable};
use crate::session::Standing;
use crate::world::live::player::Player;
use crate::world::live::{About, Belonging, CharacterId, Condition, ItemId, Login, Place};
use crate::world::live::{ToSave, World};

use super::equipment::Equipment;
use super::{ToWrite, standing};

/// What is written down of somebody.
#[derive(Debug, PartialEq)]
pub struct Saved {
    pub save: ToWrite,
    /// How many bytes at the ends of texts a save has no room for. They are still in the game.
    pub lost: usize,
}

/// Why nothing can be written down. The save that is there must stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotSave {
    /// They are not in the world any more, or are a monster with nobody in it.
    NoPlayer,
    Items(NotPacked),
}

/// Writes down a player as they are at the time `now`, in seconds since 1970, if they are to be
/// found in `room` the next time. They play on. Whoever is in another body is written down as they
/// would be in their own one, and any of the two can be asked for.
///
/// Nothing of the character changes, but for two things that the server does at each save: see
/// `was_saved` in [`live::player`](crate::world::live::player).
pub fn save(world: &mut World, who: CharacterId, room: i32, now: i64) -> Result<Saved, CannotSave> {
    let (save, lost) = write_down(world, who, room, now)?;
    Ok(Saved { save, lost })
}

/// What the lists of the gods have of somebody who is in the world, as they are now.
pub fn standing_of(world: &World, who: CharacterId) -> Option<Standing> {
    let logon = world.player_of(who)?.account.logon;
    let (save, _) = written(world, who, 0, logon, None).ok()?;
    Some(standing(save.save()))
}

/// The save, and how much of it is lost.
type WrittenDown = Result<(ToWrite, usize), CannotSave>;

fn write_down(world: &mut World, who: CharacterId, room: i32, now: i64) -> WrittenDown {
    if !world.was_saved(who, now) {
        return Err(CannotSave::NoPlayer);
    }
    written(world, who, room, now, None)
}

/// A proposed player save does not yet change the clock, rent or worn
/// flags. A posted item stays in hand until the delivery is certain.
struct Preview {
    rent: i32,
    sent: Option<(ItemId, i32)>,
}

pub(super) fn proposed(
    world: &World,
    who: CharacterId,
    now: i64,
    post: Option<(ItemId, u32)>,
) -> Option<ToWrite> {
    let room = super::saving::IN_THE_GAME;
    let rent = crate::rent::Rates::of(room).asks(world, who);
    let sent = if let Some((item, price)) = post {
        let owner = world.to_save(who, UnixTime(now))?;
        if owner.has != who || world.place(item) != Some(Place::Carried(who)) {
            return None;
        }
        let left = owner.money.in_hand().checked_sub(price)?;
        Some((item, left.cast_signed()))
    } else {
        None
    };
    let (save, _) = written(world, who, room, now, Some(Preview { rent, sent })).ok()?;
    Some(save)
}

/// What a save has of somebody, who is only looked at.
fn written(
    world: &World,
    who: CharacterId,
    room: i32,
    now: i64,
    preview: Option<Preview>,
) -> WrittenDown {
    let to_save = world.to_save(who, UnixTime(now));
    let to_save = to_save.ok_or(CannotSave::NoPlayer)?;
    let ToSave { login, player, .. } = to_save;
    let mut lost = 0;
    let names = names(to_save.about, login, player, &mut lost);
    let (password, more) = ShortText::cut(login.password().as_bytes());
    lost += more;
    let mut character = numbers(&to_save, names, Private(password), room);
    let omit = preview.and_then(|preview| {
        character.rent = preview.rent;
        character.times.played = player.account.played_through(now);
        character.times.logon = now as i32;
        preview.sent.map(|(item, coins)| {
            character.points.gold = coins;
            item
        })
    });
    let mut list = Equipment::default();
    let save = Save {
        character,
        items: items(world, to_save.has, &mut lost, omit, &mut list).map_err(CannotSave::Items)?,
        aliases: player.settings.aliases.to_save(),
    };
    Ok((ToWrite::new(Writable::of_the_world(save), list), lost))
}

fn names(about: &About, login: &Login, player: &Player, lost: &mut usize) -> Names {
    let mut cut = |text: &[u8]| {
        let (kept, more) = LongText::cut(text);
        *lost += more;
        kept
    };
    Names {
        name: cut(login.name().as_bytes()),
        short_description: cut(about.short_description.as_bytes()),
        description: cut(about.description()),
        title: player.title.clone().unwrap_or_default(),
    }
}

/// All that they wear and carry and a save keeps.
pub(super) fn items(
    world: &World,
    who: CharacterId,
    lost: &mut usize,
    omit: Option<ItemId>,
    list: &mut Equipment,
) -> Result<Items, NotPacked> {
    let mut items = Items::default();
    let holder = |place| match place {
        Place::Worn(_, slot) => Holder::Worn(slot),
        _ => Holder::Carried,
    };
    let mut things = world.to_write_down(who);
    // Keep every index used by the other containers. A posted item has
    // no contents and is carried directly by the sender.
    if let Some(omit) = omit {
        for entry in &mut things {
            if entry.item == omit {
                entry.is_kept = false;
            }
        }
    }
    list.pack(world, things, holder, &mut items, lost)?;
    Ok(items)
}

/// Why no file can have these things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotPacked {
    /// There is no room for this many.
    Items(NotAdded),
    /// This one is on the list and not in the world. A file without it would lose it.
    Gone(ItemId),
}

/// Those that a file keeps go behind the items that are there: `putobject` in db.player.c. `holder` says of
/// the places that the list is about who or what has them in the file. `lost` grows by the bytes of texts
/// that a file has no room for.
pub(crate) fn pack(
    world: &World,
    belongings: Vec<Belonging>,
    holder: impl Fn(Place) -> Holder,
    items: &mut Items,
    lost: &mut usize,
) -> Result<(), NotPacked> {
    Equipment::default().pack(world, belongings, holder, items, lost)
}

/// The numbers as they are. Those that are wider in the game lose what a save has no room for.
fn numbers(to_save: &ToSave, names: Names, password: Private, room: i32) -> Written {
    let ToSave {
        player,
        own,
        energy,
        conditions,
        money,
        ..
    } = to_save;
    let (account, learned, rank) = (&player.account, &player.learned, &player.rank);
    Written {
        tongues: learned.tongues,
        rent: player.home.rent,
        names,
        password,
        times: Times {
            birth: own.born as i32,
            played: account.played,
            logon: account.logon as i32,
        },
        home: player.home.as_saved(),
        room,
        body: Body {
            weight: own.weight as u8,
            height: own.height as u8,
            sex: own.sex,
        },
        classes: learned.classes,
        levels: Levels {
            now: std::array::from_fn(|n| match n.checked_sub(Class::ALL.len()) {
                None => to_save.levels.0[n],
                Some(n) => learned.of_no_class[n],
            }),
            highest: learned.highest,
        },
        race: to_save.race,
        abilities: Abilities {
            strength: own.strength.points,
            more_strength: own.strength.percent as i8,
            intelligence: own.intelligence,
            wisdom: own.wisdom,
            dexterity: own.dexterity,
            constitution: own.constitution,
            charisma: own.charisma,
        },
        points: Points {
            mana: energy.mana(),
            more_mana: own.more_mana,
            hit: to_save.hit_points,
            most_hit: own.most_hit_points,
            movement: energy.movement(),
            more_movement: own.more_movement,
            armor: own.armor,
            gold: money.in_hand().cast_signed(),
            bank: money.in_bank().cast_signed(),
            experience: to_save.experience as u32,
            hit_bonus: own.hit_bonus,
            damage_bonus: own.damage_bonus,
            hand_sides: player.hands.sides,
            hand_dice: player.hands.dice,
            hero: learned.hero,
        },
        alignment: to_save.alignment,
        practices: learned.practices,
        flags: player.settings.flags.0 as u32,
        invisible: rank.invisible,
        trust: rank.trust,
        skills: learned.skills.clone(),
        saving_throws: own.saving_throws,
        conditions: Conditions {
            drunk: conditions.of(Condition::Drunk),
            full: conditions.of(Condition::Full),
            thirst: conditions.of(Condition::Quenched),
        },
        effects: Effects(saved::in_save(to_save.effects)),
        poofs: rank.poofs.clone(),
        deletion: account.deletion,
        prompt: player.settings.prompt.clone(),
        guild: Guild {
            number: own.guild as u8,
            level: player.guild.level,
        },
        channels: player.settings.channels.bits(),
        host: account.host.clone(),
        death: learned.death.clone(),
        wimpy: player.settings.wimpy,
        youth: player.youth.clone(),
        guild_papers: player.guild.papers.clone(),
        god: rank.god.clone(),
        log: rank.log.bits() as i32,
        kills: player.kills.clone(),
        hit_point_rule: learned.hit_point_rule,
        dropped: account.dropped as u16,
    }
}
