//! What somebody asks of the tests with a variable, as in `CONFORMANCE_SEED=7 cargo test`. Nobody else reads
//! the environment for them (`asked-in-one-place` in `.semguard/rules`).
//!
//! With most of these the tests do less than they are for, or something else, or write what they should
//! compare. They pass, and that is no evidence: `log-tests.sh` begins nothing with a [`Kind::ShortCut`]. A new
//! variable has to be of one kind or the other, or it does not compile.
//!
//! What a test tells the program that it starts is not here: a driver in `src/bin`, or [`crate::held`].

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

/// What the tests are worth while a variable is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// They can pass without having shown what they are there to show.
    ShortCut,
    /// They show the same, or are for a long search that no evidence asks for.
    Harmless,
}

macro_rules! asked {
    ($($(#[$says:meta])* $variable:ident = $name:literal, $kind:ident;)*) => {
        /// A variable that the tests read.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Asked {
            $($(#[$says])* $variable,)*
        }

        impl Asked {
            pub const ALL: &[Asked] = &[$(Asked::$variable),*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Asked::$variable => $name,)*
                }
            }

            pub const fn kind(self) -> Kind {
                match self {
                    $(Asked::$variable => Kind::$kind,)*
                }
            }
        }
    };
}

asked! {
    /// Read the original approved declarations when the reviewer has since changed.
    AssuranceStart = "TW_ASSURANCE_START", Harmless;
    /// Also compare the guarantee tables with these earlier revisions in order.
    AssurancePreceding = "TW_ASSURANCE_PRECEDING", Harmless;
    /// Also check the guarantee tables of this proposed revision.
    AssuranceProposal = "TW_ASSURANCE_PROPOSAL", Harmless;
    /// Another C++ server than the one with the Rust rules is compared.
    CompareCandidate = "COMPARE_CANDIDATE", ShortCut;
    /// One run with this seed, to repeat one that failed.
    ConformanceSeed = "CONFORMANCE_SEED", ShortCut;
    /// One case of a property again. Ephyra reads it.
    EphyraReplay = "EPHYRA_REPLAY", ShortCut;
    /// The cases of a property from this seed on. Ephyra reads it.
    EphyraSeed = "EPHYRA_SEED", ShortCut;
    /// So many cases of each property. Ephyra reads it as well.
    EphyraTests = "EPHYRA_TESTS", ShortCut;
    /// A property tells up to twenty differences before it fails, and not only the first.
    GoOn = "GO_ON", Harmless;
    /// Only the scenes with this in their name.
    GoneScenes = "GONE_SCENES", ShortCut;
    /// What everybody read is written into this folder.
    GoneTexts = "GONE_TEXTS", Harmless;
    /// The lists of what there is are written, not compared.
    InventoryUpdate = "INVENTORY_UPDATE", ShortCut;
    /// One session of the long search again.
    PlayReplay = "PLAY_REPLAY", ShortCut;
    /// How long to search.
    PlaySeconds = "PLAY_SECONDS", Harmless;
    /// The first seed of the search.
    PlaySeed = "PLAY_SEED", Harmless;
    /// So many times as many generated programs, or none.
    ProgramCases = "PROGRAM_CASES", ShortCut;
    /// The file for a line on each non-command observation. `log-tests.sh` sets it itself.
    ObservationsLog = "OBSERVATIONS_LOG", Harmless;
    /// The file for a line on each property. `log-tests.sh` sets it itself.
    PropertiesLog = "PROPERTIES_LOG", Harmless;
    /// Also exercise the actual Mac package after the ordinary comparison.
    MacRehearsal = "REHEARSE_MACOS", Harmless;
    /// Longer games are replayed for so long, whatever they come to.
    ReplaySeconds = "REPLAY_SECONDS", ShortCut;
    /// Only these commands.
    SweepCommands = "SWEEP_COMMANDS", ShortCut;
    /// So many runs, or none.
    TimelineRuns = "TIMELINE_RUNS", ShortCut;
    /// The seed of the first run.
    TimelineSeed = "TIMELINE_SEED", ShortCut;
}

impl Asked {
    fn given(self) -> Option<OsString> {
        env::var_os(self.name())
    }

    pub fn is_set(self) -> bool {
        self.given().is_some()
    }

    pub fn path(self) -> Option<PathBuf> {
        self.given().map(PathBuf::from)
    }

    pub fn text(self) -> Option<String> {
        let text = self.given()?.into_string();
        Some(text.unwrap_or_else(|_| panic!("{} is no text", self.name())))
    }

    pub fn number(self) -> Option<u64> {
        let number = self.text()?.parse();
        Some(number.unwrap_or_else(|_| panic!("{} is a number", self.name())))
    }
}
