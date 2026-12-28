//! Who may attack whom: `can_pkill` in act.offensive.c, which is `World::may_attack` in Rust.
//!
//! Here both are asked about the same people, of whom nothing is known but how they stand to each
//! other: who has which body, and whom a monster follows. That the `World` finds the same ones and says
//! the same of them, `duels::who_may_attack_whom_is_as_in_the_server` compares.

use game::world::live::{Attack, Attacker, CannotAttack, Duellist, Duels, Guild, Team};

/// `struct person` in duels.c.
#[repr(C)]
#[derive(Clone, Copy, kani::Arbitrary)]
struct Person {
    body: i64,
    is_in_shape: bool,
    follows: bool,
    has_team: bool,
    trust: u8,
    team: i64,
    // What follows, the server says behind the call.
    guild: i32,
    level: u8,
    has_agreed: bool,
    is_killer: bool,
}

/// `struct attack` in duels.c.
#[repr(C)]
struct Asked {
    one: Person,
    leader: Person,
    other: Person,
    duels: i32,
    active: [i32; 26],
    has_room: bool,
    is_in_arena: bool,
}

unsafe extern "C" {
    fn cpp_can_pkill(asked: &mut Asked) -> i32;
}

/// `ACT_ISNPC` and `ACT_POLYSELF` in structs.h.
const MONSTER: i64 = 1 << 3;
const SHAPE: i64 = 1 << 14;

impl Person {
    /// The body of somebody that is their own. Only a player is ever in another one, and that one is
    /// a shape.
    fn some_own_body() -> Person {
        let is: Person = kani::any();
        kani::assume(is.body & SHAPE == 0);
        kani::assume(!is.is_in_shape || is.body & MONSTER == 0);
        is
    }

    fn duellist(&self) -> Duellist {
        Duellist {
            level: self.level,
            guild: Guild::from_number(self.guild),
            has_agreed: self.has_agreed,
            is_killer: self.is_killer,
        }
    }
}

fn is_the_same(rule: impl Fn(&Attack) -> Result<(), CannotAttack>) {
    let mut asked = Asked {
        one: Person::some_own_body(),
        // Whom a monster follows is asked in the body that they have now.
        leader: kani::any(),
        other: Person::some_own_body(),
        duels: kani::any(),
        active: kani::any(),
        has_room: kani::any(),
        is_in_arena: false,
    };
    let there = unsafe { cpp_can_pkill(&mut asked) } != 0;
    let (one, leader, other) = (&asked.one, &asked.leader, &asked.other);
    let is_player = |who: &Person| who.body & MONSTER == 0 || who.body & SHAPE != 0;
    let by = if one.trust != 0 {
        Attacker::God
    } else if is_player(one) {
        Attacker::Of(one.duellist())
    } else if one.follows && is_player(leader) {
        Attacker::Of(leader.duellist())
    } else {
        Attacker::Monster
    };
    let attack = Attack {
        duels: Duels::from_number(asked.duels),
        by,
        on: is_player(other).then(|| other.duellist()),
        teams: [one, other].map(|who| who.has_team.then_some(Team::Number(who.team))),
        is_in_arena: asked.is_in_arena,
    };
    let here = rule(&attack);
    assert!(here.is_ok() == there);
    kani::cover!(there && one.is_in_shape, "a shape strikes");
    kani::cover!(!there && !is_player(one), "a pet may not");
    kani::cover!(here == Err(CannotAttack::SameTeam), "one team");
    kani::cover!(here == Err(CannotAttack::NotAgreed), "not agreed");
    kani::cover!(here == Err(CannotAttack::SameGuild), "one guild");
}

#[kani::proof]
#[kani::unwind(28)]
fn everybody_may_attack_the_same_ones() {
    is_the_same(Attack::is_allowed);
}

#[kani::proof]
#[kani::unwind(28)]
#[kani::should_panic]
fn one_wrong_level_here_is_noticed() {
    is_the_same(|attack| match (attack.by, attack.on) {
        (Attacker::Of(one), Some(other)) if one.level == 4 && other.level > 4 => Ok(()),
        _ => attack.is_allowed(),
    });
}
