//! What happens to the file of a player, and the world that has to know of it.
//!
//! What is in the save of somebody who is not in the world counts for the limits of the zones, so the
//! world keeps what each file has. [`ToWrite::install`] and the paired
//! [`record_delivery`](super::saving::handover::Pair::record_delivery) report each new file
//! through this module. Nothing deletes one but [`delete`]. Whoever has the files has to be given
//! a [`ToWrite`] or a [`ToDelete`] for that, which nobody else can make.

use std::fmt;

use rules::install::{Disk, Failed, Step, authority};

use super::equipment::Equipment;
use super::item;
use crate::last_corpse::{Apart, transfer};
use crate::mail::{self, Letters};
use crate::newcomers::{self, Parts};
use crate::random::Random;
use crate::save::{Digest, FileName, Holder, InFile, Installed, Save, TooLong, Why, Writable};
use crate::session::{Arrival, Change, Name};
use crate::world::live::money::{Outside, Purse, hand_or_pile};
use crate::world::live::{
    CharacterId, FileVersion, Item, Known, LotId, Place, Slot, Stale, World, WorldId,
};

/// Authority binding one prepared [`ToWrite`] to the exact world, canonical
/// file name, live actor or offline state, publication revision and (for
/// offline reads) input provenance.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Authority {
    world: WorldId,
    name: Option<FileName>,
    draft: authority::Draft,
    actor: Option<CharacterId>,
    source: Option<Digest>,
}

impl Authority {
    pub(super) fn live(world: &World, who: CharacterId, name: &[u8]) -> Self {
        let actor = world.who_is(who);
        Self {
            world: world.save_world_id(),
            name: FileName::of(name),
            draft: authority::Draft::Live {
                revision: world.live_save_revision(actor),
            },
            actor: Some(actor),
            source: None,
        }
    }

    pub(super) fn offline(world: &World, save: &Writable) -> Self {
        let source = save.origin();
        let kind = match source {
            None => authority::OfflineKind::CreateIfAbsent,
            Some(_) => authority::OfflineKind::Replace,
        };
        Self::offline_with(world, save, kind, source)
    }

    pub(super) fn create_offline(world: &World, save: &Writable) -> Self {
        Self::offline_with(world, save, authority::OfflineKind::CreateIfAbsent, None)
    }

    fn offline_with(
        world: &World,
        save: &Writable,
        kind: authority::OfflineKind,
        source: Option<Digest>,
    ) -> Self {
        let name = FileName::of(save.save().character.names.name.as_bytes());
        let version = name
            .as_ref()
            .map_or(FileVersion::Absent(0), |of| world.file_save_version(of));
        Self {
            world: world.save_world_id(),
            name,
            draft: authority::Draft::Offline { version, kind },
            actor: None,
            source,
        }
    }

    fn after_attempt(&mut self, outcome: authority::Outcome, digest: Option<Digest>) {
        self.draft = authority::after_attempt(self.draft, outcome);
        if matches!(outcome, authority::Outcome::Published { .. })
            && matches!(self.draft, authority::Draft::Offline { .. })
        {
            self.source = digest;
        }
    }
}

/// Only this module checks a reader or needs raw readback of an interrupted write.
///
/// ```compile_fail,E0423
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// # use game::player::away::ToRead;
/// let _ = ToRead(&name);
/// ```
pub struct ToRead<'a>(&'a FileName);

impl<'a> ToRead<'a> {
    pub fn of(self) -> &'a FileName {
        self.0
    }
}

/// Where the saves of players are, one file for each name. Nobody else changes them at the same time.
pub trait Saves {
    type Error: fmt::Debug + fmt::Display + 'static;
    type Disk<'a>: Disk<Error = Self::Error>
    where
        Self: 'a;

