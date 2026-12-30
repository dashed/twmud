//! All four craft comparisons pass through feats::goes_alike.

use super::{Fixed, Messages};

pub const CASES: u64 = 1_500;

pub const BREW: Messages = Messages {
    test: "brewing::a_druid_brews_the_same_as_in_the_server",
    cases: CASES,
    texts: &[
        ("the list", "The following brews are available"),
        ("nothing like that", "Try typing \"brew help\""),
        ("too good for them", "You can't make that potion yet."),
        ("no reagent", "You lack the proper reagent"),
        ("badly", "you really messed it up this time"),
        ("it blows up", "blows up right in your face"),
    ],
    others: &[],
};

pub const SAMPLE: Messages = Messages {
    test: "carving::a_shifter_takes_the_same_samples_as_in_the_server",
    cases: CASES,
    texts: &[
        ("nothing like that", "do not see a corpse by that name"),
        ("too tough", "much too tough"),
        ("no corpse", "only get samples from corpses"),
        ("used up", "no more good samples"),
        ("badly", "You fail at your attempt"),
        ("well", "cut out a clean wafer"),
    ],
    others: &["of a player", "the fourth one"],
};

pub const RATION: Messages = Messages {
    test: "carving::a_ranger_carves_the_same_rations_as_in_the_server",
    cases: CASES,
    texts: &[
        ("nothing like that", "That's not here."),
        ("no corpse", "You can't carve that!"),
        ("too light", "There is no good meat left on it.\n\r"),
        ("badly", "can't seem to locate"),
        ("well", "You carve up a fat ration."),
    ],
    others: &["a bad one", "one with a flag"],
};

pub const TAN: Messages = Messages {
    test: "carving::a_hide_is_tanned_as_in_the_server",
    cases: CASES,
    texts: &[
        ("nothing like that", "The following are your choices:"),
        ("no corpse", "You need a corpse to tan hides"),
        ("badly", "You botch the effort"),
        ("well", "You ply your trade"),
    ],
    others: &[
        "a whip",
        "a whip of a beginner",
        "with a property",
        "one that they carry",
    ],
};

pub(super) fn plans() -> [Fixed; 4] {
    [BREW, SAMPLE, RATION, TAN].map(|plan| Fixed {
        capability: "spells",
        what: "craft",
        file: "feats.rs",
        test: plan.test,
        cases: plan.cases,
        labels: plan.labels(),
    })
}
