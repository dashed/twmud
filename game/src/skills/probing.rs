//! What two psionicists find out about a monster together: `do_probe` in skills.c. Whoever begins it waits where
//! they are until somebody else does the same, which is for the world: `world::live::rites`.

use super::contest::{Ability, Contest};
use super::table::Skill;
use super::user::Played;
use super::using::{Able, Cost, Draw, Drawn, Mana, Trial};
use crate::commands::{first_that_counts, whole};
use crate::fight::{name_of, runs_when_hurt};
use crate::find::{self, People, Wanted};
use crate::looking;
use crate::pulse::ROUND;
use crate::recovery;
use crate::telling::{Line, Pages, Stage, Telling};
use crate::world::flags::{Immunities, Worded};
use crate::world::live::money::Purse;
use crate::world::live::{CharacterId, Place};

/// No more than so many have waited for this in one room.
const MOST: usize = 10;

/// A completed probe costs this after the reading, in addition to the price
/// of the reading itself. Starting to wait costs nothing.
const WELL: Cost = Cost {
    mana: Mana::All,
    rounds: 2,
};

/// How likely it is. Whoever helps somebody else has nobody against them.
const CONTEST: Contest = Contest {
    between_equals: 100,
    counts: &[Ability::Intelligence, Ability::Wisdom],
    armor: false,
    against: Immunities(0),
};

/// Somebody types `probe`. If others wait for that here, it is for whom the first of them has chosen, wherever
/// that is now.
pub(super) fn probe(stage: &mut (impl Played + Pages), able: Able<'_>) {
    const TRIAL: Trial = Trial {
        // It is drawn below: more counts than how well they know it.
        draw: Draw::Nothing,
        well: WELL,
        badly: Cost {
            mana: Mana::Half,
            rounds: 0,
        },
    };
    let me = stage.player();
    let world = stage.world();
    if world.in_probe(me) {
        return tell(stage, me, "You're currently using probe right now.\n\r");
    }
    let Some(room) = world.room_of(me) else {
        return;
    };
    let waits = |who: CharacterId| Some((who, world.probes(who)?));
    let others: Vec<_> = world.people(room).filter_map(waits).take(MOST).collect();
    let whom = match others.first() {
        Some((_, whom)) => *whom,
        None => match chosen(stage, me, able.argument()) {
            Some(whom) => whom,
            None => return,
        },
    };
    let _ = able.draw_first(stage, &TRIAL, |stage| {
        let world = stage.world();
        let against = if others.is_empty() {
            Some(world.contender(whom)?)
        } else {
            None
        };
        let known = world.chance_of(me, Skill::Probe);
        let chance = CONTEST.chance(known, &world.contender(me)?, against.as_ref());
        if !chance.comes(stage.random()) {
            let name = name_of(stage.world(), whom);
            let text = [
                b"You try to probe ",
                &name[..],
                b", but fail probe their conscience.\n\r",
            ];
            stage.tell(me, Line::Colored(&text.concat()));
            return Some(Drawn::Badly);
        }
        if others.is_empty() {
            stage.world_mut().waits_to_probe(me, whom);
            let name = name_of(stage.world(), whom);
            let text = [b"Waiting for another psi to probe ", &name[..], b".\n\r"];
            stage.tell(me, Line::Colored(&text.concat()));
            return None;
        }
        for (other, _) in others {
            shows(stage, other, whom);
            let world = stage.world_mut();
            world.pay_mana(other, WELL.mana.of(Skill::Probe.terms()));
            world.probes_no_more(other);
            world.holds_back(other, u32::from(WELL.rounds) * ROUND);
        }
        shows(stage, me, whom);
        Some(Drawn::Well)
    });
}

/// The monster in this room whom they mean. If there is none, they read why.
fn chosen(stage: &mut impl Played, me: CharacterId, typed: &[u8]) -> Option<CharacterId> {
    if whole(typed).is_empty() {
        tell(stage, me, "Syntax is: probe <monster name>\n\r");
        return None;
    }
    let (name, _) = first_that_counts(typed);
    let Some(whom) = find::person(stage, me, Wanted::read(&name), People::Here) else {
        let text = [b"You can't find ", &name[..], b" here!\n\r"].concat();
        stage.tell(me, Line::Colored(&text));
        return None;
    };
    let is = stage.world().character(whom)?;
    if is.is_player() {
        tell(stage, me, "You can't use probe on other players!\n\r");
        return None;
    }
    Some(whom)
}