    /// The bytes of the last save, or none if there is no file.
    fn save_of(&mut self, who: ToRead<'_>) -> Result<Option<Vec<u8>>, Self::Error>;
    /// To put a new one in its place, which cannot have what is in the copy of the last corpse.
    fn new_save(&mut self, who: &FileName, apart: Apart) -> Self::Disk<'_>;
    /// A private transfer can open neither ordinary writer on a failure.
    fn write_corpse_transfer(
        &mut self,
        _: transfer::Request<'_>,
    ) -> transfer::ResultOf<Self::Error> {
        transfer::ResultOf::Unsupported
    }
    /// Retry the outstanding source without changing the saved player.
    fn retire_corpse_transfer(&mut self, _: transfer::Cleanup) -> transfer::Readiness<Self::Error> {
        transfer::Readiness::Changed
    }
    /// A readable list, if the operator keeps one. It is never read back into a save.
    fn saved_equipment(&mut self, _who: &FileName, _save: &ToWrite) {}
    /// Explain why a name that the game still needs cannot change hands.
    fn pending_save() -> Self::Error;
    /// Takes it away, and what else there is of this player. If there is none, that is done.
    fn delete_save(&mut self, gone: ToDelete) -> Result<(), Self::Error>;
    /// Takes the copy of the [last corpse](crate::last_corpse) away, so that not even a loss of power brings
    /// it back. If that cannot be done, the log says so, and the game goes on.
    fn remove_corpse(&mut self, gone: &Stale) -> Result<(), Self::Error>;
}

/// The bytes available to a new reader. An interrupted writer has its
/// own readback of exactly what was published.
pub fn open_player<S: Saves>(
    world: &mut World,
    files: &mut S,
    name: &FileName,
) -> Result<Option<Vec<u8>>, S::Error> {
    transfer::before_read(world, files, name)?;
    available::<S>(world, name)?;
    files.save_of(ToRead(name))
}

/// Mail verifies only that the destination exists. No bytes or
/// permission to load the player escape this check.
pub(crate) fn delivery_address(game: &mut impl mail::Mailing, who: &FileName) -> bool {
    let save = game.letters().save_of(ToRead(who));
    save.is_ok_and(|save| {
        save.is_some_and(|bytes| {
            crate::player::readings::look_up(game, who, &bytes, |_, _| ()).is_some()
        })
    })
}

/// The game can reserve a name before any file is opened. The disk
/// also checks its own outstanding writes at each read and removal.
fn available<S: Saves>(world: &World, name: &FileName) -> Result<(), S::Error> {
    if transfer::deferred(world, name) {
        return Err(S::pending_save());
    }
    Ok(())
}

impl<S: Saves> Saves for &mut S {
    type Error = S::Error;
    type Disk<'a>
        = S::Disk<'a>
    where
        Self: 'a;

    fn save_of(&mut self, who: ToRead<'_>) -> Result<Option<Vec<u8>>, S::Error> {
        (**self).save_of(who)
    }

    fn new_save(&mut self, who: &FileName, apart: Apart) -> S::Disk<'_> {
        (**self).new_save(who, apart)
    }

    fn write_corpse_transfer(
        &mut self,
        order: transfer::Request<'_>,
    ) -> transfer::ResultOf<Self::Error> {
        (**self).write_corpse_transfer(order)
    }

    fn retire_corpse_transfer(
        &mut self,
        due: transfer::Cleanup,
    ) -> transfer::Readiness<Self::Error> {
        (**self).retire_corpse_transfer(due)
    }

    fn saved_equipment(&mut self, who: &FileName, save: &ToWrite) {
        (**self).saved_equipment(who, save);
    }

    fn pending_save() -> S::Error {
        S::pending_save()
    }

    fn delete_save(&mut self, gone: ToDelete) -> Result<(), S::Error> {
        (**self).delete_save(gone)
    }

    fn remove_corpse(&mut self, gone: &Stale) -> Result<(), S::Error> {
        (**self).remove_corpse(gone)
    }
}

/// A save that is to take the place of the last one. The world counts what is in it as soon as it is
/// there.
///
/// A [`Writable`] is not enough, as the world does not know of it:
///
/// ```compile_fail,E0624
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let bytes = save.to_bytes();
/// ```
///
/// ```compile_fail,E0423
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let save = game::player::ToWrite(save);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "it has to go into their file"]
pub struct ToWrite(Writable, Equipment);

impl ToWrite {
    pub(super) fn new(save: Writable, equipment: Equipment) -> ToWrite {
        ToWrite(save, equipment)
    }

