//! `resurrection`: somebody dead is alive again: `spell_resurrection` in magic.c.
//!
//! A monster comes back weak, and thanks the caster or follows them. A player gets back what their last
//! death took, wherever they are: in the game, at the menu, or away.

use super::company::{comes, empties, follows, new};
use super::makes::FAILS;
use super::working::{Magic, Working, level_of, reads, show};
use crate::channels::log::all_gods_read;
use crate::decay::leaves_what_is_inside;
use crate::following::{by_magic, has_place};
use crate::leaving::{self, Leaver};
use crate::movement::come_into;
use crate::player::{self, away, saving};
use crate::random::Random;
use crate::recovery::body;
use crate::save::{InFile, Writable};
use crate::session::Name;
use crate::skills::Skill;
use crate::telling::{Act, Attention, Telling, To};
use crate::world::flags::{Immunities, RoomFlags};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Corpse, ItemId, World};
use crate::world::number::{MonsterNumber, RoomNumber};
use crate::world::trust;
use rules::life::Living;

/// So much gold the gods want for each level of a monster, and of a player above level 50.
const FOR_A_LEVEL: u32 = 1_000;

/// Nobody has what the gods get.
const GODS: Purse = Purse::Outside(Outside::Spent);

const NO_PLAYER: &str = "That's doesn't appear to be a real pc.\n\r";
const NOT_HAPPY: &str = "The gods are not happy with your sacrifice.\n\r";

pub(super) fn bring_back(stage: &mut impl Magic, working: &Working, corpse: ItemId) {
    let caster = working.caster;
    if !has_place(stage, caster) {
        return;
    }
    match stage.world().item(corpse).and_then(|is| is.corpse()) {
        None => (),
        Some(Corpse::OfMonster(kind)) => a_monster(stage, working, corpse, kind),
        Some(Corpse::OfPlayer(name)) => {
            let name = Name::saved(name.as_bytes().to_vec());
            if let Err(refused) = a_player(stage, caster, corpse, &name) {
                reads(stage, caster, refused);
            }
        }
        Some(Corpse::OfNobody) => reads(stage, caster, NO_PLAYER),
    }
}

/// Who has died, and where that is known now.
enum Soul {
    Plays(CharacterId),
    /// In their save.
    Away(Box<Writable>),
}

/// What the gods ask for.
struct Body {
    level: u8,
    constitution: u8,
}

impl Body {
    /// None if nothing of a death is left to undo. That is also so for somebody in another shape: it knows
    /// of none.
    fn of(world: &World, who: CharacterId) -> Option<Body> {
        let shape = world.character(world.body_of(who))?.is_shape();
        let death = world.player_of(who)?.learned.death.as_ref()?;
        crate::world::live::life::before_death(death)?;
        (!shape).then_some(Body {
            level: level_of(world, who),
            constitution: world.abilities_of(who)?.constitution(),
        })
    }
}

impl Soul {
    /// None if nobody has this name any more, or their save cannot be read.
    fn find(stage: &mut impl Magic, name: &Name) -> Option<Soul> {
        if let Some(who) = stage.world().find_player(name) {
            return Some(Soul::Plays(who));
        }
        let (save, _) = stage.last_save(name)?.out_of(name);
        Some(Soul::Away(Box::new(save)))
    }

    fn body(&self, world: &World) -> Option<Body> {
        match self {
            Soul::Plays(who) => Body::of(world, *who),
            Soul::Away(save) => {
                let (alone, who) = player::as_if_here(save.save());
                Body::of(&alone, who)
            }
        }
    }

    /// They have what their last death took, and it is in their file. False if that cannot be, and then
    /// nothing has changed. Whoever plays has it, and any later save writes it.
    fn returns(self, stage: &mut impl Magic) -> bool {
        match self {
            Soul::Plays(who) => {
                if !stage.world_mut().undo_the_last_death(who) {
                    return false;
                }
                may_be_weaker(stage, level_of(stage.world(), who));
                saving::save(stage, who, false);
                true
            }
            Soul::Away(save) => {
                let Some(Ok(save)) = away::undo_the_last_death(stage.world(), *save) else {
                    return false;
                };
                may_be_weaker(stage, player::level(save.save()));
                match stage.keeps(save) {
                    Ok(_) | Err(InFile::This) => true,
                    Err(InFile::Last | InFile::Unknown) => false,
                }
            }
        }
    }
}

/// One in three from level 50 on once lost constitution by it. That is still drawn, and nobody does.
fn may_be_weaker(stage: &mut impl Magic, level: u8) {
    if level >= 50 {
        stage.random().number(1, 3);
    }
}

