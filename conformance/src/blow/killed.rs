//! What comes of a killing: what `game::fight` asks of the rest of the game when somebody has killed
//! somebody.

use game::channels::Listening;
use game::fight::{self, Killing, Loot, Moment};
use game::moment::WhileDying;
use game::telling::{Act, Telling, To};
use game::world::live::{CharacterId, ItemId, Place, Settled, Things};

use super::{Flight, Ours};
use crate::combat::Event;

impl Ours<'_> {
    /// Only a monster can, and only by its own last words. A player has no program for their death.
    fn vanishes(&mut self, death: &Settled) {
        if let Ok((_, left)) = self.world.vanish(death, Things::Go) {
            fight::stop_all(self, left.ends);
        }
    }

    /// None are -1 in the driver.
    fn number_if_there(&self, who: CharacterId) -> i64 {
        match self.world.character(who) {
            Some(_) => self.number(who),
            None => -1,
        }
    }

    fn told(&mut self, how: &str, who: Option<CharacterId>, text: &[u8]) {
        let who = who.map(|who| self.place(who));
        let text = std::str::from_utf8(text).unwrap().to_owned();
        let event = Event::Told(how.to_owned(), who, text);
        self.random.events.push(event);
    }
}

impl Killing for Ours<'_> {
    // The combat driver runs no program that stands the victim up.
    fn act_during(&mut self, _: &WhileDying<'_>, act: &Act<'_>, to: To) {
        self.act(act, to);
    }

    fn runs(&mut self, moment: Moment, during: &WhileDying<'_>, killer: CharacterId) {
        let death = during.death;
        let dead = death.who();
        let (name, who, other) = match moment {
            Moment::Kills => ("kill2", killer, dead),
            Moment::Dies => ("death1", dead, killer),
            Moment::DiesByScript => ("death2", dead, killer),
        };
        let about = [who, other].map(|who| self.number_if_there(who));
        self.part(name, about.to_vec());
        if self.world.character(who).is_none() {
            return;
        }
        let does = self.setting.people[self.place(who)].habits.does[5 + moment as usize];
        let goes = match does {
            Flight::Leaves => who,
            Flight::OtherLeaves => other,
            comes => return self.comes(who, comes),
        };
        if goes == dead {
            if who == dead {
                self.vanishes(death);
            }
        } else if self.world.character(goes).is_some() {
            self.leaves(goes);
        }
    }

    // Whether anybody asks for a program that does nothing, the driver does not see.
    fn is_taken_off(&mut self, item: ItemId, during: &WhileDying<'_>) {
        let by = during.death.who();
        let what = self.items.iter().position(|one| *one == item).unwrap();
        if self
            .setting
            .things
            .get(what)
            .is_some_and(|thing| thing.falls)
        {
            self.part("falls", vec![self.number(by), what.try_into().unwrap()]);
            let room = self.world.room_of(by).unwrap();
            let _: Place = self.world.put(item, Place::Room(room)).unwrap();
        }
    }

    // What they get is compared where things are: `telling::carrying`.
    fn takes_out_of(&mut self, who: CharacterId, what: Loot, remains: ItemId) {
        let what: &[u8] = match what {
            Loot::Everything => b"all ",
            Loot::Gold => b"all.gold-coins ",
        };
        let of = &self.world.item(remains).expect("it is new").name;
        let text = [what, of.as_bytes()].concat();
        self.told("get", Some(who), &text);
    }

    fn notes_a_killing(&mut self, text: &[u8]) {
        self.told("log_kill", None, text);
    }
}

impl Listening for Ours<'_> {
    fn has_quests(&self) -> bool {
        unreachable!("only a command asks this")
    }

    fn set_quests(&mut self, _: bool) {
        unreachable!("only a command does this")
    }
}

/// Of the driver: texts that are for no reader.
pub(super) const TOLD: [&str; 2] = ["get", "log_kill"];

/// Of the driver: what it says of a killing besides, for other tests.
pub(super) const FOR_OTHERS: [&str; 2] = ["killed", "experience"];
