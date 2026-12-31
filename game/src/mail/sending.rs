//! Somebody sends something: `do_mail_send`.

use crate::channels::log::{all_gods_read, not_written, the_file_has};
use rules::install::{Step, install};
use rules::position::Position;

use super::{Letters, Mailing, Waiting, file, log_half_a_letter, short, waiting};
use crate::carrying::may_use;
use crate::commands::first_that_counts;
use crate::find::unseen::{self, real_names};
use crate::find::{self, Things, Wanted};
use crate::last_corpse::settle_for_a_letter;
use crate::player::away::delivery_address;
use crate::player::item::to_save;
use crate::player::saving::handover::{Outcome, Pair};
use crate::player::saving::{Owner, handing_outcome, write_both};
use crate::save::FileName;
use crate::sight::is_immortal;
use crate::sounds::silence;
use crate::telling::{Act, Telling, To};
use crate::world::code::{Coded, ItemKind};
use crate::world::flags::ItemFlags;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Item, ItemId, Place, World};

/// Of the highest class, for whoever sends something: `MAIL_LEVEL`.
const LEAST_LEVEL: u8 = 10;
/// `MAIL_PRICE`
const PRICE: u32 = 500;
/// `MAX_VALUE`
const MOST_COST: i32 = 7500;
/// `MAX_WEIGHT`
const MOST_WEIGHT: i32 = 30;
/// `MAX_MAIL_PER_PLAYER`
const MOST_LETTERS: usize = 5;

/// Somebody wants to send something that they carry to somebody else, who is a player.
pub fn sends(game: &mut impl Mailing, who: CharacterId, argument: &[u8]) {
    let (thing, behind) = first_that_counts(argument);
    let (name, _) = first_that_counts(behind);
    if thing.is_empty() || name.is_empty() {
        return game.tell(who, "Huh? The command is SEND object TO player.\n\r");
    }
    let Some(is) = game.world().character(who) else {
        return;
    };
    let rank = game.world().rank(who);
    let is_god = is_immortal(is, &rank);
    if is.life().level() < LEAST_LEVEL && rank.trust == 0 {
        let text = "Sorry, you're not high enough level to send mail (yet).\n\r";
        return game.tell(who, text);
    }
    let Some(item) = find::item(game, who, Wanted::read(&thing), Things::Carried) else {
        return game.tell(
            who,
            &[b"Hmmmm, you have no ", &thing[..], b".\n\r"].concat(),
        );
    };
    let there = unseen::player(game.world(), &name);
    let to = FileName::of(&name);
    if there.is_none() && !to.as_ref().is_some_and(|to| delivery_address(game, to)) {
        let text = [
            b"Hey... who are you trying to kid... ",
            &name[..],
            b" doesn't exist.\n\r",
        ];
        return game.tell(who, &text.concat());
    }
    if let Err(why) = may_be_sent(game.world(), item, is_god) {
        game.tell(who, why.text());
        if why == Refused::Valuable {
            let sender = real_names(game.world(), who);
            let recipient = there.map_or(&name[..], |to| real_names(game.world(), to));
            let line = [sender, b" tried to mail ", &thing, b" to ", recipient, b"."];
            let line = line.concat();
            the_file_has(game, &line);
        }
        return;
    }
    if let Some(silence) = silence(game, who) {
        game.tell(who, silence.text());
        return game.tell(who, "You can't do that in a silence zone!\n\r");
    }
    let gold = game.world().gold_in(Purse::Hand(who));
    if gold.unwrap_or_default() < PRICE.into() {
        return game.tell(
            who,
            "The TWex delivery elf snoops in your wallet and falls to the floor,\n\r\
             laughing.  You don't have enough money!\n\r",
        );
    }
    if let Some(there) = there {
        if there == who {
            let text = "Why would you want to mail something to yourself?\n\r";
            return game.tell(who, text);
        }
        let can_take = can_take(game, who, there, item);
        if !may_use(game, there, item) {
            let text = [
                b"Sorry ",
                &thing[..],
                b" is WAY to powerful for ",
                &name,
                b" to receive\n\r",
            ];
            return game.tell(who, &text.concat());
        }
        if can_take {
            return hands_over(game, who, there, item);
        }
    }
    // Of a player who is there this is None only if no file can have their name.
    if let Some(to) = to {
        stores(game, who, there, item, &to, is_god);
    }
}

/// Why the elf does not take something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    Valuable,
    /// It has a price below 0, as a corpse has, or no inn takes it.
    Odd,
    Cursed,
    Container,
    /// It is no container, but there is something in it. A letter has one item.
    HoldsSomething,
    Heavy,
}

