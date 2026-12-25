//! What Kani proves for every value: `conformance/prove.sh`.

use super::{CannotAttack, Duellist, Duels, between};

fn any_duels() -> Duels {
    Duels::from_number(kani::any())
}

fn anybody() -> Duellist {
    let guild: i32 = kani::any();
    Duellist {
        level: kani::any(),
        guild: kani::any::<bool>().then_some(guild),
        has_agreed: kani::any(),
        is_killer: kani::any(),
    }
}

/// The condition as the server has it.
#[kani::proof]
fn it_is_the_rule_of_the_server() {
    let (duels, one, other) = (any_duels(), anybody(), anybody());
    let apart = one.level.abs_diff(other.level);
    let no = duels != Duels::Everybody
        && (other.guild.is_none()
            || one.guild.is_none()
            || one.guild == other.guild
            || apart > 10
            || !one.has_agreed
            || !other.has_agreed)
        || duels == Duels::Everybody && apart > 100
        || one.level < 5
        || other.level < 5
        || one.is_killer
        || duels == Duels::Off;
    let answer = between(duels, one, other);
    assert_eq!(answer.is_err(), no);
    kani::cover!(no, "a refusal");
    kani::cover!(!no && duels == Duels::Guilds, "two guilds");
    kani::cover!(!no && duels == Duels::Everybody, "everybody");
}

/// Whoever reads why can believe it, and whoever changes that alone never reads it again.
#[kani::proof]
fn a_refusal_says_what_is_so() {
    let (duels, one, other) = (any_duels(), anybody(), anybody());
    let Err(why) = between(duels, one, other) else {
        return;
    };
    assert!(match why {
        CannotAttack::Gone | CannotAttack::SameTeam => false,
        CannotAttack::Off => duels == Duels::Off,
        CannotAttack::TooYoung => one.level < 5 || other.level < 5,
        CannotAttack::Killer => one.is_killer,
        CannotAttack::TooFarApart => one.level.abs_diff(other.level) > 10,
        CannotAttack::NoGuild => one.guild.is_none() || other.guild.is_none(),
        CannotAttack::SameGuild => one.guild.is_some() && one.guild == other.guild,
        CannotAttack::NotAgreed => !one.has_agreed || !other.has_agreed,
    });
    kani::cover!(why == CannotAttack::NotAgreed, "the last of them");
}

/// Whoever can be attacked may strike back, unless they are a killer.
#[kani::proof]
fn an_attack_can_be_answered() {
    let (duels, one, other) = (any_duels(), anybody(), anybody());
    kani::assume(between(duels, one, other).is_ok());
    assert!(other.is_killer || between(duels, other, one).is_ok());
    kani::cover!(!other.is_killer, "they may");
}
