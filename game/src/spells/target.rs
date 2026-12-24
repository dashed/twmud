//! On whom or what a spell goes: `spell_target` in spell_parser.c. Magic, songs, scrolls and wands
//! have the same rules.

use crate::skills::Targets;
use crate::world::live::{CharacterId, ItemId};

/// What a spell is cast on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
    /// Nobody was looked for: the spell does not need it, or does its own looking.
    Nothing,
    Character(CharacterId),
    Item(ItemId),
    /// A word, whatever it means: only for spells that look for things in all the world.
    Word(&'a [u8]),
}

/// Where somebody looks for a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// Among those in the room.
    Here,
    /// In the room, and then in all the world.
    Anywhere,
    Carried,
    OnTheFloor,
    Worn,
}

/// What counts of a character when somebody wants to cast on them.
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    /// How many fight them.
    pub attackers: i32,
    /// Whether the caster may fight them: `can_pkill`.
    pub is_fair_game: bool,
    /// A god that the caster has no power over.
    pub is_a_greater_god: bool,
    /// Something like a pool of water, that nothing can be done to.
    pub is_liquid: bool,
    /// The caster is charmed by them.
    pub is_the_master: bool,
}

/// What a caster finds around them. Only what they see is found.
pub trait Around {
    /// The first of this name: `get_char_room_vis` and the like.
    fn find(&self, name: &[u8], place: Where) -> Option<Target<'static>>;
    fn myself(&self) -> CharacterId;
    /// Whom they fight.
    fn enemy(&self) -> Option<CharacterId>;
    fn aim(&self, at: CharacterId) -> Aim;
}

/// Why a spell cannot be cast on this, or on nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTarget {
    OnlyOneself,
    NotOneself,
    /// Six fight them already.
    TooManyFight,
    /// No name was given, and the spell is for somebody.
    Who,
    /// The same, for something.
    What,
    /// Nobody and nothing has that name, where the spell looks.
    NotFound(Option<Where>),
    /// Players may not fight all players.
    NotFairGame,
    GreaterGod,
    Liquid,
    Master,
}

impl NoTarget {
    pub fn text(self) -> &'static str {
        match self {
            NoTarget::OnlyOneself => "This may only be done to yourself.\n\r",
            NoTarget::NotOneself => "You can not do this to yourself.\n\r",
            NoTarget::TooManyFight => "Too much fighting, you can't get a clear shot.\n\r",
            NoTarget::Who => "Who should this be done to?\n\r",
            NoTarget::What => "What should this be done to?\n\r",
            NoTarget::NotFound(place) => match place {
                Some(Where::Anywhere) => "Nobody playing by that name.\n\r",
                Some(Where::Here) => "Nobody here by that name.\n\r",
                Some(Where::Carried) => "You are not carrying anything like that.\n\r",
                Some(Where::OnTheFloor) => "Nothing here by that name.\n\r",
                Some(Where::Worn) => "You are not wearing anything like that.\n\r",
                None => "",
            },
            NoTarget::NotFairGame => "You can't cast offensive spells on this person\n\r",
            NoTarget::GreaterGod => "Leave the gods alone!\r\n",
            NoTarget::Liquid => "You can't do anything to that.\n\r",
            NoTarget::Master => "You are afraid that it could harm your master.\n\r",
        }
    }
}

/// Finds what a spell with these `targets` goes on, for somebody who gave this name, or none.
pub fn find<'a>(
    targets: Targets,
    name: Option<&'a [u8]>,
    around: &impl Around,
) -> Result<Target<'a>, NoTarget> {
    if targets.has(Targets::IGNORE) {
        return Ok(Target::Nothing);
    }
    let target = match name {
        Some(name) => named(targets, name, around)?,
        None => unnamed(targets, around)?,
    };
    if let Target::Character(who) = target {
        allow(targets, who, around)?;
    }
    Ok(target)
}

/// The places in which a spell looks, in the order in which it does.
const PLACES: [(Targets, Where); 5] = [
    (Targets::CHAR_ROOM, Where::Here),
    (Targets::CHAR_WORLD, Where::Anywhere),
    (Targets::OBJ_INV, Where::Carried),
    (Targets::OBJ_ROOM, Where::OnTheFloor),
    (Targets::OBJ_EQUIP, Where::Worn),
];

fn named<'a>(
    targets: Targets,
    name: &'a [u8],
    around: &impl Around,
) -> Result<Target<'a>, NoTarget> {
    if targets.has(Targets::SELF_ONLY) {
        let myself = Target::Character(around.myself());
        return match around.find(name, Where::Here) {
            Some(found) if found == myself => Ok(myself),
            _ => Err(NoTarget::OnlyOneself),
        };
    }
    for (flag, place) in PLACES {
        if !targets.has(flag) {
            continue;
        }
        match around.find(name, place) {
            // Whoever is far away can be in as many fights as they like.
            Some(Target::Character(who))
                if place == Where::Here && around.aim(who).attackers >= 6 =>
            {
                return Err(NoTarget::TooManyFight);
            }
            Some(found) => return Ok(found),
            None => (),
        }
    }
    if targets.has(Targets::NAME) {
        return Ok(Target::Word(name));
    }
    // They read of the first that is on this list, which is not where was looked first.
    let told = [
        (Targets::CHAR_WORLD, Where::Anywhere),
        (Targets::CHAR_ROOM, Where::Here),
        (Targets::OBJ_INV, Where::Carried),
        (Targets::OBJ_ROOM, Where::OnTheFloor),
        (Targets::OBJ_EQUIP, Where::Worn),
    ];
    let place = told.into_iter().find(|(flag, _)| targets.has(*flag));
    Err(NoTarget::NotFound(place.map(|(_, place)| place)))
}

fn unnamed(targets: Targets, around: &impl Around) -> Result<Target<'static>, NoTarget> {
    let myself = Target::Character(around.myself());
    if targets.has(Targets::SELF_ONLY) {
        return Ok(myself);
    }
    if targets.has(Targets::FIGHT_VICT)
        && let Some(enemy) = around.enemy()
    {
        return Ok(Target::Character(enemy));
    }
    if targets.has(Targets::DEFAULT_SELF) {
        return Ok(myself);
    }
    // The server compares the whole set of flags with the first that is for items. So a spell for
    // somebody that also has a flag behind that one, such as VIOLENT, asks for something.
    Err(match targets.0 < Targets::OBJ_INV.0 {
        true => NoTarget::Who,
        false => NoTarget::What,
    })
}

/// Whether the spell may be cast on this one.
fn allow(targets: Targets, who: CharacterId, around: &impl Around) -> Result<(), NoTarget> {
    let aim = around.aim(who);
    let violent = targets.has(Targets::VIOLENT);
    let not_oneself = targets.has(Targets::SELF_NONO);
    if violent && not_oneself && !aim.is_fair_game {
        Err(NoTarget::NotFairGame)
    } else if violent && aim.is_a_greater_god {
        Err(NoTarget::GreaterGod)
    } else if aim.is_liquid {
        Err(NoTarget::Liquid)
    } else if not_oneself && who == around.myself() {
        Err(NoTarget::NotOneself)
    } else if violent && aim.is_the_master {
        Err(NoTarget::Master)
    } else {
        Ok(())
    }
}
