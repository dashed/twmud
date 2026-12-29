//! How long an effect lasts, for every number that it can have, and that two changes give the same
//! flags in either order. `spec/effects.spock` has only a last hour and those before it: these say
//! that it is as many hours as the effect says. What is about any number of effects is not here. Only
//! Kani compiles this: see conformance/prove.sh.

use super::change::{Change, Flags, On};
use super::lasting::{Caster, Effect, Lasts};
use super::numbers::{Numbers, Strength, skill};
use super::{Besides, Effects, LONGEST_ABSENCE};
use crate::abilities::heaviest_weapon;

impl<W: Copy> Effects<W> {
    /// The one or two arrivals in the menu proof, newest first. A fresh
    /// list has no flags held down. Putting these effects on keeps it so.
    pub fn for_menu_proof(spell: Effect<W>, older: Option<Effect<W>>) -> (Self, super::EffectId) {
        let which = super::EffectId(u64::from(older.is_some()));
        let mut list = alloc::vec![(which, spell), (super::EffectId(0), older.unwrap_or(spell))];
        if older.is_none() {
            let _ = list.pop();
        }
        let effects = Self {
            list,
            came: which.0 + 1,
            ..Self::new()
        };
        (effects, which)
    }
}

fn any_change() -> Change {
    Change {
        on: kani::any(),
        by: kani::any(),
        flags: kani::any(),
    }
}

fn any_lasting() -> Lasts {
    match kani::any() {
        0 => Lasts::Hours,
        1 => Lasts::Rounds,
        _ => Lasts::Mana {
            cost: kani::any(),
            form: kani::any(),
        },
    }
}

fn any_effect(lasts: Lasts) -> Effect<u8> {
    Effect {
        of: kani::any(),
        left: kani::any(),
        change: any_change(),
        lasts,
        bonus: kani::any(),
        caster: None,
    }
}

/// Any effect that charms nobody.
fn no_charm(lasts: Lasts) -> Effect<u8> {
    let effect = any_effect(lasts);
    kani::assume(!effect.charms());
    effect
}

fn any_caster() -> Option<Caster> {
    kani::any::<bool>().then(|| Caster {
        mana: kani::any(),
        is_near: kani::any(),
    })
}

/// Whatever a number is about says that number again, and nothing else has it. For a number that is about
/// nothing it is 0.
#[kani::proof]
fn each_number_is_about_one_thing() {
    let number = kani::any();
    let on = On::of(number);
    // What handler.c applies, and the four places for a weapon, food, a book and poison.
    let used = matches!(number, 1..=6 | 9..=14 | 17..=44 | 47..=65 | 67..=78);
    assert_eq!(on.number(), if used { number } else { 0 });
    kani::cover!(matches!(on, On::Skill(_)), "a skill");
    kani::cover!(on == On::Nothing && number != 0, "nothing has this number");

    let named: On = kani::any();
    let code = named.number();
    if code != 0 {
        assert_eq!(On::of(code), named);
    } else {
        assert!(matches!(
            named,
            On::Nothing | On::SavingThrow(5..) | On::Skill(_)
        ));
    }
    kani::cover!(
        matches!(named, On::Skill(_)) && code == 0,
        "no item changes this skill"
    );
}

/// Each hour takes one from those that are left, and the one after the last ends it. So one of 5
/// hours ends when the sixth is over, by induction.
#[kani::proof]
fn it_ends_after_its_hours() {
    let before = no_charm(Lasts::Hours);
    kani::assume(before.left >= 0);
    assert!(before.due().pulses() == -1);
    let mut effect = before;
    let passed = effect.passes(any_caster(), kani::any());
    assert!(passed.paid == 0);
    assert!(passed.ends == (before.left == 0));
    assert!(i32::from(effect.left) == i32::from(before.left) - 1);
    kani::cover!(passed.ends, "the last hour");
    kani::cover!(!passed.ends, "one before it");
}

