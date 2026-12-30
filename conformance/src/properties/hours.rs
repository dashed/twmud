//! The two three-hour comparisons have different evidence even when one
//! helper generates them both. The empty text is a real label for "idles".

use super::Fixed;

pub const CASES: u64 = 1_000;

/// What the hours of a scene have to come to in some of the cases.
pub const SEEN: [(&str, &str); 9] = [
    ("idles", ""),
    ("read", "You are hungry."),
    ("read", "You are thirsty."),
    ("read", "You are now sober."),
    ("read", "Being in your natural environment"),
    ("read", "You no longer follow"),
    ("read", "You stop following"),
    ("read", "no longer follows you!"),
    ("read", "stops following"),
];

pub const ENDS: [(&str, &str); 7] = [
    ("item", "gone"),
    ("read", "dissolves."),
    ("read", "falls apart in your hands."),
    ("read", "falls apart."),
    ("read", "begins to fade."),
    ("read", "fades away in your hands."),
    ("read", "fades away."),
];

pub(super) fn plans() -> [Fixed; 2] {
    let hours = |capability, test, kinds: &[(&str, &'static str)]| Fixed {
        capability,
        what: "hour",
        file: "recovery.rs",
        test,
        cases: CASES,
        labels: kinds.iter().map(|(_, words)| *words).collect(),
    };
    [
        hours(
            "recovery",
            "recovery::an_hour_does_the_same_to_everybody",
            &SEEN,
        ),
        hours(
            "decay",
            "recovery::what_decays_is_gone_as_soon_as_in_the_original",
            &ENDS,
        ),
    ]
}
