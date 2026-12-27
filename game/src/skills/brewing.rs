//! What a druid makes of a reagent: `do_brew` in skills.c. Each brew is an entry in [`BREWS`].

use super::table::Skill;
use super::user::Played;
use super::using::{Able, Scene};
use crate::channels::log::all_gods_read;
use crate::class::Class;
use crate::commands::{begins, whole};
use crate::fight::Means;
use crate::newcomers::{self, Finish};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::spells::working::is_god;
use crate::telling::{Act, Telling, To};
use crate::world::live::{ItemId, Place};
use crate::world::number::ItemNumber;

/// Every brew is one of these, with another name and other spells: `BREW_INDEX`.
const BOTTLE: ItemNumber = ItemNumber(6649);

/// What somebody can brew.
struct Brew {
    name: &'static str,
    /// It is used up, also if it goes badly.
    reagent: ItemNumber,
    /// From this level of a druid on.
    level: u8,
    /// What `brew help` says of it.
    listed: &'static str,
    /// The words that mean the bottle.
    words: &'static str,
    called: &'static str,
    /// What somebody reads who sees it lie there.
    lies: &'static str,
    /// The spells of whoever drinks it, by the level of the druid from which on it has them.
    holds: &'static [(u8, &'static [Skill])],
}

const BREWS: [Brew; 28] = [
    Brew {
        name: "healing",
        reagent: ItemNumber(8718),
        level: 1,
        listed: "Druidic potion of healing",
        words: "potion vial blue",
        called: "a blue vial",
        lies: "A small beautiful blue vial has been carelessly left here",
        holds: &[(0, &[Skill::Heal])],
    },
    Brew {
        name: "mana",
        reagent: ItemNumber(8719),
        level: 10,
        listed: "Druidic potion of mana",
        words: "potion vial white",
        called: "a white vial",
        lies: "A small beautiful white vial has been carelessly left here",
        holds: &[(0, &[Skill::Mana, Skill::Mana, Skill::Mana])],
    },
    Brew {
        name: "sanctuary",
        reagent: ItemNumber(8729),
        level: 12,
        listed: "A druidic sanctuary",
        words: "potion vial purple",
        called: "a purple vial",
        lies: "A small beautiful purple vial has been carelessly left here",
        holds: &[(0, &[Skill::Sanctuary])],
    },
    Brew {
        name: "fireshield",
        reagent: ItemNumber(8731),
        level: 20,
        listed: "A druidic fire shield",
        words: "potion vial orange",
        called: "an orange vial",
        lies: "A small beautiful orange vial has been carelessly left here",
        holds: &[(0, &[Skill::FireShield])],
    },
    Brew {
        name: "coldshield",
        reagent: ItemNumber(8735),
        level: 30,
        listed: "A druidic cold shield",
        words: "potion vial blue white",
        called: "a white and blue vial",
        lies: "A small beautiful vial in white and blue with a frost rim on the edge is lying here",
        holds: &[(0, &[Skill::ColdShield])],
    },
    Brew {
        name: "elecshield",
        reagent: ItemNumber(8738),
        level: 40,
        listed: "A druidic electric shield",
        words: "potion vial sparkling",
        called: "a sparkling vial",
        lies: "A small beautiful sparkling blue vial has been carelessly left here",
        holds: &[(0, &[Skill::ElectricShield])],
    },
    Brew {
        name: "energyshield",
        reagent: ItemNumber(8720),
        level: 45,
        listed: "A druidic energy shield",
        words: "potion vial yellow",
        called: "a yellow vial",
        lies: "A small beautiful yellow vial has been carelessly left here",
        holds: &[(0, &[Skill::EnergyShield])],
    },
    Brew {
        name: "poisonshield",
        reagent: ItemNumber(8725),
        level: 50,
        listed: "A druidic poison shield",
        words: "potion vial black",
        called: "a black vial",
        lies: "A small dark vial is lying here casting a very long dark shadow",
        holds: &[(0, &[Skill::PoisonShield])],
    },
    Brew {
        name: "manashield",
        reagent: ItemNumber(8726),
        level: 60,
        listed: "A druidic mana shield",
        words: "potion vial clear",
        called: "a clear vial",
        lies: "A small beautiful clear vial has been carelessly left here",
        holds: &[(0, &[Skill::ManaShield])],
    },
    Brew {
        name: "moveshield",
        reagent: ItemNumber(8727),
        level: 70,
        listed: "A druidic move shield",
        words: "potion vial green",
        called: "a green vial",
        lies: "A small beautiful green vial is lying here, rumbling like it is going to explode!",
        holds: &[(0, &[Skill::MoveShield])],
    },
    Brew {
        name: "vampshield",
        reagent: ItemNumber(8716),
        level: 80,
        listed: "A druidic vampyric shield",
        words: "potion vial blood black",
        called: "a bloody vial",
        lies: "A small black vial is lying here, there appears to be bloodstains on it",
        holds: &[(0, &[Skill::VampireShield])],
    },
    Brew {
        name: "sight",
        reagent: ItemNumber(8717),
        level: 1,
        listed: "The sight of druids",
        words: "potion vial bright",
        called: "a bright vial",
        lies: "A small bright vial is lying here, shining extremely brightly",
        holds: &[
            (0, &[Skill::DetectInvisibility]),
            (21, &[Skill::DetectInvisibility, Skill::TrueSight]),
            (
                41,
                &[
                    Skill::CureBlind,
                    Skill::DetectInvisibility,
                    Skill::TrueSight,
                ],
            ),
        ],
    },
    Brew {
        name: "bless",
        reagent: ItemNumber(8724),
        level: 1,
        listed: "A druids blessings",
        words: "potion vial bless",
        called: "a clear white vial",
        lies: "A small clear white vial has been carelessly left here",
        holds: &[(0, &[Skill::Blessing])],
    },
    Brew {
        name: "protection",
        reagent: ItemNumber(8721),
        level: 1,
        listed: "Protection of druids",
        words: "potion vial brown",
        called: "a solid brown vial",
        lies: "A large solid brown vial is standing here",
        holds: &[
            (0, &[Skill::Armor, Skill::Shield]),
            (21, &[Skill::Armor, Skill::Shield, Skill::StoneSkin]),
        ],
    },
    Brew {
        name: "invisibility",
        reagent: ItemNumber(8733),
        level: 1,
        listed: "A druids invisibility",
        words: "potion vial empty",
        called: "an empty vial",
        lies: "A small seemingly empty vial has been carelessly left here",
        holds: &[
            (0, &[Skill::Invisibility]),
            (21, &[Skill::Invisibility, Skill::Camouflage]),
        ],
    },
    Brew {
        name: "hero",
        reagent: ItemNumber(8732),
        level: 20,
        listed: "Heroes feast on a bottle",
        words: "potion vial green",
        called: "a dark green vial",
        lies: "A small dark green vial has been carelessly left here",
        holds: &[(0, &[Skill::HeroesFeast])],
    },
    Brew {
        name: "fly",
        reagent: ItemNumber(8722),
        level: 1,
        listed: "Druidic potion of fly",
        words: "potion vial grey",
        called: "a grey vial",
        lies: "A small grey vial has been carelessly left here",
        holds: &[(0, &[Skill::Fly])],
    },
    Brew {
        name: "waterbreath",
        reagent: ItemNumber(8737),
        level: 1,
        listed: "Druidic potion of waterbreath",
        words: "potion vial ocean",
        called: "an ocean colored vial",
        lies: "A small vial in the color of the ocean is lying here. Waves are splashing around inside.",
        holds: &[(0, &[Skill::WaterBreath])],
    },
    Brew {
        name: "gprotect",
        reagent: ItemNumber(8723),
        level: 20,
        listed: "Group protection of druids",
        words: "potion vial black",
        called: "a solid black vial",
        lies: "A large solid black vial is standing here",
        holds: &[(0, &[Skill::GroupArmor])],
    },
    Brew {
        name: "gsight",
        reagent: ItemNumber(8730),
        level: 20,
        listed: "Group sight of druids",
        words: "potion vial bright",
        called: "a bright vial",
        lies: "A small bright vial is lying here. It is shining extremely brightly",
        // In do_brew, case 20 writes slot one twice. This is the spell left in it.
        holds: &[(0, &[Skill::GroupDetectInvisible])],
    },
    Brew {
        name: "gfly",
        reagent: ItemNumber(8728),
        level: 20,
        listed: "Druidic potion of group fly",
        words: "potion vial grey",
        called: "a grey vial",
        lies: "A small grey vial has been carelessly left here",
        holds: &[(0, &[Skill::GroupFly])],
    },
    Brew {
        name: "ginvisibility",
        reagent: ItemNumber(8736),
        level: 20,
        listed: "A druids group invisibility",
        words: "potion vial empty",
        called: "an empty vial",
        lies: "A small seemingly empty vial has been carelessly left here",
        holds: &[(0, &[Skill::GroupInvisible])],
    },
    Brew {
        name: "gwaterbreath",
        reagent: ItemNumber(8737),
        level: 20,
        listed: "Druidic potion of group waterbreath",
        words: "potion vial ocean",
        called: "an ocean colored vial",
        lies: "A small vial in the color of the ocean is lying here. Waves are splashing around inside.",
        holds: &[(0, &[Skill::GroupWaterBreath])],
    },
    Brew {
        name: "firebreath",
        reagent: ItemNumber(8739),
        level: 120,
        listed: "A druidic potion of dragonsbreath",
        words: "potion vial fire",
        called: "a burning vial",
        lies: "A small vial is lying here, it seems to be burning inside",
        // The original table stores Fury at the fire breath number.
        holds: &[(0, &[Skill::Fury])],
    },
    Brew {
        name: "frostbreath",
        reagent: ItemNumber(8740),
        level: 95,
        listed: "A druidic potion of dragonsbreath",
        words: "potion vial frostbreath",
        called: "an icy vial",
        lies: "A small icy vial is lying here, it seems to be made completely from ice",
        holds: &[(0, &[Skill::FrostBreath])],
    },
    Brew {
        name: "acidbreath",
        reagent: ItemNumber(8741),
        level: 115,
        listed: "A druidic potion of dragonsbreath",
        words: "potion vial green acidbreath",
        called: "a sizzling vial",
        lies: "A small green vial is lying here, it seems to be sizzling inside",
        holds: &[(0, &[Skill::AcidBreath])],
    },
    Brew {
        name: "poisongasbreath",
        reagent: ItemNumber(8742),
        level: 85,
        listed: "A druidic potion of dragonsbreath",
        words: "potion vial poisongasbreath darkgreen",
        called: "a darkgreen vial",
        lies: "A small darkgreen vial is lying here, it seems to contain some sort of gas",
        holds: &[(0, &[Skill::PoisonGasBreath])],
    },
    Brew {
        name: "lightningbreath",
        reagent: ItemNumber(8743),
        level: 105,
        listed: "A druidic potion of dragonsbreath",
        words: "potion vial lightningbreath electric",
        called: "a blue vial",
        lies: "A small blue vial is lying here, it seems to be shooting small lightning bolts if you get too close",
        holds: &[(0, &[Skill::LightningBreath])],
    },
];

