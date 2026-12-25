//! For whatever the numbers are, each is what the lines of englogic.c give, which stand in [`server`] as
//! they do there.

use super::*;

/// The functions `logic_...`, with the numbers that they look up in place of `ch` and `vict`.
mod server {
    use super::super::{Fighter, Stab, Takes};
    use std::cmp::{max, min};

    pub fn damage(vict: Takes) -> i32 {
        if vict.is_immune {
            return 1;
        } else if vict.resists {
            return 2;
        } else if vict.is_susceptible {
            return 4;
        }
        3
    }

    pub fn saves(vict: Takes, mut save: i32) -> i32 {
        if vict.is_immune {
            return 1;
        }
        if vict.is_susceptible {
            return 3;
        }
        save = max(1, save);
        if save >= 20 {
            return 3;
        }
        save = min(19, save);
        if vict.resists {
            return (save / 5) - 1;
        }
        save / 5
    }

    pub fn trip(ch: Fighter, vict: Fighter) -> i32 {
        if ch.attackers > 3 || vict.attackers > 5 || vict.rides {
            return 0;
        }
        let mut val = 50;
        val -= ch.reaction as i32 * 10;
        val += vict.reaction as i32 * 10;
        if vict.level > 12 {
            val += (vict.level as i32 - 10) * 5;
        }
        val = min(75, 100 - val);
        val / 25
    }

    pub fn kick(ch: Fighter, vict: Fighter, armor: i16) -> i32 {
        if ch.attackers > 2 || vict.attackers > 2 || vict.rides {
            return 0;
        }
        let mut val = ((10 - (armor as i32 / 10)) << 1) + 50;
        val = min(75, 100 - val);
        (val / 25) + 1
    }

    pub fn disarm(ch: Fighter, vict: Fighter) -> i32 {
        if ch.attackers > 3 || !vict.is_armed {
            return 0;
        }
        let mut val = 50;
        val -= ch.reaction as i32 * 10;
        val += vict.reaction as i32 * 10;
        if !ch.is_armed {
            val -= 50;
        }
        if vict.level > 20 {
            val += (vict.level as i32 - 18) * 5;
        }
        val = min(75, 100 - val);
        val / 25
    }

    pub fn backstab(ch: Fighter, vict: Fighter, is: Stab) -> i32 {
        if !is.stands {
            return 0;
        }
        let Some(wields) = is.weapon else { return 0 };
        if is.they_are_huge
            || ch.attackers != 0
            || vict.attackers >= 3
            || is.fights
            || vict.rides
            || is.they_are_immune
        {
            return 0;
        }
        if wields != 5 && wields != 6 && wields != 7 && wields != 8 && wields != 9 {
            return 0;
        }
        3
    }

    pub fn lay_on_hands(alignment: i32, level: u8, max_hit_less_hit: i32) -> i32 {
        if alignment < 350 {
            return 0;
        }
        if max_hit_less_hit < level as i32 * 3 {
            return 0;
        }
        3
    }

    pub fn cure(hit: i32, max_hit: i32, dice: i32) -> bool {
        hit < max_hit - dice
    }

    pub fn berserk(mana: i16, movement: i16) -> i32 {
        if mana < 17 || movement < 17 {
            return 0;
        }
        3
    }

    pub fn fear(level: u8, their_level: u8, is_undead: bool, saves: i32) -> i32 {
        if level <= their_level || is_undead {
            return 0;
        }
        saves
    }

    pub fn dispel_magic(level: u8, their_level: u8, has_ward: bool) -> i32 {
        if level >= their_level {
            if has_ward {
                return 4;
            }
        }
        0
    }

    pub fn web(movement: i32, limit: i32, saves: i32) -> i32 {
        if movement > limit / 4 {
            return saves;
        }
        0
    }

    /// `save` before the dexterity counts is what `upper_hand` gives.
    pub fn skill_saves(mut save: i32, dexterity: u8) -> i32 {
        if dexterity > 10 {
            save -= 5;
        } else if dexterity < 10 {
            save += 5;
        }
        (save - 1) / 25
    }

    pub fn holy_warcry(alignment: i32, level: u8, their_level: u8, skill_saves: i32) -> i32 {
        if alignment < 350 {
            return 0;
        }
        let mut diff = level as i32 - their_level as i32;
        if diff > 19 {
            return 3;
        }
        if diff <= -11 {
            return 0;
        }
        if diff > 10 {
            diff = 1;
        } else if diff > -6 {
            diff = 0;
        } else {
            diff = -1;
        }
        diff += skill_saves;
        diff = min(3, diff);
        max(0, diff)
    }
}

#[kani::proof]
fn harm_and_saving_throws_are_those_of_the_server() {
    let (takes, throws): (Takes, i32) = (kani::any(), kani::any());
    assert_eq!(harm(takes), server::damage(takes));
    let falls = falls_for(takes, throws);
    assert_eq!(falls, server::saves(takes, throws));
    kani::cover!(harm(takes) == 4);
    kani::cover!(falls == -1);
    kani::cover!(falls == 3 && !takes.is_susceptible);
}

