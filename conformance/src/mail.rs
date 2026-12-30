//! Letters and saves on the side of `game`, as files in memory, and what people read who ask for
//! letters or send some, in a small land and in the C++ server (`drive/mail.h`).

use std::mem;
use std::path::Path;

use game::last_corpse::Apart;
use game::mail::{self, Done, Letters, Mailing};
use game::player::away::{Saves, ToDelete, ToRead};
use game::player::saving::{IN_THE_GAME, Saving, handing};
use game::player::{self, Saved, ToWrite};
use game::save::{FileName, InFile, Installed};
use game::session::Name;
use game::world::live::{CharacterId, Left, Stale, World};

use crate::commands::hex;
use crate::disk::{Fault, Files, New};
use crate::playable::plain_character;
use crate::telling::{self, Event, Server};

/// The room of whoever is saved while they play: `AUTO_RENT`.
pub const NO_ROOM: i32 = -2;

const MAIL: &str = "mail/";

pub fn letters_of(name: &str) -> String {
    format!("{MAIL}{name}")
}

/// The player's mailbox shares the reservation on their save.
pub(crate) fn save_for_mailbox(path: &str) -> Option<String> {
    path.strip_prefix(MAIL).map(save_of)
}

pub fn save_of(name: &str) -> String {
    format!("save/{name}")
}

impl Files {
    /// What somebody is and has takes the place of their last save, or the log says why it cannot.
    pub fn save(&mut self, world: &mut World, save: ToWrite) -> Result<Installed, InFile> {
        save.install(world, self).map_err(|failed| {
            self.log.push(format!("{:?}", failed.why));
            failed.file
        })
    }
}

/// Somebody has been saved, and has left.
pub struct Gone {
    pub saved: Saved,
    pub left: Left,
}

/// They are saved, to be found in this room, and leave, with a disk on which there is always room.
pub fn leaves(world: &mut World, who: CharacterId, room: i32, now: i64) -> Gone {
    let saved = player::save(world, who, room, now).expect("they have a save");
    let again = player::save(world, who, room, now).expect("they have a save");
    assert_eq!(again, saved, "nothing changes when somebody is saved");
    let installed = Files::default().save(world, again.save).unwrap();
    let (_, left) = world.extract_saved(who, installed).expect("they are saved");
    Gone { saved, left }
}

impl Saves for Files {
    type Error = &'static str;
    type Disk<'a> = New<'a>;

    fn save_of(&mut self, who: ToRead<'_>) -> Result<Option<Vec<u8>>, &'static str> {
        let name = save_of(who.of().as_str());
        self.free_name(&name)?;
        if self.unreadable.contains(&name) {
            return Err("unreadable");
        }
        Ok(self.all.get(&name).cloned())
    }

    fn new_save(&mut self, who: &FileName, _: Apart) -> New<'_> {
        self.new_file(save_of(who.as_str()))
    }

    fn write_corpse_transfer(
        &mut self,
        order: game::last_corpse::transfer::Request<'_>,
    ) -> game::last_corpse::transfer::ResultOf<Self::Error> {
        self.copy_transfer(order)
    }

    fn retire_corpse_transfer(
        &mut self,
        due: game::last_corpse::transfer::Cleanup,
    ) -> game::last_corpse::transfer::Readiness<Self::Error> {
        self.finish_owed(due)
    }

    fn saved_equipment(&mut self, who: &FileName, save: &ToWrite) {
        if let Some(list) = self.all.get_mut(&format!("list/{}", who.as_str())) {
            list.clear();
            save.write_equipment(list).unwrap();
        }
    }

    fn pending_save() -> Self::Error {
        "unconfirmed death"
    }

    fn delete_save(&mut self, gone: ToDelete) -> Result<(), &'static str> {
        self.free_name(&save_of(gone.of().as_str()))?;
        Files::delete(self, &save_of(gone.of().as_str()))
    }

    fn remove_corpse(&mut self, _: &Stale) -> Result<(), &'static str> {
        Files::delete(self, crate::corpse::COPY)
    }
}

