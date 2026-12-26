//! The auction in the small land of [`telling`](crate::telling), with a disk that fails when a test wants it
//! to. What people read of a sale is compared in the stories of `tests/suite/stories.rs`.

use game::auction::{self, Auctioning};
use game::decay;
use game::player::away;
use game::save::Writable;
use game::session::{Name, Rank, Reader};

use crate::mail::save_of;
use crate::telling::Ours;

impl decay::Fading for Ours<'_> {
    fn removed_from_sale(&mut self, item: game::world::live::ItemId) -> bool {
        auction::vanishes(self, item)
    }
}

/// Nobody is at the menu here.
impl Auctioning for Ours<'_> {
    fn save_of(&mut self, player: &Name) -> Option<Writable> {
        let name = String::from_utf8_lossy(player.as_bytes()).to_lowercase();
        if self.mail.files.unreadable.contains(&save_of(&name)) {
            return None;
        }
        let file = self.mail.files.all.get(&save_of(&name))?;
        let reading = away::read(&mut self.land.world, player, file).ok()?;
        Some(reading.accept_losses().0)
    }

    fn tells_at_the_menu(&mut self, _: &Name, _: impl FnOnce(Reader, Rank) -> Option<Vec<u8>>) {}
}

impl Ours<'_> {
    /// Somebody types `auction` and this.
    pub fn auctions(&mut self, who: usize, argument: &str) {
        auction::auction(self, self.land.characters[who], argument.as_bytes());
    }

    pub fn has_a_round(&mut self) {
        auction::round(self);
    }

    /// They are saved, and leave the game.
    pub fn goes_to_the_menu(&mut self, who: usize) {
        let who = self.land.characters[who];
        let save = game::player::save(&mut self.land.world, who, 0, 0).expect("they have a save");
        let files = &mut self.mail.files;
        let saved = files.save(&mut self.land.world, save.save);
        let gone = self
            .land
            .world
            .extract_saved(who, saved.expect("the disk works"));
        let (_, left) = gone.expect("they are saved");
        assert!(left.followers.is_empty(), "nobody follows them");
    }
}