    /// The world revision carried by an offline draft, including a returned
    /// save. Equal revisions alone do not authorize a replacement.
    pub fn offline_version(&self) -> Option<FileVersion> {
        match self.1.authority()?.draft {
            authority::Draft::Offline { version, .. } => Some(version),
            authority::Draft::Live { .. } => None,
        }
    }

    /// The readable equipment list of this save, in its original bytes.
    pub fn write_equipment(&self, out: &mut impl std::io::Write) -> std::io::Result<()> {
        self.1.write(&self.save().items, out)
    }

    pub(crate) fn writer(&self) -> Option<&transfer::Writer> {
        self.1.writer()
    }

    pub(crate) fn packed(&self) -> Option<&crate::last_corpse::transfer::Packed> {
        self.1.records()
    }

    pub fn save(&self) -> &Save {
        self.0.save()
    }

    pub fn of_a_god(&self) -> bool {
        self.save().character.trust > 0
    }

    pub(super) fn for_delivery(&self) -> Option<(FileName, Vec<u8>)> {
        self.0.image::<()>().ok()
    }

    /// The bytes of the file, for whoever only looks.
    pub fn to_bytes(&self) -> Result<Vec<u8>, TooLong> {
        self.0.to_bytes()
    }

    /// Revalidate world identity, canonical name, live actor or offline state,
    /// publication revision, complete kept live inventory, and offline input
    /// provenance before any file or corpse side effect.
    pub(crate) fn is_current<S: Saves>(
        &self,
        world: &World,
        files: &mut S,
        name: &FileName,
    ) -> bool {
        let Some(auth) = self.1.authority() else {
            return false;
        };
        let same_world = auth.world == world.save_world_id();
        let same_name = auth.name.as_ref() == Some(name);
        let player = Name::saved(name.as_str().as_bytes().to_vec());
        match auth.draft {
            authority::Draft::Live { .. } => {
                let found = world.find_player(&player);
                let same_actor = auth.actor.is_some() && found == auth.actor;
                let revision = found.map_or(0, |who| world.live_save_revision(who));
                let pre = authority::Current::Live {
                    same_actor,
                    revision,
                    inventory_matches: true,
                };
                if !authority::is_current(same_world, same_name, auth.draft, pre) {
                    return false;
                }
                let inventory_matches = self
                    .packed()
                    .is_some_and(|packed| packed.verify_live(world, &self.save().items).is_ok());
                authority::is_current(
                    same_world,
                    same_name,
                    auth.draft,
                    authority::Current::Live {
                        same_actor,
                        revision,
                        inventory_matches,
                    },
                )
            }
            authority::Draft::Offline { kind, .. } => {
                let player_absent = world.find_player(&player).is_none();
                let version = world.file_save_version(name);
                let pre_disk = match kind {
                    authority::OfflineKind::CreateIfAbsent => authority::DiskState::Absent,
                    authority::OfflineKind::Replace => authority::DiskState::MatchesExpected,
                };
                let pre = authority::Current::Offline {
                    player_absent,
                    version,
                    disk: pre_disk,
                };
                if !authority::is_current(same_world, same_name, auth.draft, pre) {
                    return false;
                }
                // Always observe the current file on disk under the directory lock rather than
                // trusting an uncached world digest (e.g. after reopening a world).
                let disk = match (kind, auth.source, files.save_of(ToRead(name))) {
                    (authority::OfflineKind::CreateIfAbsent, None, Ok(None)) => {
                        authority::DiskState::Absent
                    }
                    (authority::OfflineKind::CreateIfAbsent, _, Ok(Some(_))) => {
                        authority::DiskState::Different
                    }
                    (authority::OfflineKind::Replace, Some(origin), Ok(Some(bytes))) => {
                        if Digest::of(&bytes) == origin {
                            authority::DiskState::MatchesExpected
                        } else {
                            authority::DiskState::Different
                        }
                    }
                    (authority::OfflineKind::Replace, _, Ok(None)) => authority::DiskState::Absent,
                    (_, _, Err(_))
                    | (authority::OfflineKind::Replace, None, _)
                    | (authority::OfflineKind::CreateIfAbsent, Some(_), _) => {
                        authority::DiskState::Unknown
                    }
                };
                authority::is_current(
                    same_world,
                    same_name,
                    auth.draft,
                    authority::Current::Offline {
                        player_absent,
                        version,
                        disk,
                    },
                )
            }
        }
    }

