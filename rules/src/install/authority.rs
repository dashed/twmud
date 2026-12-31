//! Authority binding a prepared save to one world, canonical file name, live
//! actor or offline state, and monotonic publication revision.
//!
//! Only the decision over already-observed facts lives here, so Lean can prove
//! it for every revision and file version. Comparing world identity, checking
//! live kept item instances, and reading the current player file under the
//! directory lock stay in `game`.

/// Observed publication state of one canonical player file in a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileVersion {
    /// No publication for this name was known when prepared; valid until
    /// created or until any deletion/rename advances the world floor.
    Absent(u64),
    /// Exact monotonic revision of the latest known publication or uncertain swap.
    Revision(u64),
}

/// Whether an offline draft intends to create a brand-new player file or replace
/// an existing file whose on-disk bytes match the draft's expected origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfflineKind {
    /// Create only when no player file currently exists on disk.
    CreateIfAbsent,
    /// Replace an existing player file only when its on-disk bytes match the expected source.
    Replace,
}

/// What the file adapter observed on disk under the directory lock at installation time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiskState {
    /// No player file currently exists on disk.
    Absent,
    /// A readable file exists on disk and its bytes match the draft's expected source.
    MatchesExpected,
    /// A readable file exists on disk, but its bytes differ from the expected source.
    Different,
    /// The file could not be read or its current state is unknown; never trusted.
    Unknown,
}

/// Authority recorded when a save was prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draft {
    Live {
        revision: u64,
    },
    Offline {
        version: FileVersion,
        kind: OfflineKind,
    },
}

/// Current facts observed in the target world at the point of mutation.
#[derive(Clone, Copy, Debug)]
pub enum Current {
    Live {
        same_actor: bool,
        revision: u64,
        inventory_matches: bool,
    },
    Offline {
        player_absent: bool,
        version: FileVersion,
        disk: DiskState,
    },
}

/// Effect of an installation attempt on the authority carried by a returned
/// `NotInstalled` save.
#[derive(Clone, Copy, Debug)]
pub enum Outcome {
    /// Refused before the file changed on disk; authority is unchanged so a
    /// pre-publication retry remains valid.
    Unchanged,
    /// Published (including a post-swap `FlushFolder` failure); advances this
    /// draft's authority to the new publication without reviving earlier drafts.
    Published {
        version: FileVersion,
        live_revision: Option<u64>,
    },
    /// Swap outcome is unknown; keeps the old draft authority so bumping the
    /// world state retires both this draft and every earlier draft.
    Uncertain,
}

/// Whether a prepared save still holds current authority in the target world.
pub fn is_current(same_world: bool, same_name: bool, draft: Draft, current: Current) -> bool {
    if !same_world || !same_name {
        return false;
    }
    match (draft, current) {
        (
            Draft::Live { revision },
            Current::Live {
                same_actor,
                revision: now,
                inventory_matches,
            },
        ) => same_actor && revision == now && inventory_matches,
        (
            Draft::Offline { version, kind },
            Current::Offline {
                player_absent,
                version: now,
                disk,
            },
        ) => {
            player_absent
                && version == now
                && match (kind, disk) {
                    (OfflineKind::CreateIfAbsent, DiskState::Absent) => true,
                    (OfflineKind::Replace, DiskState::MatchesExpected) => true,
                    _ => false,
                }
        }
        _ => false,
    }
}

/// Updated draft authority carried on a returned `NotInstalled` save after an
/// installation attempt.
pub fn after_attempt(draft: Draft, outcome: Outcome) -> Draft {
    match outcome {
        Outcome::Unchanged | Outcome::Uncertain => draft,
        Outcome::Published {
            version,
            live_revision,
        } => match draft {
            Draft::Live { revision } => Draft::Live {
                revision: match live_revision {
                    Some(next) => next,
                    None => revision,
                },
            },
            Draft::Offline { .. } => Draft::Offline {
                version,
                kind: OfflineKind::Replace,
            },
        },
    }
}