/// A name that no player here has yet, for [`whose`]. Letters only, as it is the name of a file.
pub fn unused_name(world: &World) -> String {
    let players = world.characters().filter(|(_, is)| is.is_player()).count();
    let mut name = "Somebody".to_owned();
    for place in [26 * 26, 26, 1] {
        name.push(char::from(b'a' + (players / place % 26) as u8));
    }
    name
}

/// The own body of who is in this save.
pub fn whose(world: &World, save: &ToWrite) -> CharacterId {
    let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
    world.find_player(&name).expect("they play")
}

impl Letters for Files {
    fn read(&mut self, to: &FileName) -> Result<Option<Vec<u8>>, &'static str> {
        let name = letters_of(to.as_str());
        self.free_name(&name)?;
        Ok(self.all.get(&name).cloned())
    }

    fn disk(&mut self, to: &FileName, _: Apart) -> New<'_> {
        self.new_file(letters_of(to.as_str()))
    }

    fn delete(&mut self, letters: Done) -> Result<(), &'static str> {
        self.free_name(&save_of(letters.of().as_str()))?;
        Files::delete(self, &letters_of(letters.of().as_str()))
    }
}

/// The letters of the land of [`telling`](crate::telling), and the saves of its players.
#[derive(Default)]
pub struct Ours {
    pub files: Files,
    /// No save is there for certain, and this is what a login finds of each. See [`Server::has_a_disk`]:
    /// `SaveChar` answers the same whether the new save is there or not (compat/0290).
    pub cannot_save: Option<InFile>,
    /// What an emergency save could take before and after the reservation.
    pub at_collection: Option<(usize, usize)>,
    /// Compare one prepared pair with both ordinary saves in the same scene.
    pub check_pair: bool,
    /// Coins and carried items eligible for the first emergency save.
    pub at_delivery: Option<(i64, usize)>,
    /// A prepared pair still needs recovery when the command would go on.
    pub stop_at_pair: bool,
    pub held: bool,
}

/// What somebody types, or that they come into the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mails {
    Post,
    Receive,
    Check,
    Comes,
}

impl Server {
    /// Somebody with this name has a save, and is not in the game.
    pub fn is_saved_as(&mut self, name: &str) {
        self.0.tell(&format!("saved_as {}", hex(name.as_bytes())));
    }

    pub fn reports_a_failed_post(&mut self, went: bool) {
        self.0.tell(&format!("post_report {}", u8::from(went)));
    }

    pub fn refuses_one_save(&mut self, which: usize) {
        self.0.tell(&format!("refusal_at {which}"));
    }

    /// In this folder are the files of letters.
    pub fn has_letters_in(&mut self, folder: &Path) {
        self.has_boards_in(folder);
    }

    pub fn mails(&mut self, who: usize, does: Mails, argument: &[u8]) -> Vec<Event> {
        let what = match does {
            Mails::Post => "post",
            Mails::Receive => "receive",
            Mails::Check => "check",
            Mails::Comes => "comes",
        };
        self.events(&format!("mails {what} {who} {}", hex(argument)))
    }
}

impl telling::Ours<'_> {
    pub fn is_saved_as(&mut self, name: &str) {
        let save = plain_character(name).encode();
        let file = save_of(&name.to_ascii_lowercase());
        self.mail.files.all.insert(file, save);
    }

    /// Whoever carries it gives it away without a word, and both are saved.
    pub fn gives(&mut self, item: usize, to: usize) -> Vec<Event> {
        let (item, to) = (self.land.items[item], self.land.characters[to]);
        handing(self, |game, hands| hands.give(game, item, to)).expect("they can take it");
        self.happened()
    }

    pub fn mails(&mut self, who: usize, does: Mails, argument: &[u8]) -> Vec<Event> {
        let who = self.land.characters[who];
        match does {
            Mails::Post => mail::sends(self, who, argument),
            Mails::Receive => mail::receives(self, who),
            Mails::Check => mail::checks(self, who, true),
            Mails::Comes => mail::checks(self, who, false),
        }
        self.happened()
    }
}