/// The next decision of stun_event in skills.c, for any duration,
/// bonus, result of the saving throw and presence of the attacker.
fn one_round(too_soon: bool) {
    let before = any_effect(Lasts::Rounds);
    let caster = any_caster();
    let saves: bool = kani::any();
    let goes_on = caster.is_some() && before.left > 0;
    let asks = goes_on && before.bonus < 4;
    assert!(before.due().pulses() == 12);
    assert!(before.asks(caster) == asks.then_some(before.bonus));
    let mut effect = before;
    let passed = effect.passes(caster, saves);
    let ends = passed.ends || (too_soon && before.bonus == 4 && saves);
    kani::cover!(goes_on && before.bonus == 4 && saves, "too soon to recover");
    kani::cover!(goes_on && before.bonus == 3 && saves, "a save succeeds");
    kani::cover!(before.left > 0 && caster.is_none(), "the attacker is gone");
    assert!(passed.paid == 0);
    assert!(ends == (!goes_on || (asks && saves)));
    if !ends {
        assert!(i32::from(effect.left) == i32::from(before.left) - 1);
        assert!(effect.bonus == before.bonus.wrapping_sub(1));
    }
}

#[kani::proof]
fn only_an_open_round_can_be_saved() {
    one_round(false);
}

#[kani::proof]
#[kani::should_panic]
fn letting_a_bonus_of_four_save_is_noticed() {
    one_round(true);
}

/// All that an effect has. The types themselves cannot be compared: nothing but proofs and tests
/// would need it, and the tools for Lean do not know how to compare an Option.
fn all_of(effect: Effect<u8>) -> (i16, i16, Change, Lasts, i32, Option<u8>) {
    let Effect {
        of,
        left,
        change,
        lasts,
        bonus,
        caster,
    } = effect;
    (of, left, change, lasts, bonus, caster)
}

/// Mana keeps an effect up for as long as there is more than it costs, whatever its hours are. Who
/// pays keeps a point.
#[kani::proof]
fn mana_keeps_it_up() {
    let cost: i32 = kani::any();
    kani::assume(cost > 0);
    let before = no_charm(Lasts::Mana {
        cost,
        form: kani::any(),
    });
    kani::assume(before.left >= 0);
    let caster = any_caster();
    let mut effect = before;
    let passed = effect.passes(caster, kani::any());
    let has = caster.is_some_and(|c| c.is_near && i32::from(c.mana) > cost);
    assert!(passed.ends == !has);
    assert!(passed.paid == if has { cost } else { 0 });
    if has {
        assert!(all_of(effect) == all_of(before));
        assert!(i32::from(caster.unwrap().mana) - passed.paid >= 1);
    }
    kani::cover!(has, "paid");
    kani::cover!(caster.is_some_and(|c| !c.is_near), "too far away");
    kani::cover!(caster.is_none(), "nobody pays");
}

/// It can fail: an effect that ended with its last hour, as if that had passed already, would end an
/// hour too early.
#[kani::proof]
#[kani::should_panic]
fn an_hour_too_few_is_noticed() {
    let mut effect = no_charm(Lasts::Hours);
    kani::assume(effect.left > 0);
    let before = effect.left;
    effect.passes(None, false);
    kani::cover!(before == 1, "the last but one");
    assert!((effect.left <= 0) == (before == 0));
}

/// Up to the last second of 24 hours somebody keeps their effects.
#[kani::proof]
#[kani::unwind(3)]
fn a_day_ends_them_all() {
    let mut effects = Effects::default();
    effects.begin(no_charm(Lasts::Hours));
    let away: i64 = kani::any();
    effects.was_away(away);
    let count = effects.list().len();
    assert!(count == usize::from(away < 24 * 60 * 60));
    kani::cover!(away == LONGEST_ABSENCE, "exactly 24 hours");
    kani::cover!(count == 1, "less");
}

/// One entry of a save, including the last hour. The proof about the list handles its order.
fn saved_effect(write: impl FnOnce(&Effect<u8>) -> Option<super::lasting::Kept>) {
    let effect = Effect {
        caster: kani::any(),
        ..any_effect(any_lasting())
    };
    let saved = write(&effect);
    let free = matches!(effect.lasts, Lasts::Mana { cost: 0, .. });
    kani::cover!(
        saved.is_none() && effect.caster.is_some(),
        "a spell with upkeep"
    );
    kani::cover!(
        free && effect.left >= 2 && effect.charms(),
        "a charm without upkeep"
    );
    kani::cover!(
        saved.is_some() && matches!(effect.lasts, Lasts::Hours) && effect.left == 0,
        "the last hour"
    );
    kani::cover!(
        matches!(effect.lasts, Lasts::Rounds)
            && effect.change.by > i64::from(i32::MAX)
            && effect.change.flags < i64::from(i32::MIN),
        "both numbers lose high bits"
    );
    let pays = matches!(effect.lasts, Lasts::Mana { cost, .. } if cost != 0);
    assert!(saved.is_none() == pays);
    if free && effect.left >= 2 {
        let mut next = effect;
        let passed = next.passes(
            Some(Caster {
                mana: 200,
                is_near: true,
            }),
            false,
        );
        assert!(!passed.ends && passed.paid == 0 && next.left == effect.left - 1);
    }
    if let Some(record) = saved {
        // Keep the low 32 bits and extend the sign of the last one.
        let signed = |value: i64| (value << 32) >> 32;
        assert!(record.of == effect.of && record.left == effect.left);
        assert!(record.change.on == effect.change.on);
        assert!(record.change.by == signed(effect.change.by));
        assert!(record.change.flags == signed(effect.change.flags));
    }
}