    /// Puts it in the place of the player's last save. The world knows afterwards what the file has,
    /// whatever fails.
    pub fn install<S: Saves>(
        mut self,
        world: &mut World,
        files: &mut S,
    ) -> Result<Installed, NotInstalled<S::Error>> {
        let result = self.0.install(transfer::prepare(world, files, &self));
        let (file, done) = match result {
            Ok(installed) => (InFile::This, Ok(installed)),
            Err(why) => (self.after(&why, files), Err(why)),
        };
        let name = FileName::of(self.save().character.names.name.as_bytes());
        let outcome = match file {
            InFile::Last => Some(authority::Outcome::Unchanged),
            InFile::Unknown => {
                if let Some(name) = &name {
                    world.record_save_uncertain(name);
                }
                Some(authority::Outcome::Uncertain)
            }
            InFile::This => found(world, self.save()).map(|(version, live_revision)| {
                authority::Outcome::Published {
                    version,
                    live_revision,
                }
            }),
        };
        if done.is_err()
            && let Some(outcome) = outcome
        {
            let digest = if file == InFile::This {
                self.to_bytes().ok().as_deref().map(Digest::of)
            } else {
                None
            };
            if let Some(auth) = self.1.authority_mut() {
                auth.after_attempt(outcome, digest);
            }
        }
        if file == InFile::This
            && let Some(name) = name
        {
            files.saved_equipment(&name, &self);
        }
        done.map_err(|why| NotInstalled {
            save: Box::new(self),
            why,
            file,
        })
    }

    /// What the file has after this has failed.
    fn after<S: Saves>(&self, why: &Why<S::Error>, files: &mut S) -> InFile {
        if matches!(why, Why::Interrupted(_)) {
            return InFile::Unknown;
        }
        let Why::Disk(Failed { step, .. }) = why else {
            return InFile::Last;
        };
        match step {
            Step::Create | Step::Write | Step::Flush => InFile::Last,
            // It may have changed its name all the same.
            Step::Swap => {
                let name = FileName::of(self.save().character.names.name.as_bytes());
                match name.map(|name| files.save_of(ToRead(&name))) {
                    Some(Ok(file)) if file == self.to_bytes().ok() => InFile::This,
                    Some(Ok(_)) => InFile::Last,
                    Some(Err(_)) | None => InFile::Unknown,
                }
            }
            Step::FlushFolder => InFile::This,
        }
    }
}

/// The save comes back, for another try.
#[derive(Debug, PartialEq, Eq)]
#[must_use = "the save is only here"]
pub struct NotInstalled<E> {
    pub save: Box<ToWrite>,
    pub why: Why<E>,
    pub file: InFile,
}

/// The first read after an uncertain swap decides whether the file already has the payment.
/// Do this before login, a change at the menu or a further payment could change the file again.
pub fn read(
    world: &mut World,
    name: &Name,
    bytes: &[u8],
) -> Result<crate::save::Reading, crate::save::Damage> {
    let reading = crate::save::read(bytes)?;
    if world.sees_payment(name, reading.save()) {
        found(world, reading.save());
    }
    Ok(reading)
}

/// On entry remember everything left in the file, even if the inn takes it.
/// The file can still say the previous name. Only a successful save puts
/// the new name on the lists.
pub(crate) fn before_rent(world: &mut World, arrival: &Arrival, save: &Save) {
    count_in(world, arrival.body().as_bytes(), save);
}

fn count_in(world: &mut World, name: &[u8], save: &Save) {
    count_items(world, name, save.items.iter().map(|(.., item)| item));
}

/// The complete equipment of one file, with or without its aliases.
pub(super) fn count_items<'a>(
    world: &mut World,
    name: &[u8],
    items: impl IntoIterator<Item = &'a crate::save::Item>,
) {
    world.save_has(name, items.into_iter().map(item::number));
}

/// Their file has this. It was just read, or written.
pub(super) fn found(world: &mut World, is: &Save) -> Option<(FileVersion, Option<u64>)> {
    let raw = is.character.names.name.as_bytes();
    count_in(world, raw, is);
    world.save_says(is);
    FileName::of(raw).map(|name| world.record_save_published(&name))
}

