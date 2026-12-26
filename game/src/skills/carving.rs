//! What somebody makes of a corpse: a shifter a sample, a ranger a ration, and whoever can tan something to
//! wear. `do_sample`, `do_ration` and `do_tan` in skills.c. They need something that lies there, so they are
//! not in the table of feats.

use super::table::Skill;
use super::user::Played;
use super::using::{Cost, Draw, Drawn, Mana, Scene, Trial, ask};
use crate::channels::log::all_gods_read;
use crate::class::Class;
use crate::commands::{Call, first_that_counts, halves, whole};
use crate::decay;
use crate::find::{Things, Wanted, item};
use crate::newcomers::{self, CannotMake};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::telling::{Act, Telling, To};
use crate::world::code::ItemKind;
use crate::world::flags::{ItemFlags, WearFlags};
use crate::world::live::{Corpse, Item, ItemId, ItemTraits, Missing, Place};
use crate::world::number::{ItemNumber, MonsterNumber};
use crate::world::template::Effect;

/// What becomes a ration is an apple, as [`Item::SAMPLE`] is.
const RATION: ItemNumber = Item::SAMPLE;
/// `APPLY_SPELL`: what gives a flag to whoever wears it.
const GIVES_A_FLAG: i16 = 29;

const USED_UP: &str = "There seems to be no more good samples on this corpse.\n\r";

/// Somebody types `sample`, and what comes of it happens. A corpse has less of it each time, also if it goes
/// badly.
pub(super) fn sample(stage: &mut impl Played, call: Call) {
    const TRIAL: Trial = Trial {
        // It is drawn below: more counts than how well they know it.
        draw: Draw::Nothing,
        well: Cost {
            mana: Mana::All,
            rounds: 3,
        },
        badly: Cost {
            mana: Mana::Half,
            rounds: 2,
        },
    };
    let Some(able) = ask(stage, call) else {
        return;
    };
    let me = stage.player();
    let (name, _) = first_that_counts(able.argument());
    let Some(corpse) = item(stage, me, Wanted::read(&name), Things::OnTheFloor) else {
        return stage.tell(me, "You do not see a corpse by that name here.\n\r");
    };
    let world = stage.world();
    let Some(is) = world.item(corpse) else {
        return;
    };
    if is.is_carcass() {
        return stage.tell(me, "This carcass is much too tough to sample.\n\r");
    }
    let kind = match is.corpse() {
        None => return stage.tell(me, "You can only get samples from corpses.\n\r"),
        Some(Corpse::OfNobody) => return stage.tell(me, USED_UP),
        Some(Corpse::OfPlayer(_)) => MonsterNumber(0),
        Some(Corpse::OfMonster(kind)) => kind,
    };
    let level = world.classes_of(me).unwrap_or_default().levels;
    let most = match level.of(Class::Shifter) {
        ..40 => 2,
        40..50 => 3,
        _ => 4,
    };
    if is.values[2] > most {
        stage.tell(me, USED_UP);
        return stage.world_mut().holds_back(me, ROUND);
    }
    let whose = is.remains.as_ref();
    let name = whose.and_then(|of| of.name.as_ref());
    let name = [
        &b"sample "[..],
        name.map_or(&b""[..], |name| name.as_bytes()),
    ]
    .concat();
    let level = whose.map_or(0, |of| of.level);
    let called = [b"a sample of ", is.short_description.as_bytes()].concat();
    if let Some(corpse) = stage.world_mut().item_mut(corpse) {
        corpse.values[2] += 1;
    }

    let drawn = able.draw_first(stage, &TRIAL, |stage| {
        let chance = chance_to_sample(stage.known(Skill::Sample).0, cleverness(stage));
        Some(match stage.random().number(1, 101) <= chance {
            true => Drawn::Well,
            false => Drawn::Badly,
        })
    });
    if drawn != Some(Drawn::Well) {
        let own = "You fail at your attempt to make a sample from this corpse.\n\r";
        stage.tell(me, own);
        let act = Act::new("$n fails at his attempt to make a sample.", me);
        return stage.act(&act, To::Room);
    }
    let own = "You examine the corpse for a minute, then thrust your hand into the corpse\n\r";
    stage.tell(me, own);
    stage.tell(me, "and cut out a clean wafer.\n\r");
    let act = Act::new("$n deftly cuts out a sample from the corpse.", me);
    stage.act(&act, To::Room);
    let made = make(stage, Item::SAMPLE, Place::Carried(me), |sample, _| {
        sample.name = name.into();
        sample.short_description = called.into();
        sample.description = "A small wafer of a dried hide lies here.".into();
        sample.kind = ItemKind::Other.into();
        of_flesh(sample);
        sample.values[2] = kind.0;
        sample.values[3] = Item::OF_A_CORPSE;
        sample.weight = 1.into();
        sample.rent = 0.into();
        sample.level = level.into();
    });
    if made.is_none() {
        stage.tell(me, "Sorry, I cannot seem to make a sample.\n\r");
        all_gods_read(stage, "Sample: Couldn't find object 544.");
    }
}