/// The two exact images of an uninterrupted transfer. The disk with
/// interruptions exercises the original fallback in the same histories.
pub fn paired(
    pair: game::player::saving::handover::Pair,
    world: &mut World,
    files: &mut Files,
) -> Option<game::player::saving::handover::Outcome> {
    use game::player::saving::handover::{Outcome, To};

    let Some(apart) = game::last_corpse::settle(world, files) else {
        return Some(Outcome::Recovering);
    };
    let (sender, to) = pair.files();
    let (target, bytes) = match to {
        To::Hand(body) => (save_of(body.name.as_str()), &body.bytes),
        To::Letters { name, bytes, .. } => (letters_of(name.as_str()), bytes),
    };
    files.all.insert(target, bytes.clone());
    files
        .all
        .insert(save_of(sender.name.as_str()), sender.bytes.clone());
    pair.record_delivery(world, apart);
    Some(Outcome::Written)
}

/// Everybody whose save is written is an [`Event::Saved`].
impl Saving for telling::Ours<'_> {
    fn transfer_pending(&self) -> bool {
        self.mail.held
    }

    fn saves_together(
        &mut self,
        prepare: impl FnOnce(&Self) -> Option<game::player::saving::handover::Pair>,
    ) -> Option<game::player::saving::handover::Outcome> {
        if !self.mail.check_pair {
            return None;
        }
        let pair = prepare(self)?;
        self.mail.check_pair = false;
        if self.mail.stop_at_pair {
            self.mail.held = true;
            return Some(game::player::saving::handover::Outcome::Recovering);
        }
        let sender = self.land.number(pair.files().0.who);
        let done = paired(pair, &mut self.land.world, &mut self.mail.files);
        let carried = &self.wares()[sender];
        self.mail.at_delivery = Some((carried.0, carried.1.len()));
        done
    }

    fn keeps(&mut self, save: ToWrite) -> Result<Installed, InFile> {
        let Ours {
            files, cannot_save, ..
        } = &mut self.mail;
        let name = Name::saved(save.save().character.names.name.as_bytes().to_vec());
        // Nobody reads of the save of somebody who does not play.
        let who = self.land.world.find_player(&name);
        let here = save.save().character.room != IN_THE_GAME;
        // The same disk has room for a save when it has none for a letter, or the other way round.
        let was_full = mem::replace(&mut files.is_full, *cannot_save == Some(InFile::Last));
        let fault = files.fault.clone();
        if *cannot_save == Some(InFile::This) {
            files.fault = Some(Fault::IsNotFlushed("save/".to_owned()));
        }
        let installed = files.save(&mut self.land.world, save);
        (files.is_full, files.fault) = (was_full, fault);
        // told_write records a write only if it got that far. The
        // directory flush comes later and can still fail.
        if let Some(who) = who
            && cannot_save.is_none()
            && matches!(installed, Ok(_) | Err(InFile::This))
        {
            self.events.push(Event::Saved(self.land.number(who), here));
        }
        installed
    }
}

impl game::player::readings::Reports for telling::Ours<'_> {
    fn records(&self, _: game::player::readings::Entry<'_>) {}
}

/// In memory a refused unlink has no effect, and a completed one cannot
/// come back. The disk adapter has a durable receipt for the latter.
pub fn collect_letters<G: Mailing>(
    game: &mut G,
    request: mail::Collection,
    files: impl FnOnce(&mut G) -> &mut Files,
) -> mail::Delivery {
    use mail::Delivery::{HandedOver, Waiting};
    use rules::install::RemovalError;

    let receipt = request.save(game);
    let Some(done) = receipt.installed() else {
        receipt.take_back(game.world_mut());
        return Waiting;
    };
    let to = done.of();
    let result = files(game).delete_step(&letters_of(to.as_str()));
    if let Err(why) = result {
        let gone = matches!(&why, RemovalError::AfterUnlink(_));
        mail::not_removed(game, to, &why.cause());
        if !gone {
            receipt.take_back(game.world_mut());
            return Waiting;
        }
    }
    HandedOver
}

impl Mailing for telling::Ours<'_> {
    fn hands_out_mail(&mut self, collection: mail::Collection) -> mail::Delivery {
        let owner = collection.owner(&self.land.world);
        let before = self.land.world.carried_count(owner);
        let result = collect_letters(self, collection, |game| &mut game.mail.files);
        self.mail.at_collection = Some((before, self.land.world.carried_count(owner)));
        result
    }

    fn letters(&mut self) -> impl Letters {
        &mut self.mail.files
    }
}