/// The server has read all saves, at its start or because a god wants it: `boot_players`. Nobody else is
/// known then. The character lists are independent of the item counts in `count_items`.
pub fn everybody_is_known(world: &mut World, known: Known) {
    world.saves_say(known);
}

/// Somebody is in the world, and what they have there counts, not their save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plays;

/// Create a brand-new player file only when no file currently exists on disk.
/// If a file already exists or cannot be read under the directory lock, installation is refused.
pub fn create(world: &World, save: Writable) -> Result<ToWrite, Plays> {
    let name = save.save().character.names.name.as_bytes();
    if world.find_player(&Name::saved(name.to_vec())).is_some() {
        return Err(Plays);
    }
    let authority = Authority::create_offline(world, &save);
    Ok(ToWrite::new(
        save,
        Equipment::default().with_authority(authority),
    ))
}

/// Replace an existing offline player file with `replacement`, authorized only if the bytes on
/// disk under the directory lock still match `current`'s read origin.
pub fn replace(world: &World, current: &Writable, replacement: Writable) -> Result<ToWrite, Plays> {
    let name = replacement.save().character.names.name.as_bytes();
    if world.find_player(&Name::saved(name.to_vec())).is_some() {
        return Err(Plays);
    }
    let current_name = FileName::of(current.save().character.names.name.as_bytes());
    let target_name = FileName::of(name);
    let source = if current_name.is_some() && current_name == target_name {
        current.origin()
    } else {
        None
    };
    let authority =
        Authority::offline_with(world, &replacement, authority::OfflineKind::Replace, source);
    Ok(ToWrite::new(
        replacement,
        Equipment::default().with_authority(authority),
    ))
}

/// Write the file as given: creates if absent when prepared for a newcomer (`player::first`), or
/// replaces an existing player file only when its on-disk bytes match the read origin.
pub fn write(world: &World, save: Writable) -> Result<ToWrite, Plays> {
    with_equipment(world, save, Equipment::default())
}

fn with_equipment(world: &World, save: Writable, equipment: Equipment) -> Result<ToWrite, Plays> {
    let name = save.save().character.names.name.as_bytes();
    if world.find_player(&Name::saved(name.to_vec())).is_some() {
        return Err(Plays);
    }
    let authority = Authority::offline(world, &save);
    Ok(ToWrite::new(save, equipment.with_authority(authority)))
}

/// LoadChar before SaveUnplayedChar. The last effect read is first again.
/// Keep the original rent, time and other numbers of someone who never came in.
fn for_an_edit(
    save: &mut Writable,
    make: impl FnMut(&crate::save::Item) -> Item,
) -> (World, CharacterId) {
    let (copy, who) = super::enter::with_their_things(save.save(), make);
    if let Some(player) = copy.character(who) {
        save.keeps_effects(player.causes().effects());
    }
    (copy, who)
}

/// Each carried list, including the contents of a bag, turns once on a full read.
/// No item begins a turn or makes a sound in this temporary copy.
fn edited(world: &World, mut save: Writable) -> Result<ToWrite, Plays> {
    let count = save.save().items.len();
    if count == 0 && save.save().character.effects.0.is_empty() {
        return write(world, save);
    }
    let (copy, who) = for_an_edit(&mut save, item::to_look_at);
    let mut list = Equipment::default();
    let mut lost = 0;
    let packed = super::leave::items(&copy, who, &mut lost, None, &mut list);
    // Keep an old damaged inventory intact if it cannot be repacked whole.
    if let Ok(items) = packed
        && items.len() == count
        && lost == 0
    {
        *save.items_mut() = items;
        return with_equipment(world, save, list);
    }
    write(world, save)
}

/// A password or description changes while nobody plays.
pub fn change(world: &World, mut save: Writable, change: Change<'_>) -> Result<ToWrite, Plays> {
    save.has_changed(change);
    edited(world, save)
}

