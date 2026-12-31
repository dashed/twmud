//! What a thief takes out of a purse or off somebody, and what they do when they notice it.

use super::Skill;
use super::feats::TWO_ROUNDS_ON_FAILURE;
use super::user::Played;
use super::using::{Able, Drawn, Scene};
use crate::channels::{self, Channel, Listening};
use crate::fight::Blow;
use crate::find::{Things, Wanted, item};
use crate::player::saving::handing_outcome;
use crate::player::saving::handover::Outcome;
use crate::random::Random;
use crate::sight::can_see;
use crate::spells::working::is_god;
use crate::telling::{Act, Attention, Telling, To};
use crate::world::flags::{AffectFlags, ItemFlags, MonsterFlags, PlayerFlags, RoomFlags};
use crate::world::live::{CharacterId, Down, ItemId, Place, Slot};
use rules::position::Position;

/// The first column of dex_app_skill in constants.c.
const POCKET: [i32; 26] = [
    -25, -25, -20, -20, -15, -15, -10, -10, -5, -5, 0, 0, 0, 0, 0, 0, 0, 5, 10, 10, 15, 15, 20, 20,
    25, 25,
];

#[derive(Clone, Copy)]
enum Prize {
    Coins,
    Thing(ItemId, Option<Slot>),
}

/// `do_steal`. They need ten points of movement and keep all of them. Even if there is no such
/// thing, or if it is cursed, the thief has drawn already.
pub(super) fn steal(stage: &mut (impl Played + Listening), mut able: Able<'_>) {
    let me = stage.player();
    let name = able.take_word();
    let Some(other) = able.target(stage, Skill::Steal) else {
        return;
    };
    let world = stage.world();
    let (Some(one), Some(two), Some(hand)) = (
        world.character(me),
        world.character(other),
        world.abilities_of(me),
    ) else {
        return;
    };
    if world.mount(me).is_some() {
        return stage.tell(
            me,
            "You couldn't steal candy from a baby while mounted on this beast.\n\r",
        );
    }
    if one.energy().movement() < 10 {
        return stage.tell(me, "You are too low on movement to try and steal.\n\r");
    }
    if one.life().level() < 5 && two.is_player() {
        stage.tell(
            me,
            "Due to misuse of steal, you can't steal from other players\n\r",
        );
        return stage.tell(me, "unless you are at least 5th level. \n\r");
    }
    let here = world.room_of(me).and_then(|room| world.room(room));
    if here.is_some_and(|room| room.flags.has(RoomFlags::NOSTEAL)) {
        return stage.tell(me, "You are unable to steal in this room.\n\r");
    }
    if two.player().is_some() && stage.attention(other) == Attention::Away {
        return;
    }
    let immortal = is_god(stage, me);
    let known = i64::from(stage.known(Skill::Steal).0);
    let mut difficulty = -POCKET[usize::from(hand.dexterity())];
    if world.is_awake(other) {
        difficulty += 3 * (i32::from(two.life().level().min(175)) - i32::from(one.life().level()));
    }
    let mut score = i64::from(stage.random().number(1, 101) + difficulty);
    if !immortal && is_god(stage, other) {
        score = 101;
    }
    let prize = match name.as_slice() {
        b"gold" | b"coins" => Prize::Coins,
        _ => {
            let find = |among| item(stage, me, Wanted::read(&name), among);
            let held = find(Things::In(Place::Carried(other)));
            let Some(thing) = held.or_else(|| find(Things::WornBy(other))) else {
                return stage.act(
                    &Act::new("$E does not have that item.", me).towards(other),
                    To::Actor,
                );
            };
            let slot = match stage.world().place(thing) {
                Some(Place::Worn(_, slot)) => {
                    let Some(two) = stage.world().character(other) else {
                        return;
                    };
                    let (change, text) =
                        worn(two.life().position().known(), || can_see(stage, other, me));
                    stage.tell(me, text);
                    score += change;
                    Some(slot)
                }
                _ => None,
            };
            if !immortal
                && stage
                    .world()
                    .item(thing)
                    .is_some_and(|thing| thing.flags.has(ItemFlags::NODROP))
            {
                return stage.tell(me, "You can't steal it, it must be CURSED!\n\r");
            }
            score += i64::from(stage.world().weight(thing));
            Prize::Thing(thing, slot)
        }
    };
    let drawn = if !immortal && score > known / 2 {
        Drawn::Badly
    } else {
        Drawn::Well
    };
    match able.draw_first(stage, &TWO_ROUNDS_ON_FAILURE, |_| Some(drawn)) {
        Some(Drawn::Badly) => noticed(stage, me, other, score - known, prize),
        Some(Drawn::Well) => match prize {
            Prize::Coins => coins(stage, me, other),
            Prize::Thing(thing, slot) => take(stage, me, other, thing, slot, immortal),
        },
        None => (),
    }
}

