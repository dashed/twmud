//! From the world into a save: `SaveChar` in recept.c and `write_player` in db.player.c.

use crate::calendar::UnixTime;
use crate::class::Class;
use crate::effects::saved;
use crate::save::record::Times;
use crate::save::record::{
    Abilities, Body, Character as Written, Conditions, Guild, Levels, Names, Points,
};
use crate::save::{
    Effects, Holder, Installed, Items, LongText, NotAdded, Private, Save, ShortText, Writable,
};
use crate::session::Standing;
use crate::slot::Slot;
use crate::world::live::player::Player;
use crate::world::live::{
    About, Attackers, CannotLeave, CharacterId, Condition, ItemId, Left, Login, Place, ToSave,
    World,
};

use super::{ToWrite, item, standing};

/// What is written down of somebody.
#[derive(Debug, PartialEq)]
pub struct Saved {
    pub save: ToWrite,
    /// How many bytes at the ends of texts a save has no room for. They are still in the game.
    pub lost: usize,
}

/// Somebody has left, with all that they own.
#[derive(Debug, PartialEq)]
pub struct Departed {
    /// They follow nobody now.
    pub followers: Vec<CharacterId>,
    /// They sit on nothing now.
    pub rider: Option<CharacterId>,
    pub attackers: Attackers,
}

/// Why nothing can be written down. The save that is there must stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CannotSave {
    /// They are not in the world any more, or are a monster with nobody in it.
    NoPlayer,
    /// They own more than a save has room for.
    Items(NotAdded),
}

/// Writes down a player as they are at the time `now`, in seconds since 1970, if they are to be
/// found in `room` the next time. They play on. Whoever is in another body is written down as they
/// would be in their own one, and any of the two can be asked for.
///
/// Nothing of the character changes, but for two things that the server does at each save: see
/// `was_saved` in [`live::player`](crate::world::live::player).
pub fn save(world: &mut World, who: CharacterId, room: i32, now: i64) -> Result<Saved, CannotSave> {
    let (save, lost) = write_down(world, who, room, now)?;
    let save = ToWrite::new(save);
    Ok(Saved { save, lost })
}

/// Takes them out of the world with all that they own, which is in their file for certain. That one says
/// so, and nobody leaves without one, or with that of somebody else:
///
/// ```compile_fail,E0061
/// use game::world::live::{CharacterId, World};
/// fn leaves(world: &mut World, who: CharacterId) {
///     let _ = game::player::leave(world, who);
/// }
/// ```
///
/// It has to be the last thing that is done with them: what they get between their save and this is in
/// no file.
///
/// What they own ends here, and what their file has counts from now on for the zones that make more of
/// it. What a save does not keep is gone, and a zone can make it again.
pub fn leave(
    world: &mut World,
    who: CharacterId,
    saved: Installed,
) -> Result<Departed, CannotLeave> {
    let (_, left) = world.extract_saved(world.who_is(who), saved)?;
    let Left {
        followers,
        rider,
        attackers,
        // It is in the save.
        money: _,
    } = left;
    Ok(Departed {
        followers,
        rider,
        attackers,
    })
}

/// What the lists of the gods have of somebody who is in the world, as they are now.
pub fn standing_of(world: &World, who: CharacterId) -> Option<Standing> {
    let logon = world.player_of(who)?.account.logon;
    let (save, _) = written(world, who, 0, logon).ok()?;
    Some(standing(save.save()))
}

/// The save, and how much of it is lost.
type WrittenDown = Result<(Writable, usize), CannotSave>;

fn write_down(world: &mut World, who: CharacterId, room: i32, now: i64) -> WrittenDown {
    if !world.was_saved(who, now) {
        return Err(CannotSave::NoPlayer);
    }
    written(world, who, room, now)
}

/// What a save has of somebody, who is only looked at.
fn written(world: &World, who: CharacterId, room: i32, now: i64) -> WrittenDown {
    let to_save = world.to_save(who, UnixTime(now));
    let to_save = to_save.ok_or(CannotSave::NoPlayer)?;
    let ToSave { login, player, .. } = to_save;
    let mut lost = 0;
    let names = names(to_save.about, login, player, &mut lost);
    let (password, more) = ShortText::cut(login.password().as_bytes());
    lost += more;
    let save = Save {
        character: numbers(&to_save, names, Private(password), room),
        items: items(world, to_save.has, &mut lost).map_err(CannotSave::Items)?,
        aliases: player.settings.aliases.to_save(),
    };
    Ok((Writable::of_the_world(save), lost))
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
        description: cut(about.description.as_bytes()),
        title: player.title.clone(),
    }
}

/// All that they wear, in the order of the places, and then what they carry, each followed by what
/// is in it. An item that costs nothing to keep, not even 0, is not kept, and neither is what is in
/// it.
///
/// This goes no deeper itself: a damaged save can have 30,000 bags, each in the one before.
fn items(world: &World, who: CharacterId, lost: &mut usize) -> Result<Items, NotAdded> {
    let mut items = Items::default();
    let worn = Slot::ALL.into_iter().filter_map(|slot| {
        let item = world.worn(who, slot)?;
        Some((Holder::Worn(slot), item))
    });
    let carried = world.items_in(Place::Carried(who));
    // The next one is the last.
    let mut left: Vec<(Holder, ItemId)> = worn
        .chain(carried.map(|item| (Holder::Carried, item)))
        .collect();
    left.reverse();
    while let Some((holder, id)) = left.pop() {
        if world.item(id).is_none_or(|item| item.rent < 0) {
            continue;
        }
        let Some((saved, more)) = item::to_save(world, id) else {
            continue;
        };
        *lost += more;
        let index = items.add(holder, saved)?;
        let at = left.len();
        left.extend(
            world
                .items_in(Place::Inside(id))
                .map(|item| (Holder::In(index), item)),
        );
        left[at..].reverse();
    }
    Ok(items)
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
        log: rank.log as i32,
        kills: player.kills.clone(),
        hit_point_rule: learned.hit_point_rule,
        dropped: account.dropped as u16,
    }
}