#[kani::proof]
fn a_save_keeps_signed_words_and_omits_upkeep() {
    saved_effect(Effect::kept);
}

#[kani::proof]
#[kani::should_panic]
fn an_unsigned_word_in_a_save_is_noticed() {
    saved_effect(|effect| {
        let mut record = effect.kept()?;
        record.change.flags = i64::from(effect.change.flags as u32);
        Some(record)
    });
}

/// Any adjacent pair, including two parts of one spell with different casters.
#[kani::proof]
#[kani::unwind(6)]
fn only_the_caster_can_stop_paying() {
    let actor: u8 = kani::any();
    let wanted: Option<i16> = kani::any();
    let any = || Effect {
        caster: kani::any(),
        ..any_effect(any_lasting())
    };
    let (a, b) = (any(), any());
    let mut effects = Effects::new();
    let older = effects.begin(b);
    let newer = effects.begin(a);
    let messages = effects.stops_paying(actor, wanted);

    let changes = |one: Effect<u8>| {
        let form = matches!(
            one.lasts,
            Lasts::Mana {
                form: super::lasting::Form::Body | super::lasting::Form::Hands(_),
                ..
            }
        );
        !form && one.caster == Some(actor) && (wanted.is_none() || wanted == Some(one.of))
    };
    let after = |one: Effect<u8>| {
        if changes(one) {
            Effect {
                caster: None,
                ..one
            }
        } else {
            one
        }
    };
    let list = effects.list();
    assert!(list.len() == 2 && list[0].0 == newer && list[1].0 == older);
    assert!(all_of(list[0].1) == all_of(after(a)));
    assert!(all_of(list[1].1) == all_of(after(b)));

    // A scheduled lookup must still find its own effect, even when
    // both entries have the same spell number.
    let id = super::EffectId(kani::any());
    let expected = if id == newer {
        Some(after(a))
    } else if id == older {
        Some(after(b))
    } else {
        None
    };
    assert!(effects.get(id).copied().map(all_of) == expected.map(all_of));
    let in_a_round = matches!(a.lasts, Lasts::Rounds);
    assert!((list[0].1.due() == super::lasting::Due::InARound) == in_a_round);
    kani::cover!(a.of == b.of && id == older && a.caster != b.caster);
    kani::cover!(id != newer && id != older);

    let first = changes(a) && a.of != 0;
    let second = changes(b) && a.of != b.of;
    assert!(messages.len() == usize::from(first) + usize::from(second));
    if first {
        assert!(messages[0] == a.of);
    }
    if second {
        assert!(messages[usize::from(first)] == b.of);
    }
    assert!(effects.stops_paying(actor, wanted).is_empty());
    kani::cover!(a.of == b.of && changes(b) && a.caster != b.caster && messages.is_empty());
    kani::cover!(first && second);
    kani::cover!(changes(a) && matches!(a.lasts, Lasts::Rounds));
    kani::cover!(a.caster == Some(actor) && a.lasts.is_a_form() && wanted.is_none());
}

