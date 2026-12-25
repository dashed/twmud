//! What comes of a killing: what `game::fight` asks of the rest of the game when somebody has killed
//! somebody.

use game::channels::Listening;
use game::fight::{self, Killing, Loot, Moment};
use game::learning;
use game::world::live::{CharacterId, ItemId, Settled, Things};

use super::{Flight, Ours};
use crate::combat::Event;

impl Ours<'_> {
    /// Only a monster can, and a player has no program for their death.
    fn vanishes(&mut self, death: &Settled) {
        if let Ok((_, left)) = self.world.vanish(death, Things::Go) {
            for attacker in left.attackers {
                fight::stop(self, attacker);
            }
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
    fn runs(&mut self, moment: Moment, death: &Settled, killer: CharacterId) {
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
            self.vanishes(death);
        } else if self.world.character(goes).is_some() {
            self.leaves(goes);
        }
    }

    // Nothing here has a program, and the driver does not see whether anybody asks for one.
    fn is_taken_off(&mut self, item: ItemId, by: CharacterId) {
        assert!(self.world.item(item).is_some() && self.world.character(by).is_some());
    }

    // Whether they can is for the command that takes something, which is not in Rust yet.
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

impl learning::Scene for Ours<'_> {
    fn saves(&mut self, who: CharacterId) {
        let alignment = self.world.character(who).unwrap().traits().alignment;
        self.part("autosave", vec![self.number(who), alignment.into()]);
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
