//! What each generated monster turn has to show when it is compared.

use super::Fixed;

/// What comes up when one of the guard's fellows is sent out.
pub const SENT: [&str; 4] = [
    "the first guard of Sanctuary comes",
    "the second guard of Sanctuary comes",
    "the first guard of the sultan comes",
    "the second guard of the sultan comes",
];

/// What a mage of this kind casts, by the number that is drawn up to its level: `magic_user2`.
pub const CAST: [&str; 12] = [
    "'Chill Touch'",
    "'Shocking Grasp'",
    "'Frost Cloud'",
    "'Burning Hands'",
    "'Dispel Magic'",
    "'Acid Blast'",
    "'electrocute'",
    "'Fire Wind'",
    "'Electric Fire'",
    "'Flamestrike'",
    "'Fireball'",
    "'Lava Storm'",
];

pub struct Turns {
    test: &'static str,
    pub cases: u64,
    pub labels: &'static [&'static str],
}

pub const EACH: Turns = Turns {
    test: "procedures::turns::each_procedure_does_in_its_turn_what_it_does_in_the_server",
    cases: 6_000,
    labels: &[
        "it does something to its enemy",
        "more than one fights it",
        "it does not fight",
        "it attacks somebody of its own will",
        "it lies on the ground",
        "a player in its shape lies on the ground",
        "it cannot move",
        "it dies of it",
        "its enemy dies",
        "it calls what does not exist",
    ],
};

pub const GUARD: Turns = Turns {
    test: "procedures::turns::a_guard_does_what_it_does_in_the_server",
    cases: 2_000,
    labels: &[
        "it goes for the undead",
        "it goes for a killer",
        "it saves the good",
        "it calls whoever listens",
        "it calls those in the room",
        "whoever hunts already stays",
        SENT[0],
        SENT[1],
        SENT[2],
        SENT[3],
    ],
};

pub const MAGE: Turns = Turns {
    test: "procedures::turns::a_mage_casts_what_it_casts_in_the_server",
    cases: 2_000,
    labels: &CAST,
};

pub const CASTER: Turns = Turns {
    test: "procedures::turns::a_caster_casts_what_its_level_lets_it_in_the_server",
    cases: 1_500,
    labels: &["more than one fights it", "it does something to its enemy"],
};

pub const THIEF: Turns = Turns {
    test: "procedures::turns::a_thief_takes_what_it_takes_in_the_server",
    cases: 1_000,
    labels: &[
        "it takes gold",
        "it is noticed",
        "it has no room for more gold",
    ],
};

pub const DOG: Turns = Turns {
    test: "procedures::turns::a_dog_eats_what_it_eats_in_the_server",
    cases: 1_000,
    labels: &[
        "it eats a corpse",
        "something was in the corpse",
        "there is no corpse",
    ],
};

pub(super) fn plans() -> [Fixed; 6] {
    [EACH, GUARD, MAGE, CASTER, THIEF, DOG].map(|plan| Fixed {
        capability: "abilities",
        what: "procedure",
        file: "procedures/turns.rs",
        test: plan.test,
        cases: plan.cases,
        labels: plan.labels.to_vec(),
    })
}