/// Stopping payment leaves the original hour in place. At its end, look up
/// the payer on the effect again, as World::effect_of does for that timer.
#[kani::proof]
#[kani::unwind(6)]
fn a_released_spell_lasts_to_its_next_hour() {
    use super::lasting::{Due, Form};
    let cost: i32 = kani::any_where(|cost| *cost > 0);
    let form: Form = kani::any();
    let owner: u8 = kani::any();
    let who: u8 = kani::any();
    let effect = Effect {
        caster: Some(owner),
        left: 0,
        ..no_charm(Lasts::Mana { cost, form })
    };
    let mut effects = Effects::new();
    let id = effects.begin(effect);
    let _ = effects.stops_paying(who, Some(effect.of));
    let now = effects.get(id).unwrap();
    let released = who == owner && form == Form::Unchanged;
    assert!(now.caster == if released { None } else { Some(owner) });
    assert!(now.left == 0 && now.due() == Due::InAnHour);

    let mana: i16 = kani::any();
    let is_near: bool = kani::any();
    let payer = now.caster.map(|_| Caster { mana, is_near });
    let over = effects.passes(id, payer, kani::any()).unwrap();
    let enough = is_near && i32::from(mana) > cost;
    let paid = !released && enough;
    assert!(over.paid == if paid { cost } else { 0 });
    assert!(over.ends != paid && effects.get(id).is_some() == paid);
    if !paid {
        assert!(effects.passes(id, payer, false).is_none());
    }
    kani::cover!(released && enough);
    kani::cover!(who != owner && form == Form::Unchanged && paid);
    kani::cover!(who == owner && paid);
    kani::cover!(!released && is_near && i32::from(mana) == cost);
}

/// Every step of strength has one back, from 1 to 18, through the ten steps of 18, and up to 100.
#[kani::proof]
#[kani::unwind(2)]
fn a_step_of_strength_has_one_back() {
    let tens: i16 = kani::any();
    let own = Strength {
        points: kani::any(),
        percent: tens,
    };
    kani::assume(own.points >= 1 && own.points < 100);
    let is_full = own.points > 18 && own.percent == 100;
    let has_steps = own.points == 18 && own.percent >= 0 && own.percent <= 100;
    kani::assume(own.points < 18 && own.percent == 0 || is_full || has_steps && tens % 10 == 0);
    assert!(own.by(1).by(-1) == own);
    if own.points > 1 {
        assert!(own.by(-1).by(1) == own);
    }
    kani::cover!(own.points == 17, "into 18");
    kani::cover!(own.points == 18 && own.percent == 50, "within 18");
    kani::cover!(own.points == 18 && own.percent == 100, "out of 18");
}

/// A monster whom nothing changes can wield whatever weapon they put on, if it is not too heavy for
/// everybody, and gets no more strength for it than they need.
#[kani::proof]
#[kani::unwind(11)]
fn whoever_is_armed_can_wield_it() {
    let own = Numbers {
        strength: Strength {
            points: kani::any(),
            percent: kani::any(),
        },
        ..Numbers::default()
    };
    let weight: i32 = kani::any();
    let now = own.armed(weight, &[]).strength;
    let less = Strength {
        points: now.points - 1,
        ..now
    };
    assert!(16 <= now.points && now.points <= 26 && now.percent == own.strength.percent);
    assert!(weight > 25 || weight <= heaviest_weapon(now));
    assert!(now.points == 16 || weight > heaviest_weapon(less));
    kani::cover!(now.points == 16 && own.strength.points > 16, "weaker");
    kani::cover!(now.points == 26, "too heavy for everybody");
    kani::cover!(now.points == 18 && weight == 23, "with all percent");
}

/// Any numbers but those of strength, whose steps have proofs of their own.
fn any_numbers() -> Numbers {
    Numbers {
        strength: Strength::default(),
        dexterity: kani::any(),
        intelligence: kani::any(),
        wisdom: kani::any(),
        constitution: kani::any(),
        charisma: kani::any(),
        sex: kani::any(),
        born: kani::any(),
        weight: kani::any(),
        height: kani::any(),
        more_mana: kani::any(),
        more_movement: kani::any(),
        most_hit_points: kani::any(),
        armor: kani::any(),
        hit_bonus: kani::any(),
        damage_bonus: kani::any(),
        saving_throws: kani::any(),
        dice: kani::any(),
        sides: kani::any(),
        guild: kani::any(),
    }
}

/// What is set is what is seen, if nothing else changes it. And one change more, whichever it is, makes no
/// difference to the own numbers that this takes. So it holds for any number of changes.
#[kani::proof]
#[kani::unwind(12)]
fn what_is_set_is_what_is_seen() {
    let (own, was, now) = (any_numbers(), any_numbers(), any_numbers());
    let seen = own.seen_as(own, now, &[]);
    let stays = Numbers {
        guild: own.guild,
        ..now
    };
    assert!(seen == stays);
    let (change, other) = (any_change(), any_change());
    for change in [change, other] {
        kani::assume(!matches!(On::of(change.on), On::Strength));
    }
    let (was_then, now_then) = (was.changed(&[change]), now.changed(&[change]));
    kani::cover!(was_then != was && now_then != now, "it changes both");
    kani::cover!(now_then.sex != now.sex, "it changes their sex");
    let then = own.seen_as(was_then, now_then, &[other, change]);
    assert!(then == own.seen_as(was, now, &[other]));
}