/// Somebody brings them back from the dead while they are away: what their last death took is in their
/// save again. None if nothing is left of one.
pub(crate) fn undo_the_last_death(
    world: &World,
    mut save: Writable,
) -> Option<Result<ToWrite, Plays>> {
    save.undo_the_last_death().then(|| edited(world, save))
}

/// Whoever is not in the game is to have what the auction owes them: `give_owed`. None if the save has no room
/// for all of it, or if they are in the game. Then it goes to nobody's save, and waits.
pub(crate) fn pay(
    parts: &mut Parts<'_, impl Random>,
    save: Writable,
    lot: LotId,
) -> Option<ToWrite> {
    let due = parts.world.due(lot)?;
    // A rename need not have reached the name inside the file yet.
    let (mut save, _) = save.out_of(due.to);
    let (gold, points) = (due.gold, due.hero_points);
    let items = parts.world.kept_in(Place::Lot(lot));
    let new_items = items.iter().filter(|it| it.is_kept).count();
    let make = |saved: &crate::save::Item| {
        // The whole-file reader has already passed on the item's notices.
        let item = item::unpack(saved, parts, None, &mut Vec::new());
        newcomers::for_the_menu(item, parts)
    };
    let (mut copy, who) = for_an_edit(&mut save, make);
    let world = &mut *parts.world;
    let has = save.save().character.points.gold.max(0).unsigned_abs();
    let (fits, rest) = hand_or_pile(has, gold);
    save.gets(fits, points).then_some(())?;
    let carried = Place::Carried(who);
    if let Some(rest) = rest {
        // Only in the temporary copy. Its source in the live world remains the lot until the save is there.
        let from = Purse::Outside(Outside::Save);
        copy.new_pile(from, rest, carried, parts.random).ok()?;
    }
    let expected = save.take_items().len() + new_items + usize::from(rest.is_some());
    let saved = save.items_mut();
    let mut list = Equipment::default();
    for slot in Slot::ALL {
        let worn = copy.kept_in(Place::Worn(who, slot));
        list.pack(&copy, worn, |_| Holder::Worn(slot), saved, &mut 0)
            .ok()?;
    }
    // obj_to_char puts the new item at the head of the carrying list.
    list.pack(world, items, |_| Holder::Carried, saved, &mut 0)
        .ok()?;
    list.pack(
        &copy,
        copy.kept_in(carried),
        |_| Holder::Carried,
        saved,
        &mut 0,
    )
    .ok()?;
    if saved.len() != expected {
        return None;
    }
    let written = with_equipment(world, save, list).ok()?;
    world.expects_to_see(lot, written.save())?;
    Some(written)
}

/// The file of this player is to go. Nobody else can say so:
///
/// ```compile_fail,E0423
/// use game::player::away::ToDelete;
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let gone = ToDelete(name);
/// ```
#[derive(Debug, PartialEq, Eq)]
#[must_use = "their file has to go"]
pub struct ToDelete(FileName);

impl ToDelete {
    pub fn of(&self) -> &FileName {
        &self.0
    }
}

/// The file of this player is gone, and so they may leave the game without a save:
/// [`Leaver::Deleted`](crate::leaving::Leaver). Nobody else can say so:
///
/// ```compile_fail,E0423
/// use game::player::away::Deleted;
/// # let name = game::save::FileName::of(b"Ann").unwrap();
/// let gone = Deleted(name);
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Deleted(FileName);

impl Deleted {
    pub fn of(&self) -> &FileName {
        &self.0
    }
}

/// The save of a player is deleted: `DelChar` in recept.c. Its items count no more. Whoever plays has
/// to leave: the next save of theirs would bring them back.
///
/// Their letters go before. If they stayed, the next player of this name would get them. If they cannot
/// be deleted, the save stays as well. When something else of theirs cannot be, the save may be gone.
pub fn delete<L: Letters>(
    world: &mut World,
    name: &FileName,
    files: &mut L,
) -> Result<Deleted, L::Error> {
    available::<L>(world, name)?;
    mail::delete_all(world, files, name)?;
    let deleted = files.delete_save(ToDelete(name.clone()));
    if deleted.is_ok() || matches!(files.save_of(ToRead(name)), Ok(None)) {
        world.save_is_gone(name.as_str().as_bytes());
    }
    deleted.map(|()| Deleted(name.clone()))
}