fn worn(position: Option<Position>, seen: impl FnOnce() -> bool) -> (i64, &'static str) {
    match position {
        Some(Position::Stunned) => (-2, "Way to hit them while they are down!\n\r"),
        Some(Position::Sleeping) => (-1, "Better not wake them!\r\n"),
        Some(Position::Resting | Position::Sitting) => (4, "Watch it! They aren't asleep.\r\n"),
        Some(Position::Fighting | Position::Mounted) => {
            (200, "No way can you steal anything now.\r\n")
        }
        Some(Position::Standing) => (
            if seen() { 20 } else { 10 },
            "If they see you, surely you are dead!\r\n",
        ),
        _ => (-50, "Looting the dead, what honor you have!\r\n"),
    }
}

fn coins(stage: &mut impl Played, me: CharacterId, other: CharacterId) {
    let percent = stage.random().number(1, 50);
    let amount = crate::gold::stolen(stage.world(), me, other, percent);
    let paired = stage.is_paired();
    let (paid, outcome) = handing_outcome(stage, |stage, hands| {
        if amount == 0 || hands.pay(stage, (other, me), amount, false).is_err() {
            return false;
        }
        if !paired {
            stage.tell(me, &format!("Bingo! You got {amount} gold coins.\n\r"));
        }
        true
    });
    if !paid || outcome != Outcome::Written {
        return stage.tell(me, "You couldn't get any gold...\n\r");
    }
    if paired {
        stage.tell(me, &format!("Bingo! You got {amount} gold coins.\n\r"));
    }
}

/// A thief needs room to spare, even a god. Only a god can take what is on a head, for example.
fn refused(
    slot: Option<Slot>,
    immortal: bool,
    count: usize,
    most: usize,
    weight: i32,
    extra: i32,
    limit: i32,
) -> Option<&'static str> {
    let room =
        count.saturating_add(1) < most && i64::from(weight) + i64::from(extra) < i64::from(limit);
    if !room {
        return Some("You cannot carry that much.\n\r");
    }
    match slot {
        None
        | Some(
            Slot::Light
            | Slot::RightFinger
            | Slot::LeftFinger
            | Slot::Waist
            | Slot::RightWrist
            | Slot::LeftWrist
            | Slot::FirstNeck
            | Slot::SecondNeck
            | Slot::Arms
            | Slot::Held,
        ) => None,
        _ if immortal => None,
        _ => Some("You can't steal an item from there!\n\r"),
    }
}

fn take(
    stage: &mut impl Played,
    me: CharacterId,
    other: CharacterId,
    thing: ItemId,
    slot: Option<Slot>,
    immortal: bool,
) {
    let world = stage.world();
    if let Some(why) = refused(
        slot,
        immortal,
        world.carried_count(me),
        world.most_things(me).unwrap_or_default(),
        world.carried_weight(me),
        world.weight(thing),
        world.most_weight(me).unwrap_or_default(),
    ) {
        return stage.tell(me, why);
    }
    let paired = stage.is_paired();
    let (taken, outcome) = handing_outcome(stage, |stage, hands| {
        let ok = hands.take_from(stage, thing, me, slot).is_ok();
        if ok && !paired {
            announce_steal(stage, me, other, thing);
        }
        ok
    });
    if !taken || outcome != Outcome::Written {
        return;
    }
    if paired {
        announce_steal(stage, me, other, thing);
    }
}

fn announce_steal(stage: &mut impl Played, me: CharacterId, other: CharacterId, thing: ItemId) {
    let world = stage.world();
    if let (Some(one), Some(two), Some(taken)) = (
        world.character(me),
        world.character(other),
        world.item(thing),
    ) && two.is_player()
    {
        let words: [&[u8]; 7] = [
            b"PLAYER STEAL: ",
            one.name(),
            b" stole ",
            taken.name.as_bytes(),
            b" from ",
            two.name(),
            b".",
        ];
        channels::log::all_gods_read(stage, &words.concat());
    }
    stage.tell(me, "Got it!\n\r");
}