/// The error is what the caster reads.
fn a_player(
    stage: &mut impl Magic,
    caster: CharacterId,
    corpse: ItemId,
    name: &Name,
) -> Result<(), &'static str> {
    let Some(soul) = Soul::find(stage, name) else {
        all_gods_read(
            stage,
            &[b"Ressing non existent char: ", name.as_bytes()].concat(),
        );
        return Err(NO_PLAYER);
    };
    let world = stage.world();
    let body = soul.body(world).ok_or("The gods like him dead...\n\r")?;
    let price = match world.rank(caster).trust >= trust::DEMIGOD {
        true => 0,
        false => price(world, caster, body.level)?,
    };
    let hand = Purse::Hand(caster);
    let paid = stage.world_mut().pay(hand, GODS, price);
    paid.map_err(|_| NOT_HAPPY)?;
    if body.constitution <= 3 {
        return Err("The body does not have the strength to be recreated.\n\r");
    }
    let plays = match soul {
        Soul::Plays(who) => Some(who),
        Soul::Away(_) => None,
    };
    if !soul.returns(stage) {
        let back = stage.world_mut().pay(GODS, hand, price);
        debug_assert!(back.is_ok(), "they had it just now");
        return Err("The gods cannot give this soul back now.\n\r");
    }

    for to in [To::Actor, To::Room] {
        for text in [
            "A clear bell rings throughout the heavens",
            "A ghostly spirit smiles, and says 'Thank you'",
        ] {
            stage.act(&Act::new(text, caster).hidden(), to);
        }
    }
    let act = Act::new("$p dissappears in the blink of an eye.", caster).with(corpse);
    let act = act.hidden();
    for _ in 0..2 {
        stage.act(&act, To::Room);
    }
    stage.world_mut().gives_all_strength(caster);
    show(stage, "$n collapses from the effort!", caster, true);
    reads(stage, caster, "You collapse from the effort\n\r");
    leaves_what_is_inside(stage.world_mut(), corpse);

    if let Some(who) = plays.filter(|who| stage.attention(*who) != Attention::Away)
        && let Some(room) = stage.world().room_of(caster)
        && come_into(stage, who, room).is_ok()
    {
        let text = "You feel strangely disembodied as your world spins around you.\n\r";
        reads(stage, who, text);
    }
    Ok(())
}

/// The temples where the gods give back whoever is above level 50, and up to which level each of them:
/// `res_altar_rooms`.
pub const ALTARS: [(RoomNumber, u8); 6] = [
    (RoomNumber(1082), 75),
    (RoomNumber(1083), 100),
    (RoomNumber(1084), 120),
    (RoomNumber(1085), 225),
    (RoomNumber(1086), 49),
    (RoomNumber(1087), 25),
];

/// What the gods want of a mortal for a player of this level. The error is what they say if they do not
/// give them back here.
fn price(world: &World, caster: CharacterId, level: u8) -> Result<u32, &'static str> {
    if level <= 50 {
        return Ok(15_000);
    }
    let room = world.room_of(caster).and_then(|room| world.room(room));
    let temple = room.filter(|room| room.flags.has(RoomFlags::TEMPLE));
    let temple = temple
        .ok_or("The gods have no pity on this corpse.  Your sacrifice was in vain.\n\r")?
        .number();
    let altar = ALTARS.iter().find(|(room, _)| *room == temple);
    match altar.is_some_and(|(_, most)| level <= *most) {
        true => Ok(u32::from(level) * FOR_A_LEVEL),
        false => Err("The gods of this temple are unable to retrieve this bodies soul.\n\r"),
    }
}

fn a_monster(stage: &mut impl Magic, working: &Working, corpse: ItemId, kind: MonsterNumber) {
    let caster = working.caster;
    let Some(who) = new(stage, kind) else {
        return reads(stage, caster, FAILS);
    };
    if stage.world().rank(caster).trust == 0 && !gives_gold(stage, caster, who) {
        reads(stage, caster, NOT_HAPPY);
        let gone = leaving::leaves(stage, Leaver::Monster(who));
        debug_assert!(gone.is_ok(), "nobody has seen it, and it has nothing");
        return;
    }
    comes(stage, caster, who);
    stage.world_mut().comes_to_life(who);
    let act = Act::new("With mystic power, $n resurrects a corpse.", caster);
    stage.act(&act.hidden(), To::Room);
    let act = Act::new("$N slowly rises from the ground.", caster).towards(who);
    stage.act(&act, To::Room);

    let world = stage.world();
    let escape = world.escape(who, caster, Skill::Resurrection, 7, Immunities::CHARM);
    if escape.comes(stage.random()) {
        stage.says(who, "Thank you very much!");
        let most = body(stage, who, stage.now()).map_or(1, |body| body.most_hit_points());
        let points = Living::nearest((most / 2).into(), most);
        stage.world_mut().has_hit_points(who, points);
    } else if let Some(bond) = by_magic(stage.world(), who, caster, Skill::Resurrection, -4) {
        follows(stage, caster, who, bond);
    }
    empties(stage.world_mut(), corpse, who);
    stage.world_mut().remove_item(corpse);
}

/// Whether the caster had the gold that the gods want for this monster. They have it now.
fn gives_gold(stage: &mut impl Magic, caster: CharacterId, who: CharacterId) -> bool {
    let price = u32::from(level_of(stage.world(), who)) * FOR_A_LEVEL;
    let paid = stage.world_mut().pay(Purse::Hand(caster), GODS, price);
    paid.is_ok()
}