/// How well somebody can do something is what they have learned with all that changes it, in any
/// order, and only then what is less than nothing or more than 255 is cut off. So whoever takes one
/// thing off can do what the others leave them, and without any of them what they have learned.
#[kani::proof]
#[kani::unwind(4)]
fn a_skill_is_the_whole_sum() {
    let (which, learned): (usize, u8) = (kani::any(), kani::any());
    let change = || {
        let change = any_change();
        kani::assume(-1000 <= change.by && change.by <= 1000);
        change
    };
    let (a, b, c) = (change(), change(), change());
    let by = |change: Change| match On::of(change.on) {
        On::Skill(its) if its == which => change.by,
        _ => 0,
    };
    let sum = i64::from(learned) + by(a) + by(b) + by(c);
    let can = skill(which, learned, &[a, b, c]);
    assert!(i64::from(can) == sum.clamp(0, 255));
    assert!(can == skill(which, learned, &[c, a, b]));
    assert!(can == skill(which, learned, &[b, a, c]));
    assert!(skill(which, learned, &[]) == learned);
    kani::cover!(sum < 0, "less than nothing");
    kani::cover!(sum > 255, "more than a percent can be");
    kani::cover!(
        by(a) < -255 && can > 0,
        "one takes all, and another gives more"
    );
}

/// Luck is asked exactly when it matters: when it is not, both answers do the same, and when it is,
/// one of them ends the effect and the other one does not.
#[kani::proof]
fn luck_is_asked_when_it_matters() {
    let before = any_effect(any_lasting());
    let caster = any_caster();
    let (mut lucky, mut unlucky) = (before, before);
    let saved = lucky.passes(caster, true);
    let failed = unlucky.passes(caster, false);
    match before.asks(caster) {
        Some(bonus) => {
            assert!(bonus == before.bonus && saved.ends && !failed.ends);
            assert!(saved.paid == failed.paid);
        }
        None => assert!(all_of(lucky) == all_of(unlucky) && saved == failed),
    }
    kani::cover!(before.asks(caster).is_some(), "asked");
    kani::cover!(before.asks(caster).is_none() && saved.ends, "over anyhow");
}

/// Whoever is of another race has all that it gives, and of the last one only what an effect or an item gives,
/// too. Nothing else changes.
#[kani::proof]
#[kani::unwind(3)]
fn another_race_takes_what_only_the_last_one_gave() {
    let any = || Flags::NONE.with_all(&[any_change(), any_change()]);
    let (had, has, worn) = (any(), any(), [any_change()]);
    let besides = |own| Besides { own, worn: &worn };
    let mut effects = Effects::<u8>::new();
    let spell = any_effect(Lasts::Hours);
    let id = effects.begin(spell);
    effects.set(any());
    effects.clear(any());
    let before = effects.flags(besides(had));
    effects.is_born_with(had, has);
    let after = effects.flags(besides(has));
    let (item, cast) = (worn[0].flags(), spell.change.flags());
    let given = item.with(cast);
    let lost = had.without(has);
    kani::cover!(before != after, "another one");
    kani::cover!(
        before == Flags::NONE && had == has && after != before,
        "restored by birth"
    );
    kani::cover!(
        lost != Flags::NONE && after == lost && item == lost && cast == Flags::NONE,
        "still worn"
    );
    kani::cover!(
        lost != Flags::NONE && after == lost && cast == lost && item == Flags::NONE,
        "still cast"
    );
    assert!(after == before.without(had.without(given)).with(has));
    assert!(effects.list().len() == 1 && effects.list()[0].0 == id);
    assert!(all_of(effects.list()[0].1) == all_of(spell));
}

/// Two changes that follow each other give the same flags the other way round, and what gives a flag
/// twice gives it once. Any order is as many such steps away from any other one, so no order matters.
#[kani::proof]
#[kani::unwind(3)]
fn no_order_matters_for_flags() {
    let (a, b) = (any_change(), any_change());
    let both = Flags::NONE.with_all(&[a, b]);
    assert!(both == Flags::NONE.with_all(&[b, a]));
    assert!(both == both.with(a.flags()));
    kani::cover!(a.flags() != b.flags(), "two flags");
}