/// `FailSteal`. Whether the victim wakes depends on the full skill. Everybody else sees
/// the attempt even when the victim sleeps through it.
fn noticed(
    stage: &mut (impl Played + Listening),
    me: CharacterId,
    other: CharacterId,
    over: i64,
    prize: Prize,
) {
    stage.act(&Act::new("Oops..", me), To::Actor);
    let Some(two) = stage.world().character(other) else {
        return;
    };
    let position = two.life().position().known();
    let player = two.is_player();
    let monster = two.player().is_none();
    let shouts = two.traits().flags.has(MonsterFlags::NICE_THIEF);
    if player {
        stage.world_mut().choose(me, PlayerFlags::THIEF, true);
    }
    let give_away = |text| Act::new(text, me).towards(other);
    match position {
        Some(Position::Stunned) if over > 40 => {
            // update_pos without a change of hit points.
            stage.world_mut().heal(other, 0, i32::MAX);
            if stage
                .world()
                .character(other)
                .is_some_and(|is| is.life().position().is_above(Position::Stunned))
            {
                stage.act(
                    &give_away("In your clumsiness, you arouse $N!").hidden(),
                    To::Actor,
                );
            }
        }
        Some(Position::Sleeping) if over > 20 => {
            // The old game reads the number of the spell as flags here, even when it was
            // something else that put them to sleep.
            let flags = stage.world().flags_of(other).unwrap_or_default().affected;
            if [
                AffectFlags::INVISIBLE,
                AffectFlags::REGENERATE,
                AffectFlags::SENSE_LIFE,
            ]
            .into_iter()
            .any(|flag| flags.has(flag))
                && let Some(mut effects) = stage.world_mut().effects_mut(other)
            {
                effects.end_all_of(Skill::Sleep.number() as i16);
            }
            stage.world_mut().goes_down(other, Down::Sitting);
            stage.act(
                &give_away("In your clumsiness, you awaken $N!").hidden(),
                To::Actor,
            );
        }
        _ => (),
    }
    let (victim, others) = match prize {
        Prize::Coins => (
            "You discover that $n has $s hands in your wallet.",
            "$n tries to steal gold from $N.",
        ),
        Prize::Thing(..) => (
            "$n tried to steal something from you!",
            "$n tried to steal something from $N!",
        ),
    };
    stage.act(&give_away(others), To::Room);
    if !stage.world().is_awake(other) {
        return;
    }
    stage.act(&give_away(victim), To::Other);
    let world = stage.world();
    if player
        && world.character(me).is_some_and(|is| is.is_shape())
        && let Some(own) = world.character(world.who_is(me))
    {
        let called = own.about().short_description.as_bytes();
        stage.tell(
            other,
            &[b"You recognize that mobile as ", called, b"!\n\r"].concat(),
        );
    }
    if shouts {
        if let Some(one) = stage.world().character(me) {
            let text = [
                one.about().short_description.as_bytes(),
                b" is a bloody thief.",
            ]
            .concat();
            // semguard: -commands-through-interpret -- FailSteal itself makes the victim shout.
            channels::speak(stage, other, Channel::Shout, &text);
        }
        stage.tell(me, "Don't you ever do that again!\n\r");
    } else if monster {
        let _ = stage.strikes(other, me, Blow::Plain);
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// A successful draw can still leave the item with its owner. No wrapped sum or full
    /// hands let it through, and a mortal only takes things from the ten places in skills.c.
    #[kani::proof]
    fn only_what_the_thief_can_take() {
        let n: u8 = kani::any();
        kani::assume(n <= 19);
        let slot = Slot::from_number(usize::from(n));
        let immortal: bool = kani::any();
        let count: usize = kani::any();
        let most: usize = kani::any();
        let weight: i32 = kani::any();
        let extra: i32 = kani::any();
        let limit: i32 = kani::any();
        let full = count >= most.saturating_sub(1);
        let left = i64::from(limit) - i64::from(weight) - i64::from(extra);
        let within_reach = matches!(n,0..=4|10|13..=15|17|19);
        let takes = refused(slot, immortal, count, most, weight, extra, limit).is_none();
        kani::cover!(
            !full && left == 1 && !within_reach && !immortal,
            "a good roll for a place out of reach"
        );
        kani::cover!(takes && !within_reach, "a god takes it");
        kani::cover!(!full && left == 0 && immortal, "no weight to spare");
        kani::cover!(
            count < most && full && left > 0 && within_reach,
            "one place left"
        );
        assert!(takes == (!full && left > 0 && (immortal || within_reach)));
    }
}