impl Brew {
    /// The best that a druid of this level can make.
    fn spells(&self, level: u8) -> &'static [Skill] {
        let reached = self.holds.iter().rev().find(|(from, _)| *from <= level);
        reached.map_or(&[], |(_, spells)| spells)
    }
}

/// Somebody types `brew`. There is a potion in the end also if it goes badly: they only pay half as much again
/// for it, and may lie stunned.
pub(super) fn brew(stage: &mut impl Played, able: Able<'_>) {
    const WAIT: u32 = 2 * ROUND;
    let me = stage.player();
    let typed = whole(able.argument());
    if begins(typed, "help") {
        stage.tell(
            me,
            "The following brews are available at listed levels:\n\r",
        );
        for brew in &BREWS {
            let line = format!("{:2} {:>8}  {}\r\n", brew.level, brew.name, brew.listed);
            stage.tell(me, &*line);
        }
        return;
    }
    let Some(brew) = BREWS.iter().find(|brew| begins(typed, brew.name)) else {
        stage.tell(me, "Have you been drinking your messed up brews again?\n\r");
        return stage.tell(me, "Try typing \"brew help\" to get a listing.\n\r");
    };
    let world = stage.world();
    let level = world.classes_of(me).unwrap_or_default().levels;
    let level = level.of(Class::Druid);
    if level < brew.level {
        return stage.tell(me, "You can't make that potion yet.\n\r");
    }
    let is_it =
        |thing: &ItemId| { world.item(*thing) }.is_some_and(|is| is.number() == brew.reagent);
    let found = world
        .item_kinds()
        .find(brew.reagent)
        .and_then(|_| world.items_in(Place::Carried(me)).find(is_it));
    let Some(reagent) = found else {
        return stage.tell(me, "You lack the proper reagent to brew.\n\r");
    };
    stage.world_mut().remove_item(reagent);

    let god = is_god(stage, me);
    able.pay_for_brew(stage, god, WAIT, |stage| {
        stage.tell(me, "Oops... you really messed it up this time.\n\r");
        if stage.random().number(1, 10) == 1 {
            blows_up(stage);
        }
    });
    let Ok(made) = newcomers::item_or_log(stage, BOTTLE, Place::Carried(me), Finish::Exact) else {
        let text =
            "This skill is experiencing technical difficulty, contact a member of the staff.\n\r";
        stage.tell(me, text);
        return all_gods_read(stage, "screwup in brew, potion #6649");
    };
    if let Some(bottle) = stage.world_mut().item_mut(made) {
        bottle.level = 1;
        bottle.name = brew.words.into();
        bottle.short_description = [brew.called, " marked by druids"]
            .concat()
            .into_bytes()
            .into();
        bottle.description = Some(brew.lies.into());
        bottle.values[0] = i32::from(level) * 4;
        for (value, spell) in bottle.values[1..].iter_mut().zip(brew.spells(level)) {
            *value = spell.number().into();
        }
    }
    let others = Act::new("$n mixes some reagents together and brews $p!", me);
    stage.act(&others.with(made).hidden(), To::Room);
    let own = Act::new("You mix some reagents together and brew $p!\n\r", me);
    stage.act(&own.with(made), To::Actor);
    stage.waits(WAIT);
}

/// It stuns whoever brews, and never hurts them: nobody can strike themselves.
fn blows_up(stage: &mut impl Played) {
    let me = stage.player();
    stage.tell(me, "In fact, it blows up right in your face!\n\r");
    let act = Act::new("$n brews a volatile potion which blows up!", me);
    stage.act(&act.hidden(), To::Room);
    let level = stage.world().level_of(me);
    let points = stage.random().dice(level.into(), 5);
    let _ = stage.hurt(me, me, points, Means::Skill(Skill::Brew));
    stage.world_mut().stun(me);
}