fn tell(stage: &mut impl Stage, who: CharacterId, text: &str) {
    stage.tell(who, Line::Colored(text.as_bytes()));
}

/// More with each step of their level: `probe_info`.
fn shows(stage: &mut (impl Played + Pages), who: CharacterId, whom: CharacterId) {
    stage
        .world_mut()
        .pay_mana(who, Mana::All.of(Skill::Probe.terms()));
    let now = stage.now();
    let world = stage.world();
    let level = world.level_of(who);
    let own = world.character(who).map_or(0, |is| is.life().hit_points());
    let (Some(is), Some(flags), Some(numbers), Some(abilities), Some(body)) = (
        world.character(whom),
        world.flags_of(whom),
        world.numbers_of(whom),
        world.abilities_of(whom),
        recovery::body(stage, whom, now),
    ) else {
        return;
    };
    let has = is.life().hit_points();
    let most = body.most_hit_points();
    let runs = runs_when_hurt(world, whom);
    let experience = is.life().experience();
    let alignment = is.traits().alignment;
    let gold = world.gold_in(Purse::Hand(whom)).unwrap_or(0);

    let head = [b"Probing ", &name_of(world, whom)[..], b":\n\r\n\r"].concat();
    stage.tell(who, Line::Colored(&head));
    let mut say = |text: &str| tell(stage, who, text);
    match level {
        ..20 => {
            if let Some(than) = compared(own, has) {
                say(&format!("HP: $Cw{than}$CN\n\r"));
            }
        }
        20..50 => say(&format!("HP: $Cw{has}$CN\n\r")),
        50.. => say(&format!("HP: $Cw{has} / {most}$CN\n\r")),
    }
    if level >= 30 {
        let how = if runs { "Default" } else { "Won't run!" };
        say(&format!("Wimpy: $CB{how}$CN\n\r"));
        say("\n\r");
        say("Str Dex Int Con Wis Cha\n\r");
        let all = [
            abilities.strength(),
            abilities.dexterity(),
            abilities.intelligence(),
            abilities.constitution(),
            abilities.wisdom(),
            abilities.charisma(),
        ];
        let all = all.map(|points| format!("{points:3}")).join(" ");
        say(&format!("$CR{all}$CN\n\r"));
    }
    if level >= 40 {
        say("\n\r");
        say(&format!("Align: $CW{alignment}$CN\n\r"));
        say(&format!("Gold: $CY{gold}$CN\n\r"));
        say(&format!("Exp: $CM{experience}$CN\n\r"));
    }
    if level >= 50 {
        say("\n\r");
        say("Carrying:\n\r");
        looking::list(stage, who, Place::Carried(whom));
    }
    let mut say = |text: &str| tell(stage, who, text);
    if level >= 75 {
        say("\n\r");
        say("Affects:\n\r----------------\n\r");
        let (affected, more) = (flags.affected, flags.more);
        if affected.0 != 0 {
            say(&affected.names());
        }
        if more.0 != 0 {
            say(&more.names());
        }
        if affected.0 == 0 && more.0 == 0 {
            say("NONE");
        }
        say("\n\r");
    }
    if level >= 100 {
        say("\n\r");
        say("Saving Throws:\n\r");
        let names = [
            "Paralyzation: ",
            "Rod:          ",
            "Petrification:",
            "Breath:       ",
            "Spell:        ",
        ];
        for (name, bonus) in names.iter().zip(numbers.saving_throws) {
            say(&format!(" {name} {bonus:2}\n\r"));
        }
    }
    if level >= 115 {
        say("\n\r");
        let is = flags.immunity;
        for (how, kinds) in [
            ("Immune", is.immune),
            ("Resistant", is.resistant),
            ("Susceptible", is.susceptible),
        ] {
            say(&format!("{how} to:\n\r  $Cw{}$CN\n\r", kinds.names()));
        }
    }
}

/// How many hit points it has, for whoever is no judge of that. As many as they have themselves: nothing.
fn compared(own: i32, its: i32) -> Option<&'static str> {
    let (own, its) = (i64::from(own), i64::from(its));
    Some(match () {
        () if 10 * own < its => "More than you could get in a while...",
        () if 5 * own < its => "A -REAL- lot more than you.",
        () if 2 * own < its => "A lot more than you.",
        () if own < its => "More than you.",
        () if own > 2 * its => "A lot less than you.",
        () if own > its => "Less than you.",
        () => return None,
    })
}