fn cleverness(stage: &impl Played) -> u8 {
    let abilities = stage.world().abilities_of(stage.player());
    abilities.map_or(0, |has| has.intelligence())
}

/// In percent. Nobody is better at it than they have learned to be, and only the cleverest are as good.
fn chance_to_sample(learned: u8, intelligence: u8) -> i32 {
    /// `int_app` in constants.c, for each intelligence from 0 to 25.
    const LEARNS: [u8; 26] = [
        0, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 16, 20, 20, 25, 25, 32, 32, 49, 52, 55, 60, 65, 70,
        75, 80,
    ];
    let clever = LEARNS[usize::from(intelligence.min(25))];
    let learned = i32::from(learned);
    learned.min(learned / 2 + i32::from(clever) / 2)
}

/// Somebody types `ration`. The corpse weighs less then, and the ration lies beside it.
pub(super) fn ration(stage: &mut impl Played, call: Call) {
    /// Each takes so much of a corpse, and of less than that nobody makes one.
    const TAKES: i32 = 50;
    const LEAST: i32 = 70;
    const TRIAL: Trial = Trial {
        draw: Draw::Known,
        well: Cost {
            mana: Mana::All,
            rounds: 1,
        },
        badly: Cost {
            mana: Mana::Half,
            rounds: 1,
        },
    };
    let Some(able) = ask(stage, call) else {
        return;
    };
    let me = stage.player();
    let (name, _) = halves(able.argument());
    let Some(corpse) = item(stage, me, Wanted::read(name), Things::OnTheFloor) else {
        return stage.tell(me, "That's not here.\n\r");
    };
    let Some(is) = stage
        .world()
        .item(corpse)
        .filter(|is| is.corpse().is_some())
    else {
        return stage.tell(me, "You can't carve that!\n\r");
    };
    let weight = is.weight();
    if weight < LEAST {
        return stage.tell(me, "There is no good meat left on it.\n\r");
    }
    let of = whom(is).to_vec();
    if able.draw(stage, &TRIAL) == Drawn::Badly {
        let own = "You can't seem to locate the choicest parts of the corpse.\n\r";
        return stage.tell(me, own);
    }
    let act = Act::new("$n carves up $p and creates a healthy ration.", me);
    stage.act(&act.with(corpse), To::Room);
    stage.tell(me, "You carve up a fat ration.\n\r");
    let Some(floor) = stage.world().room_of(me).map(Place::Room) else {
        return;
    };
    let called = |before: &str, behind: &str| [before.as_bytes(), &of, behind.as_bytes()].concat();
    let made = make(stage, RATION, floor, |ration, random| {
        ration.name = "ration slice filet".into();
        ration.short_description = called("a Ration of ", "").into();
        ration.action_description = called("a Ration of ", "").into();
        ration.description = called("A Ration of ", " is lying on the ground.").into();
        ration.level = 1;
        ration.kind = ItemKind::Food.into();
        of_flesh(ration);
        ration.values = [0; 4];
        match random.number(1, 12) {
            // It is bad.
            6 => ration.values[3] = 1,
            // Nobody can wear it, so nothing comes of this.
            7 => {
                ration.effects[0] = Effect {
                    on: GIVES_A_FLAG,
                    by: 103,
                };
            }
            _ => {}
        }
    });
    if made.is_none() {
        return stage.tell(me, "Sorry, I can't create a ration\n\r");
    }
    if let Some(corpse) = stage.world_mut().item_mut(corpse) {
        corpse.weight = (weight - TAKES).into();
    }
}

/// What can be tanned, in the order of the kinds from [`FIRST`] on.
const TANNED: [&str; 8] = [
    "leggings",
    "sleeves",
    "helm",
    "gauntlets",
    "boots",
    "hauberk",
    "shield",
    "whip",
];
const FIRST: ItemNumber = ItemNumber(6641);

/// What a hide can give to whoever wears it, and how much at most. The better ones come last.
const GIFTS: [(i16, UpTo); 12] = [
    // Hit and damage.
    (40, UpTo::Three),
    // Hit points.
    (13, UpTo::Level),
    // Tracking.
    (39, UpTo::Level),
    // Charisma.
    (50, UpTo::Three),
    // Dexterity.
    (2, UpTo::Three),
    // Strength.
    (1, UpTo::Three),
    // Constitution.
    (5, UpTo::Three),
    // Sneaking.
    (34, UpTo::HalfTheLevel),
    // All saving throws, where less is better.
    (25, UpTo::OneLess),
    // The hit roll.
    (18, UpTo::Three),
    // The damage roll.
    (19, UpTo::Three),
    // Hiding.
    (35, UpTo::HalfTheLevel),
];

#[derive(Clone, Copy, Debug)]
enum UpTo {
    Three,
    /// Of the thing: a third of that of whoever tans it.
    Level,
    HalfTheLevel,
    /// Always one less.
    OneLess,
}

