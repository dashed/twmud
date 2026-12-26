//! Several make ready, and one of them leads all who are ready against somebody: `do_group_attack` in
//! skills.c. One command does both, so it is not in the table of feats.

use super::contest::Contest;
use super::feats::cost;
use super::table::Skill;
use super::user::Played;
use super::using::{Able, Draw, Drawn, Mana, Trial};
use crate::commands::whole;
use crate::fight::{Fate, Means, name_of};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::spells::target::{Around, Target, Where};
use crate::telling::{Line, Telling};
use crate::world::flags::Immunities;
use crate::world::live::{CharacterId, World};

const SKILL: Skill = Skill::GroupAttack;

/// The contest decides. Whoever leads pays after the first blow, and waits again after each.
const LEADS: Trial = Trial {
    draw: Draw::Nothing,
    well: cost(Mana::All, 2),
    badly: cost(Mana::Half, 0),
};

/// Whoever knows it well hardly ever fails.
const ODDS: Contest = Contest {
    between_equals: 100,
    counts: &[],
    armor: false,
    against: Immunities(0),
};

/// No more than so many come with whoever leads.
const MOST: usize = 99;

/// Somebody types `gattack`, and what comes of it happens.
pub(super) fn attack(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let ready = who_is_ready(stage.world(), me);
    if !goes_well(stage, me) {
        reads(
            stage,
            me,
            "You try to execute an ambush, but fail utterly.\n\r",
        );
        let _ = able.draw_first(stage, &LEADS, |_| Some(Drawn::Badly));
        return;
    }
    let name = whole(able.argument());
    if name.is_empty() {
        return makes_ready(stage, me);
    }
    let Some(Target::Character(whom)) = stage.find(name, Where::Here) else {
        return stage.tell(me, "Nobody here by that name.\n\r");
    };
    let world = stage.world();
    if world.are_grouped(me, whom) || world.may_attack(me, whom).is_err() {
        return reads(stage, me, "You can't attack that person.\n\r");
    }
    let blow = Blow::of(world, me, whom, &ready);
    let mut is_over = able.before_cost(stage, &LEADS, |stage, _| blow.falls(stage, me));
    for one in ready {
        stage.world_mut().waits_no_longer(one, SKILL);
        if one == me || is_over {
            continue;
        }
        is_over = blow.falls(stage, one);
        let cost = LEADS.well;
        stage.world_mut().pay_mana(one, cost.mana.of(SKILL.terms()));
        stage
            .world_mut()
            .holds_back(me, u32::from(cost.rounds) * ROUND);
    }
}

/// All around who are of the group of somebody and have made ready, that one too. Whoever leads may have made
/// ready as well, and then counts twice, as in the server.
fn who_is_ready(world: &World, me: CharacterId) -> Vec<CharacterId> {
    let is_ready = |one: &CharacterId| world.takes_part(*one, SKILL).is_some();
    let room = world.room_of(me).into_iter();
    room.flat_map(|room| world.people(room))
        .filter(|one| world.are_grouped(me, *one) && is_ready(one))
        .take(MOST)
        .collect()
}

fn goes_well(stage: &mut impl Played, me: CharacterId) -> bool {
    let world = stage.world();
    let one = world.contender(me);
    let chance = one.map(|one| ODDS.chance(world.chance_of(me, SKILL), &one, Some(&one)));
    chance.is_some_and(|chance| chance.comes(stage.random()))
}

/// They wait for others, until they go elsewhere or somebody leads them.
fn makes_ready(stage: &mut impl Played, me: CharacterId) {
    if stage.world().takes_part(me, SKILL).is_some() {
        let text = "You are already preparing to group attack!\n\r";
        return reads(stage, me, text);
    }
    let text = "You are now ready to group attack someone.\n\r";
    reads(stage, me, text);
    stage.world_mut().waits_for_others(me, SKILL, 0);
}

/// What each of them does to the one whom they attack.
struct Blow {
    leader: CharacterId,
    whom: CharacterId,
    /// The level that they have by the average.
    dice: i32,
    /// Three for each of them.
    sides: i32,
}

impl Blow {
    fn of(world: &World, leader: CharacterId, whom: CharacterId, ready: &[CharacterId]) -> Blow {
        let level = |who: &CharacterId| world.character(*who).map_or(0, |is| is.life().level());
        let all = ready.iter().chain([&leader]);
        let count = ready.len() as i32 + 1;
        Blow {
            leader,
            whom,
            dice: all.map(|who| i32::from(level(who))).sum::<i32>() / count,
            sides: 3 * count,
        }
    }

    /// One of them comes out. Whoever leads deals each blow, whoever it is that comes. Whether
    /// whoever is attacked has died of it.
    fn falls(&self, stage: &mut impl Played, by: CharacterId) -> bool {
        let points = stage.random().dice(self.dice, self.sides);
        let world = stage.world();
        let [one, other] = [by, self.whom].map(|who| name_of(world, who));
        let room = world.room_of(self.leader);
        let is_leader = by == self.leader;

        let end: &[u8] = if is_leader { b"!$CN\n\r" } else { b"$CN!\n\r" };
        let own = [b"$CBYou rush out to ambush ", &other[..], end].concat();
        stage.tell(by, Line::Colored(&own));
        let theirs = [b"$CB", &one[..], b" rushes out and attacks you!$CN\n\r"].concat();
        if is_leader {
            stage.tell(self.whom, Line::Colored(&theirs));
        }
        if let Some(room) = room {
            let seen = [b"$CB", &one[..], b" rushes out and ambushes ", &other[..]];
            let seen = [&seen.concat()[..], b"!$CN\n\r"].concat();
            stage.tell_room(room, Line::Colored(&seen), &[by, self.whom]);
        }
        if !is_leader {
            stage.tell(self.whom, Line::Colored(&theirs));
        }

        stage.hurt(self.leader, self.whom, points, Means::Skill(SKILL)) == Fate::Died
    }
}

fn reads(stage: &mut impl Played, me: CharacterId, text: &'static str) {
    stage.tell(me, Line::Colored(text.as_bytes()));
}