/// Three may fight the monster and five its enemy, and one more of either is too many.
#[kani::proof]
fn a_trip_is_worth_what_it_is_in_the_server() {
    let (one, other): (Fighter, Fighter) = (kani::any(), kani::any());
    let worth = topple(&one, &other);
    assert_eq!(worth, server::trip(one, other));
    kani::cover!(worth > 0 && one.attackers == 3 && other.attackers == 5);
    kani::cover!(worth == 0 && one.attackers == 3 && other.attackers == 6);
    kani::cover!(worth < 0);
}

#[kani::proof]
fn a_kick_is_worth_what_it_is_in_the_server() {
    let (one, other): (Fighter, Fighter) = (kani::any(), kani::any());
    let armor = kani::any();
    let worth = kick(&one, &other, armor);
    assert_eq!(worth, server::kick(one, other, armor));
    kani::cover!(worth == 4 && one.attackers == 2 && other.attackers == 2);
    kani::cover!(worth == 0 && other.attackers == 3);
}

#[kani::proof]
fn a_weapon_is_worth_what_it_is_in_the_server() {
    let (one, other): (Fighter, Fighter) = (kani::any(), kani::any());
    let worth = disarm(&one, &other);
    assert_eq!(worth, server::disarm(one, other));
    assert!(worth == 0 || can_disarm(&one, &other));
    kani::cover!(worth == 3 && !one.is_armed);
    kani::cover!(worth < 0);
}

#[kani::proof]
fn a_back_is_worth_what_it_is_in_the_server() {
    let (one, other): (Fighter, Fighter) = (kani::any(), kani::any());
    let is = kani::any();
    let worth = stab(&one, &other, is);
    assert_eq!(worth, server::backstab(one, other, is));
    kani::cover!(worth == 3 && other.attackers == 2);
    kani::cover!(worth == 0 && one.attackers == 0 && other.attackers == 3);
}

#[kani::proof]
fn a_paladin_judges_as_in_the_server() {
    let (alignment, level, their_level) = (kani::any(), kani::any(), kani::any());
    let missing = kani::any();
    let heals = lay_hands(alignment, level, missing);
    assert_eq!(heals, server::lay_on_hands(alignment, level, missing));
    // What `upper_hand` can give: 60, 70 or 40, and 5 more or 10 less.
    let (upper_hand, dexterity) = (kani::any(), kani::any());
    kani::assume((30..=75).contains(&upper_hand));
    let outwits = outwit(upper_hand, dexterity);
    assert_eq!(outwits, server::skill_saves(upper_hand, dexterity));
    let frightens = frighten(alignment, level, their_level, outwits);
    let theirs = server::holy_warcry(alignment, level, their_level, outwits);
    assert_eq!(frightens, theirs);
    kani::cover!(heals == 3);
    kani::cover!(frightens == 3 && level < 20);
    kani::cover!(frightens == 0 && alignment >= 350);
}

/// No sum of theirs goes round, as long as nobody has a thousand million hit points.
#[kani::proof]
fn who_needs_something_needs_it_in_the_server() {
    const MANY: i32 = 1_000_000_000;
    let (has, most, dice): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let few = -MANY..=MANY;
    kani::assume(few.contains(&has) && few.contains(&most) && (0..=100).contains(&dice));
    let is_hurt = has_lost(has, most, dice);
    assert_eq!(is_hurt, server::cure(has, most, dice));
    let (mana, movement) = (kani::any(), kani::any());
    let rages = when(can_rage(mana, movement), 3);
    assert_eq!(rages, server::berserk(mana, movement));
    kani::cover!(is_hurt && most - has == dice + 1);
    kani::cover!(!is_hurt && most - has == dice);
    kani::cover!(rages == 3 && mana == 17);
}

#[kani::proof]
fn levels_and_feet_count_as_in_the_server() {
    let (level, their_level): (u8, u8) = (kani::any(), kani::any());
    let (is_undead, has_ward, saves) = (kani::any(), kani::any(), kani::any());
    let fear = when(fears(level, their_level, is_undead), saves);
    assert_eq!(fear, server::fear(level, their_level, is_undead, saves));
    let worth = dispel(level, their_level, has_ward);
    assert_eq!(worth, server::dispel_magic(level, their_level, has_ward));
    let (movement, most): (i16, i16) = (kani::any(), kani::any());
    let web = when(is_quick(movement, most), saves);
    assert_eq!(web, server::web(movement.into(), most.into(), saves));
    kani::cover!(level == their_level && worth == 4 && fear == 0 && saves != 0);
    kani::cover!(web == 0 && saves != 0 && movement == most / 4);
}