impl Refused {
    fn text(self) -> &'static str {
        match self {
            Refused::Valuable => "Sorry, that item is way to valuable to trust TWex with.\n\r",
            Refused::Odd => "Sorry, I cannot deliver that for you.\n\r",
            Refused::Cursed => {
                "Sure... I'll just bet you want me to deliver a CURSED item for you\n\r"
            }
            Refused::Container => "Sorry, I cannot mail a container for you.\n\r",
            Refused::HoldsSomething => {
                "Sorry, there is something in that, and I can mail only one thing at a time.\n\r"
            }
            Refused::Heavy => {
                "The little TWex delivery elf tries to pick up your package,\n\r\
                 but its way to heavy.  It frowns at you and disappears in a puff of smoke.\n\r"
            }
        }
    }
}

fn may_be_sent(world: &World, item: ItemId, by_god: bool) -> Result<(), Refused> {
    let Some(is) = world.item(item) else {
        return Err(Refused::Odd);
    };
    let holds = world.items_in(Place::Inside(item)).next().is_some();
    let refused = [
        (is.cost > MOST_COST && !by_god, Refused::Valuable),
        (is.cost < 0, Refused::Odd),
        (is.flags.has(ItemFlags::NODROP) && !by_god, Refused::Cursed),
        (is_container(is), Refused::Container),
        (holds, Refused::HoldsSomething),
        (!is.is_kept(), Refused::Odd),
        (world.weight(item) > MOST_WEIGHT, Refused::Heavy),
    ];
    let why = refused.into_iter().find(|(is_so, _)| *is_so);
    why.map_or(Ok(()), |(_, why)| Err(why))
}

fn is_container(item: &Item) -> bool {
    item.kind.known() == Some(ItemKind::Container)
}

/// Whether somebody who is there can take it now. Otherwise it waits for them.
fn can_take(game: &mut impl Mailing, from: CharacterId, to: CharacterId, item: ItemId) -> bool {
    let Some(is) = game.world().character(to) else {
        return false;
    };
    let position = is.life().position();
    let is_liquid = game.world().is_a_pool(to);
    let is_busy = position == Position::Fighting.into()
        || position.number() < Coded::from(Position::Sleeping).number();
    if is_busy {
        game.tell(
            from,
            "Hmmm... I don't think now is such a good time to deliver that.\n\r\
             I'll just put it in storage for now.\n\r",
        );
    }
    let world = game.world();
    let has_a_hand = world.carried_count(to) < world.most_things(to).unwrap_or_default();
    let weight = world.weight(item).saturating_add(world.carried_weight(to));
    let can_carry = weight <= world.most_weight(to).unwrap_or_default();
    has_a_hand && !is_busy && !is_liquid && can_carry && silence(game, to).is_none()
}

/// They have it at once.
fn hands_over(game: &mut impl Mailing, who: CharacterId, to: CharacterId, item: ItemId) {
    let name = short(game.world(), item);
    let paired = game.is_paired();
    let (moved, outcome) = handing_outcome(game, |game, hands| {
        let moved = hands.give(game, item, to).is_ok();
        if moved {
            pays(game.world_mut(), who);
            if !paired {
                tells_of_the_elf(game, who, to, item, &name);
            }
        }
        moved
    });
    if !moved || outcome == Outcome::Refused {
        if moved {
            refunds(game.world_mut(), who);
        }
        if paired {
            game.tell(who, "Sorry, I am unable to store mail at this time.\n\r");
        }
        return;
    }
    if outcome == Outcome::Recovering {
        return;
    }
    if paired {
        tells_of_the_elf(game, who, to, item, &name);
    }
    let world = game.world();
    let sender = real_names(world, who);
    let level = format!("({}) SENDS ", world.level_of(who));
    let recipient = real_names(world, to);
    let mut line = [
        sender,
        level.as_bytes(),
        &name,
        b" to ",
        recipient,
        b" ONLINE.",
    ]
    .concat();
    line.truncate(4095); // mail.c's MAX_STRING_LENGTH, less a zero
    the_file_has(game, &line);
}

fn tells_of_the_elf(
    game: &mut impl Mailing,
    who: CharacterId,
    to: CharacterId,
    item: ItemId,
    name: &[u8],
) {
    game.tell(
        who,
        "You summon the TWex delivery elf who appears in a screech of dust\n\r",
    );
    let price = format!(" and {PRICE} coins.\n\r");
    game.tell(who, &[b"You give her ", name, price.as_bytes()].concat());
    game.tell(who, "She smiles and vanishes.\n\r");
    let act = Act::new("$n mails $p to $N.", who).with(item).towards(to);
    game.act(&act.hidden(), To::Room);
    let act = Act::new("$n receives $p from $N.", to)
        .with(item)
        .towards(who);
    game.act(&act.hidden(), To::Room);
    game.tell(
        to,
        "With a poof, the TWex delivery elf appears out of nowhere\n\r",
    );
    let act = Act::new("The elf smiles and hands you $p from $n.", who)
        .with(item)
        .towards(to);
    game.act(&act, To::Other);
    let text = "Sighing at its workload and pay scale, the elf wanders off.\n\r";
    game.tell(to, text);
}

