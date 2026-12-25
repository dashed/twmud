//! The heads of the functions that something in the game starts: what starts them, and what stands
//! between their parentheses for it.

use super::script::{Literal, Parameter};
use super::value::Kind;
use super::wrong::Wrong;

macro_rules! triggers {
    ($($trigger:ident $name:literal,)*) => {
        /// What starts a function.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum Trigger { $($trigger),* }

        impl Trigger {
            pub const ALL: &[Trigger] = &[$(Trigger::$trigger),*];

            /// The name of its functions.
            pub fn name(self) -> &'static str {
                match self { $(Trigger::$trigger => $name),* }
            }
        }
    };
}
triggers! {
    Rand "rand_prog",
    AllGreet "all_greet_prog",
    Greet "greet_prog",
    Give "give_prog",
    Weather "weather_prog",
    Speech "speech_prog",
    Death "death_prog",
    Fight "fight_prog",
    Entry "entry_prog",
    Kill "kill_prog",
    Command "command_prog",
    Wear "wear_prog",
    Remove "remove_prog",
    Get "get_prog",
    Drop "drop_prog",
    Arena "arena_prog",
    Track "track_prog",
}

impl Trigger {
    /// Capital letters make no difference.
    pub fn named(name: &[u8]) -> Option<Trigger> {
        let mut all = Trigger::ALL.iter();
        let same = |trigger: &&Trigger| trigger.name().as_bytes().eq_ignore_ascii_case(name);
        all.find(same).copied()
    }

    /// Whether the name is only for functions that the trigger starts. A script can have more
    /// than one with such a name, and no line begins with it. The server's list of these names
    /// lacks `track_prog`.
    pub fn is_reserved(self) -> bool {
        self != Trigger::Track
    }

    pub(super) fn reserved(name: &[u8]) -> Option<Trigger> {
        Trigger::named(name).filter(|trigger| trigger.is_reserved())
    }
}

pub(super) fn literal(parameters: &[Parameter], place: usize) -> &Literal {
    parameters
        .get(place)
        .map_or(&Literal::Nothing, |parameter| &parameter.value)
}

pub(super) fn kind_of(literal: &Literal) -> Kind {
    match literal {
        Literal::Nothing => Kind::None,
        Literal::Number(_) => Kind::Number,
        Literal::Text(_) => Kind::Text,
    }
}

/// What is wrong with the arguments of a function that a trigger starts, if anything is.
pub(super) fn wrong_head(trigger: Trigger, parameters: &[Parameter]) -> Option<Wrong> {
    let text = |place| match literal(parameters, place) {
        Literal::Text(text) => Some(text.bytes()),
        _ => None,
    };
    let words = |first: usize, count: i64| {
        let count = usize::try_from(count).unwrap_or(0);
        (first..first.saturating_add(count)).all(|place| text(place).is_some())
    };
    let fits = match trigger {
        Trigger::Death if parameters.first().is_some_and(|first| !first.fixed) => true,
        Trigger::Arena | Trigger::Track => true,
        Trigger::Weather => match literal(parameters, 0) {
            Literal::Number(_) => true,
            Literal::Text(text) => hour_named(text.bytes()).is_some(),
            Literal::Nothing => false,
        },
        Trigger::Speech | Trigger::Command | Trigger::Give => match literal(parameters, 0) {
            Literal::Number(count) => words(1, *count),
            Literal::Text(all) if is(all.bytes(), "all") && trigger != Trigger::Give => {
                matches!(literal(parameters, 1), Literal::Number(count) if words(2, *count))
            }
            Literal::Text(_) => parameters[0].fixed,
            Literal::Nothing => false,
        },
        _ => matches!(literal(parameters, 0), Literal::Number(_)),
    };
    (!fits).then_some(Wrong::Head)
}

pub(super) fn is(text: &[u8], word: &str) -> bool {
    text.eq_ignore_ascii_case(word.as_bytes())
}

/// The hour that a word means for the weather, or 0 for all of them.
pub(super) fn hour_named(word: &[u8]) -> Option<i64> {
    let hours = [
        ("all", 0),
        ("morning", 8),
        ("noon", 12),
        ("night", 20),
        ("midnight", 24),
    ];
    let found = hours.iter().find(|(name, _)| is(word, name));
    found.map(|(_, hour)| *hour)
}
