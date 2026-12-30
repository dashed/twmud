//! Who may write over the file of a player.

use std::mem;

use super::{Digest, Items, LongText, Note, Private, Reading, Save, ShortText, TooLong};
use crate::session::{Change, Name};

/// A save that may be written over the last one: nothing of that was lost without a word.
///
/// Whether it can be written is not asked here. The types of `savefile` see to that: whatever is in
/// a [`Save`] is read from its file as it was.
///
/// Nothing else becomes the bytes of a file, and there are four ways to it: a [`Reading`] that is
/// [exact](Reading::exact), one whose [losses are accepted](Reading::accept_losses), a player in
/// the world, who came into it with one ([`player::save`](crate::player::save)), and somebody new,
/// who has no save yet ([`player::first`](crate::player::first())). So whoever has
/// read a damaged file cannot write what is left of it without the notes in their hands. The world
/// has to count it as well, before there are bytes: see [`away::write`](crate::player::away::write).
///
/// ```
/// use game::player::{ToWrite, away};
/// use game::save::{Note, read};
/// use game::world::live::World;
///
/// /// What can go into the file in place of this, and what is lost by that.
/// fn mended(world: &mut World, file: &[u8]) -> Option<(ToWrite, Vec<Note>)> {
///     let (save, lost) = read(file).ok()?.accept_losses();
///     Some((away::write(world, save).ok()?, lost))
/// }
/// ```
///
/// There is no copy of one, and [`player::enter`](crate::player::enter) takes it away: while somebody
/// plays, the world has all that there is of them, and nobody an old save to write over it.
///
/// ```compile_fail,E0423
/// # let reading = game::save::read(&[]).unwrap();
/// let save = game::save::Writable(reading.save().clone());
/// ```
///
/// ```compile_fail,E0425
/// # let reading = game::save::read(&[]).unwrap();
/// game::save::write(reading.save());
/// ```
///
/// ```compile_fail,E0599
/// # let save = game::save::read(&[]).unwrap().exact().unwrap();
/// let another = save.clone();
/// ```
#[derive(Debug)]
pub struct Writable(Save, Option<Digest>);

impl PartialEq for Writable {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Writable {}

impl Writable {
    /// All that the world has of somebody who came into it with their whole save, or all that
    /// there is of somebody new.
    pub(crate) fn of_the_world(save: Save) -> Writable {
        Writable(save, None)
    }

    pub(crate) fn origin(&self) -> Option<Digest> {
        self.1
    }

    pub fn save(&self) -> &Save {
        &self.0
    }

    /// They are gone from the save: the inn has sold them, because the rent was not paid.
    #[must_use = "nobody else has these items"]
    pub fn take_items(&mut self) -> Items {
        mem::take(&mut self.0.items)
    }

    /// So much is left of their money when the rent is paid.
    pub(crate) fn has_money(&mut self, gold: i32, bank: i32) {
        let points = &mut self.0.character.points;
        (points.gold, points.bank) = (gold, bank);
    }

    /// They get so many coins into their hands, and these points of a hero. False, and nothing changes, if there
    /// is no room for so many coins.
    pub(crate) fn gets(&mut self, coins: u32, hero_points: i32) -> bool {
        let points = &mut self.0.character.points;
        let has_room = points.gold.max(0).checked_add_unsigned(coins);
        if let Some(gold) = has_room {
            points.gold = gold;
            points.hero = points.hero.saturating_add(hero_points);
        }
        has_room.is_some()
    }

    /// What remains of their effects after the whole save was read.
    pub(crate) fn keeps_effects(&mut self, spells: &crate::effects::Effects) {
        self.0.character.effects.0 = crate::effects::saved::in_save(spells);
    }

    /// Their equipment and inventory in the order of the new save.
    pub(crate) fn items_mut(&mut self) -> &mut Items {
        &mut self.0.items
    }

    /// Their player is back. A mortal is unseen only while nobody plays them.
    pub(crate) fn is_back(&mut self) {
        let is = &mut self.0.character;
        if is.trust == 0 {
            is.invisible = 0;
        }
    }

    /// What the last death took is theirs again, once: as
    /// [`World::undo_the_last_death`](crate::world::live::World::undo_the_last_death) has it for
    /// whoever plays.
    pub(crate) fn undo_the_last_death(&mut self) -> bool {
        let is = &mut self.0.character;
        crate::world::live::life::undo_in_save(
            &mut is.death,
            &mut is.points.experience,
            &mut is.levels.now,
        )
    }

    /// What somebody has changed at the menu.
    pub(crate) fn has_changed(&mut self, change: Change<'_>) {
        let is = &mut self.0.character;
        match change {
            Change::Password(hash) => is.password = Private(ShortText::cut(hash.as_bytes()).0),
            Change::Description(text) => is.names.description = LongText::cut(text).0,
        }
    }

    /// The save of `whose` file it was read from. If there was another name in it, that comes back
    /// too, for a log: a player got a new name and was not saved after that, somebody copied the
    /// file, or the name is damaged.
    ///
    /// The name inside is never asked whose the save is. The next one would take the place of
    /// somebody else's.
    pub fn out_of(mut self, whose: &Name) -> (Writable, Option<LongText>) {
        let Some(name) = Self::replacement_name(self.0.character.names.name.as_bytes(), whose)
        else {
            return (self, None);
        };
        let names = &mut self.0.character.names;
        names.short_description = name.clone();
        let other = mem::replace(&mut names.name, name);
        (self, Some(other))
    }

    /// The replacement name, if the file had another. The second read of a login already
    /// has this name from the first.
    pub(crate) fn replacement_name(inside: &[u8], whose: &Name) -> Option<LongText> {
        whose
            .replacement_for(inside)
            .map(|name| LongText::cut(name.as_bytes()).0)
    }

    /// See [`ToWrite::to_bytes`](crate::player::ToWrite::to_bytes).
    #[expect(clippy::disallowed_methods, reason = "this is the door")]
    pub(crate) fn to_bytes(&self) -> Result<Vec<u8>, TooLong> {
        savefile::write(&self.0)
    }
}

impl Reading {
    /// The save, if writing it gives the same file again. Else the reading comes back, with its
    /// notes.
    pub fn exact(self) -> Result<Writable, Box<Reading>> {
        if self.is_exact() {
            Ok(Writable(self.save, Some(self.origin)))
        } else {
            Err(Box::new(self))
        }
    }

    /// The save as it was mended, for whoever has decided that the file may go. The notes say what
    /// goes with it: they are for a log, or for whoever has to be asked.
    #[must_use = "the notes say what is lost"]
    pub fn accept_losses(self) -> (Writable, Vec<Note>) {
        (Writable(self.save, Some(self.origin)), self.notes)
    }
}