/// It is in a letter from now on, and nowhere else. If it cannot be, whoever sends it has it still, and
/// reads so.
fn stores(
    game: &mut impl Mailing,
    who: CharacterId,
    there: Option<CharacterId>,
    item: ItemId,
    to: &FileName,
    by_god: bool,
) {
    let waits = waiting(game, to, to.as_str().as_bytes());
    let has_enough = |waits: &Waiting| waits.count >= MOST_LETTERS;
    if waits.as_ref().is_ok_and(has_enough) && !by_god {
        let text = "Sorry, I think that player has enough waiting for him...\n\r";
        return game.tell(who, text);
    }
    let name = short(game.world(), item);
    let posted = waits.map_or(Outcome::Refused, |waits| {
        let letter = Letter {
            who,
            item,
            to,
            waits,
        };
        write_both(game, &who, &letter)
    });
    if posted == Outcome::Recovering {
        return;
    }
    if posted == Outcome::Refused {
        let world = game.world();
        let sender = real_names(world, who);
        let last = format!("({}) to {}", world.level_of(who), to.as_str());
        let line = [b"ERROR UNABLE TO write_mail from ", sender, last.as_bytes()].concat();
        the_file_has(game, &line);
        game.tell(who, "Sorry, I am unable to store mail at this time.\n\r");
        // Whoever gets something back has it before all others.
        let _is_there = game.world_mut().put(item, Place::Carried(who));
        return;
    }
    let first = format!(
        "The TWex delivery elf drops out of the sky and smiles.\n\r\
         You give her {PRICE} coins, and a "
    );
    let last = b".\n\rShe smiles and melts into the earth.\n\r";
    game.tell(who, &[first.as_bytes(), &name, last].concat());
    if let Some(there) = there {
        game.tell(there, "You have a package waiting in storage.\n\r");
    }
    // Only stat_log reports a stored letter, and statistics are off.
}

/// The letters of somebody, which get one more with what somebody else has now.
struct Letter<'a> {
    who: CharacterId,
    item: ItemId,
    to: &'a FileName,
    waits: Waiting,
}

impl Letter<'_> {
    fn image(&self, game: &impl Mailing) -> Option<Result<Vec<u8>, crate::save::TooLong>> {
        let world = game.world();
        let (is, _) = to_save(world, self.item)?;
        Some(file::add(
            self.waits.whole(),
            real_names(world, self.who),
            self.to.as_str().as_bytes(),
            game.now().0,
            &is,
        ))
    }

    fn posted(&self, game: &mut impl Mailing) {
        if self.waits.has_half {
            log_half_a_letter(game, self.to);
        }
    }
}

impl<G: Mailing> Owner<G> for Letter<'_> {
    fn paired_with(&self, game: &mut G, from: CharacterId) -> Option<Outcome> {
        if from != self.who {
            return None;
        }
        let result = game.saves_together(|game| {
            let bytes = self.image(game)?.ok()?;
            Pair::with_posted_item(game, from, self.item, PRICE, self.to, bytes)
        })?;
        if result == Outcome::Written {
            self.posted(game);
        }
        Some(result)
    }

    /// Once it is in the letter, whoever sent it has it no more, and has paid.
    fn is_written(&self, game: &mut G) -> bool {
        let Some(file) = self.image(game) else {
            return false;
        };
        let Ok(file) = file else {
            let name = self.to.as_str();
            let line = format!("ERROR - a letter for {name} would be too long");
            the_file_has(game, &line);
            return false;
        };
        let Some(apart) = settle_for_a_letter(game) else {
            return false;
        };
        let written = install(&mut game.letters().disk(self.to, apart), &file);
        if let Err(failed) = written {
            all_gods_read(game, &not_written(super::file_name(self.to), &failed));
            // After a successful swap the letter already has the item.
            if failed.step != Step::FlushFolder {
                return false;
            }
        }
        sent(game.world_mut(), self.who, self.item, self.to);
        self.posted(game);
        true
    }

    fn keeps_it(&self, _: &G) -> bool {
        true
    }

    fn name(&self, _: &G) -> Vec<u8> {
        [b"the letters of ", self.to.as_str().as_bytes()].concat()
    }
}

/// Only a confirmed post spends the coins and removes the parcel.
pub(crate) fn sent(world: &mut World, who: CharacterId, item: ItemId, to: &FileName) {
    pays(world, who);
    if let Some(sent) = world.remove_item(item) {
        world.letter_counts(to.as_str().as_bytes(), &sent);
    }
}

/// The elf has it, and nobody else will ever.
fn pays(world: &mut World, who: CharacterId) {
    let (from, to) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
    // They had it when they asked her, and nothing has happened since.
    let _paid = world.pay(from, to, PRICE);
}

/// Gives the postage back when an online delivery is refused before committing.
fn refunds(world: &mut World, who: CharacterId) {
    let (from, to) = (Purse::Outside(Outside::Spent), Purse::Hand(who));
    let _refunded = world.pay(from, to, PRICE);
}