/// Somebody types `tan`. The first corpse is gone then, also if it goes badly, and what was in it lies there.
pub(super) fn tan(stage: &mut impl Played, call: Call) {
    const TRIAL: Trial = Trial {
        draw: Draw::Known,
        well: Cost {
            mana: Mana::All,
            rounds: 4,
        },
        badly: Cost {
            mana: Mana::Half,
            rounds: 4,
        },
    };
    let Some(able) = ask(stage, call) else {
        return;
    };
    let me = stage.player();
    let typed = whole(able.argument());
    let Some(which) = { TANNED.iter() }.position(|name| name.as_bytes() == typed) else {
        stage.tell(me, "The following are your choices:\n\r");
        let all = "leggings, sleeves, helm, gauntlets, boots, hauberk, shield, or whip\n\r";
        return stage.tell(me, all);
    };
    let corpse = [Things::OnTheFloor, Things::Carried]
        .into_iter()
        .find_map(|among| item(stage, me, Wanted::read(b"corpse"), among));
    let Some(corpse) = corpse else {
        return stage.tell(me, "You need a corpse to tan hides, bub.\n\r");
    };
    let of = stage.world().item(corpse).map(|is| whom(is).to_vec());
    let of = of.unwrap_or_default();
    decay::leaves_what_is_inside(stage.world_mut(), corpse);
    if able.draw(stage, &TRIAL) == Drawn::Badly {
        return stage.tell(me, "You botch the effort miserably.\n\r");
    }
    let mine = i32::from(stage.world().level_of(me));
    let level = (mine / 3).max(1);
    let name = TANNED[which];
    let number = ItemNumber(FIRST.0 + which as i32);
    let made = make(stage, number, Place::Carried(me), |thing, random| {
        thing.rent = (level * 100).into();
        thing.level = (mine / 4).into();
        if name == "whip" {
            // Dice, and how many sides they have.
            thing.values[1] = (mine / random.number(10, 25)).max(3);
            thing.values[2] = (level / 2 - 2).clamp(1, 6);
        } else {
            thing.values[0] = level;
            thing.values[1] = level;
        }
        gives_something(thing, level, random);
        let called = |before: &str, behind: &str| [before, name, behind].concat().into_bytes();
        let is = [&called("a ", " made out of ")[..], &of, b" hide"].concat();
        let lies = [
            &called("A ", " made of ")[..],
            &of,
            b" hide is lying on the ground.",
        ]
        .concat();
        thing.short_description = is.clone().into();
        thing.action_description = is.into();
        thing.description = lies.into();
    });
    let Some(made) = made else {
        return stage.tell(me, "Error occurred in tan.\n");
    };
    let act = |text| Act::new(text, me).with(made).hidden();
    let others = "$n carefully crafts $p out of dead flesh.";
    stage.act(&act(others), To::Room);
    let own = "You ply your trade, and the result is $p.";
    stage.act(&act(own), To::Actor);
}

/// One in five has a property that others of its kind do not have.
fn gives_something(thing: &mut ItemTraits, level: i32, random: &mut dyn Random) {
    let steps = [5, 10, 15, 20, 30, 40];
    let better = steps.iter().filter(|than| level > **than).count() as i32;
    let Some(free) = thing.effects.iter_mut().find(|effect| effect.on == 0) else {
        return;
    };
    if random.number(1, 5) != 1 {
        return;
    }
    // Below the first step there is only one, and nothing to draw.
    let which = match better {
        0 => 1,
        better => random.number(1, 2 * better),
    };
    let (on, up_to) = GIFTS[which as usize - 1];
    let by = match up_to {
        UpTo::Three => random.number(1, 3),
        UpTo::Level => random.number(1, level),
        UpTo::HalfTheLevel => random.number(1, level / 2),
        UpTo::OneLess => -1,
    };
    *free = Effect { on, by: by.into() };
}

/// Whom a corpse is of, by its short name: "a deer" for "the corpse of a deer". One that does not say it goes
/// by its own name: `corpse_name`.
fn whom(corpse: &ItemTraits) -> &[u8] {
    const BEFORE: &[u8] = b"corpse of ";
    let called = corpse.short_description.as_bytes();
    let place = { called.windows(BEFORE.len()) }.position(|part| part == BEFORE);
    place.map_or(called, |place| &called[place + BEFORE.len()..])
}

/// Of a wafer and of a ration alike.
fn of_flesh(thing: &mut ItemTraits) {
    thing.wear = WearFlags::TAKE;
    thing.flags = ItemFlags::ORGANIC.with(ItemFlags::MAGIC);
    thing.cost = 100;
    thing.effects = Default::default();
}

/// A new thing as its file has it, and then what this makes of it. None if it can't be, and the log says why.
fn make(
    stage: &mut impl Played,
    number: ItemNumber,
    place: Place,
    becomes: impl FnOnce(&mut ItemTraits, &mut dyn Random),
) -> Option<ItemId> {
    let mut parts = stage.parts();
    match newcomers::exact_item(number, place, &mut parts) {
        Ok(new) => {
            if let Some(item) = parts.world.item_mut(new) {
                becomes(item, parts.random);
            }
            Some(new)
        }
        Err(why) => {
            if why == CannotMake::Missing(Missing::Unknown) {
                let text = format!("Object (V) {} does not exist in database.", number.0);
                all_gods_read(stage, &text);
            }
            None
        }
    }
}
