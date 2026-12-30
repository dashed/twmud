//! What is in files and counts: the items of players who are not in the world, and those that wait for
//! somebody in letters.
//!
//! An item counts from [`World::add_item`] to [`World::remove_item`]. When a player leaves, their
//! items end, and those that their save has count for it until they come back or are deleted. An item
//! that is sent ends as well, and counts until its letter is received or deleted. What each file has is
//! kept here, also while its owner plays, since they may leave without a new one.
//! `spec/counts.spock` has the rule.
//!
//! Normally a start counts no saves. With `-p` it counts each before the zones are reset.
//! After that both count what is read or written during play in the same way.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{CharacterId, Item, World};
use crate::save::{Digest, FileName};
use crate::session::Name;
use crate::world::number::ItemNumber;
use crate::world::template::{ItemTemplate, KindRef};

/// Distinct per-world identity, independent of numeric arena handles.
#[derive(Clone, Debug)]
pub(crate) struct WorldId(Arc<()>);

impl WorldId {
    fn new() -> Self {
        Self(Arc::new(()))
    }
}

impl PartialEq for WorldId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for WorldId {}

/// Observed publication state of one canonical player file in a world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FileVersion {
    /// No publication for this name was known when prepared; valid until
    /// created or until any deletion/rename advances the world floor.
    Absent(u64),
    /// Exact monotonic revision of the latest known publication or uncertain swap.
    Revision(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileRecord {
    revision: u64,
    digest: Option<Digest>,
}

/// By the name of the player, in small letters.
type Entries = Vec<KindRef<ItemNumber>>;
type Files = BTreeMap<Vec<u8>, Entries>;

#[derive(Debug)]
pub(super) struct Away {
    /// Unique token identifying this world instance.
    identity: WorldId,
    /// Monotonic counter for file revisions and the retirement floor.
    next_revision: u64,
    /// Bumped whenever a known name is removed or renamed away, so an absent
    /// draft cannot outlive a delete-and-recreate cycle without keeping dead names.
    floor: u64,
    /// Per-file revision and last published digest, bounded by known saves.
    revisions: BTreeMap<Vec<u8>, FileRecord>,
    /// Per-live-player save revision, removed when the player leaves the world.
    live: BTreeMap<CharacterId, u64>,
    /// Of all players of whom that is known. They count while their player is not in the world.
    saves: Files,
    /// Of all players.
    letters: Files,
}

impl Default for Away {
    fn default() -> Self {
        Self {
            identity: WorldId::new(),
            next_revision: 1,
            floor: 0,
            revisions: BTreeMap::new(),
            live: BTreeMap::new(),
            saves: BTreeMap::new(),
            letters: BTreeMap::new(),
        }
    }
}

impl Away {
    fn allocate(&mut self) -> u64 {
        let rev = self.next_revision;
        self.next_revision += 1;
        rev
    }

    fn bump_live(&mut self, who: CharacterId) -> u64 {
        let rev = self.allocate();
        self.live.insert(who, rev);
        rev
    }
}

impl World {
    /// The save of `name` has these items from now on, and no others.
    pub(crate) fn save_has(&mut self, name: &[u8], items: impl Iterator<Item = ItemNumber>) {
        // A save is read back by number. Unlike a newly posted item it has
        // no record of the position in the old server's index.
        let kinds = items
            .filter_map(|number| self.items.table.find(number))
            .map(ItemTemplate::entry)
            .collect();
        self.changes_save(name, |saves, name| {
            saves.insert(name, kinds);
        });
    }

    /// Unique identity of this world instance for save authority checks.
    pub(crate) fn save_world_id(&self) -> WorldId {
        self.away.identity.clone()
    }

    /// Current save revision of a live player.
    pub(crate) fn live_save_revision(&self, who: CharacterId) -> u64 {
        self.away.live.get(&who).copied().unwrap_or(0)
    }

    /// Current per-file publication state of a canonical player name.
    pub(crate) fn file_save_version(&self, name: &FileName) -> FileVersion {
        match self.away.revisions.get(name.as_str().as_bytes()) {
            Some(record) => FileVersion::Revision(record.revision),
            None => FileVersion::Absent(self.away.floor),
        }
    }

    /// Last published content digest for a canonical player name, if known.
    pub(crate) fn file_save_digest(&self, name: &FileName) -> Option<Digest> {
        self.away
            .revisions
            .get(name.as_str().as_bytes())
            .and_then(|record| record.digest)
    }

    /// Record a durable (or post-swap) publication for `name`, retiring every
    /// earlier draft for that player/file without touching unrelated players.
    pub(crate) fn record_save_published(
        &mut self,
        name: &FileName,
        digest: Option<Digest>,
    ) -> (FileVersion, Option<u64>) {
        let key = name.as_str().as_bytes().to_vec();
        let rev = self.away.allocate();
        self.away.revisions.insert(
            key.clone(),
            FileRecord {
                revision: rev,
                digest,
            },
        );
        let live = self
            .find_player(&Name::saved(key))
            .map(|who| self.away.bump_live(who));
        (FileVersion::Revision(rev), live)
    }

    /// Record an uncertain write outcome for `name`, retiring both the
    /// uncertain proposal and every earlier draft for that player/file.
    pub(crate) fn record_save_uncertain(&mut self, name: &FileName) {
        let _ = self.record_save_published(name, None);
    }

    /// A live login retires any earlier offline draft for this name.
    pub(super) fn note_player_entered(&mut self, name: &[u8]) {
        let key = name.to_ascii_lowercase();
        if let Some(record) = self.away.revisions.get(&key).copied() {
            let rev = self.away.allocate();
            self.away.revisions.insert(
                key,
                FileRecord {
                    revision: rev,
                    digest: record.digest,
                },
            );
        }
    }

    /// Any rename (including case-only) retires earlier drafts for this player.
    pub(super) fn note_player_renamed(&mut self, who: CharacterId, old: &[u8]) {
        let _ = self.away.bump_live(who);
        let key = old.to_ascii_lowercase();
        if let Some(record) = self.away.revisions.get(&key).copied() {
            let rev = self.away.allocate();
            self.away.revisions.insert(
                key,
                FileRecord {
                    revision: rev,
                    digest: record.digest,
                },
            );
        }
    }

    /// Drop per-live-player save tracking once the character leaves the world.
    pub(super) fn note_character_ended(&mut self, id: CharacterId) {
        self.away.live.remove(&id);
    }

    /// There is no save of `name` any more.
    pub(crate) fn save_is_gone(&mut self, name: &[u8]) {
        self.known.forget(name);
        self.owes_nothing(name);
        // There is no longer anybody of that name to whom a hero point could go.
        self.election.is_left_by(&Name::saved(name.to_vec()));
        let key = name.to_ascii_lowercase();
        self.away.revisions.remove(&key);
        self.away.floor = self.away.allocate();
        if let Some(who) = self.find_player(&Name::saved(key)) {
            let _ = self.away.bump_live(who);
        }
        self.changes_save(name, |saves, name| {
            saves.remove(&name);
        });
    }

    pub(crate) fn knows_save(&self, name: &[u8]) -> bool {
        self.away.saves.contains_key(&name.to_ascii_lowercase())
    }

    fn changes_save(&mut self, name: &[u8], change: impl FnOnce(&mut Files, Vec<u8>)) {
        self.save_counts(name, false);
        change(&mut self.away.saves, name.to_ascii_lowercase());
        self.save_counts(name, true);
    }

    /// Whether the save of `name` counts from now on. Of somebody who is in the world it does not.
    pub(super) fn save_counts(&mut self, name: &[u8], counts: bool) {
        if self.find_player(&Name::saved(name.to_vec())).is_some() {
            return;
        }
        let kinds = self.away.saves.get(&name.to_ascii_lowercase());
        for entry in kinds.into_iter().flatten() {
            self.items.file_counts(*entry, counts);
        }
    }

    /// Keep exactly the row of the sent item until this letter is removed,
    /// even if reading the letter will make a different item by number.
    pub(crate) fn letter_counts(&mut self, name: &[u8], item: &Item) {
        let Some(kind) = self.items.table.find(item.entry()) else {
            return;
        };
        let entry = kind.entry();
        self.items.file_counts(entry, true);
        let letters = self.away.letters.entry(name.to_ascii_lowercase());
        letters.or_default().push(entry);
    }

    /// The letters for `name` are deleted: `uncount_letters`.
    pub(crate) fn letters_count_no_more(&mut self, name: &[u8]) {
        let kinds = self.away.letters.remove(&name.to_ascii_lowercase());
        self.uncount_in_file(kinds);
    }

    /// The files of one name are those of another one now, which is not the same in capitals. Those that
    /// it had are gone: `rename_letters`. Whoever had the one name plays, and nobody who plays had the
    /// other, so its save counted. The lists hear of the new name with the next save.
    pub(super) fn files_went_along(&mut self, from: &FileName, to: &FileName) {
        let [from, to] = [from, to].map(|name| name.as_str().as_bytes());
        for name in [from, to] {
            self.known.forget(name);
        }
        let moved_digest = self.away.revisions.remove(from).and_then(|r| r.digest);
        self.away.floor = self.away.allocate();
        let new_rev = self.away.allocate();
        self.away.revisions.insert(
            to.to_vec(),
            FileRecord {
                revision: new_rev,
                digest: moved_digest,
            },
        );
        let Away { saves, letters, .. } = &mut self.away;
        let gone = [saves, letters].map(|files| {
            let moved = files.remove(from);
            match moved {
                Some(kinds) => files.insert(to.to_vec(), kinds),
                None => files.remove(to),
            }
        });
        for kinds in gone {
            self.uncount_in_file(kinds);
        }
    }

    fn uncount_in_file(&mut self, kinds: Option<Entries>) {
        for entry in kinds.into_iter().flatten() {
            self.items.file_counts(entry, false);
        }
    }

    pub(super) fn check_files(&self) -> Vec<String> {
        let kinds = self.items.table.iter().map(ItemTemplate::entry);
        let is_away = |name: &[u8]| self.find_player(&Name::saved(name.to_vec())).is_none();
        let saves = self.away.saves.iter().filter(|(name, _)| is_away(name));
        let files = saves.chain(&self.away.letters).map(|(_, kinds)| kinds);
        let counting: Vec<_> = files.collect();
        let wrong = kinds.filter(|entry| {
            let there = counting
                .iter()
                .copied()
                .flatten()
                .filter(|kind| *kind == entry);
            let count = self.items.count(*entry);
            count.is_some_and(|count| count.in_files as usize != there.count())
        });
        wrong
            .map(|entry| format!("item {} counts wrongly for files", entry.number()))
            .collect()
    }
}
