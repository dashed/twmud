//! The two armor menders, RepairGuy in spec_mobs.c. Everything that they look at stays where it is.

use crate::commands::{CommandNumber, GIVE, first_that_counts};
use crate::find::{self, Each, People, Wanted};
use crate::sounds::is_deaf;
use crate::telling::{Act, Phrase, Stage, Telling, To};
use crate::world::code::ItemKind;
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, ItemId};

#[cfg(kani)]
mod proofs;

/// A gift to anyone else is for the usual command to deal with.
pub fn command(
    scene: &mut impl Stage,
    mender: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if command != GIVE || !scene.world().is_awake(mender) {
        return false;
    }
    let (what, rest) = first_that_counts(argument);
    let (whom, _) = first_that_counts(rest);
    if what.is_empty()
        || whom.is_empty()
        || find::person(scene, who, Wanted::read(&whom), People::Here) != Some(mender)
    {
        return false;
    }
    let mut each = Each::kept(scene.world(), who, &what);
    while let Some(item) = each.next(scene) {
        looks_at(scene, mender, who, item);
    }
    if each.is_short() {
        scene.tell(who, "You don't have that item.\n\r");
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Other,
    WornOut,
    Fine,
    Mend { price: Price, to: i32 },
}

/// A mender gives one rate for all missing points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Price {
    rate: i32,
    points: i32,
    twice: bool,
}

impl Price {
    fn coins(self) -> u32 {
        Self::charge(self.rate.wrapping_mul(self.points), self.twice)
    }

    fn charge(single: i32, twice: bool) -> u32 {
        let price = if twice {
            single.wrapping_mul(2)
        } else {
            single
        };
        price.max(0) as u32
    }
}

/// Each missing point costs the same, down to whole coins. Only the better mender restores all
/// protection. The other sets a new limit at the average of what it was and what is left.
fn offer(
    level: u8,
    armor: bool,
    value: impl std::ops::Div<i32, Output = i32>,
    [now, limit, ..]: [i32; 4],
) -> Offer {
    if !armor {
        return Offer::Other;
    }
    if limit <= 0 {
        return Offer::WornOut;
    }
    if now >= limit {
        return Offer::Fine;
    }
    mend(level, value / limit, now, limit)
}

fn mend(level: u8, rate: i32, now: i32, limit: i32) -> Offer {
    let price = Price {
        rate,
        points: limit.wrapping_sub(now),
        twice: level > 25,
    };
    let to = if price.twice {
        limit
    } else {
        now.max(now.wrapping_add(limit) / 2)
    };
    Offer::Mend { price, to }
}

fn looks_at(scene: &mut impl Stage, mender: CharacterId, who: CharacterId, item: ItemId) {
    let world = scene.world();
    let (Some(is), Some(piece)) = (world.character(mender), world.item(item)) else {
        return;
    };
    let armor = piece.kind.known() == Some(ItemKind::Armor);
    let offer = offer(is.life().level(), armor, piece.cost, piece.values);
    let quiet = is_deaf(world, who);
    let act = |text| Act::new(text, who).towards(mender).hidden();
    scene.act(&act("You give $p to $N.").with(item), To::Actor);
    scene.act(&act("$N looks at $p.").with(item), To::Actor);

    const SHAKES: &str = "$N shakes $S head.\n\r";
    match offer {
        Offer::Other | Offer::WornOut if quiet => {
            scene.act(&act(SHAKES), To::Room);
            scene.act(&act(SHAKES), To::Actor);
        }
        Offer::Other => scene.act(&act("$N says 'That isn't armor.'"), To::Actor),
        Offer::WornOut => {
            let says = act("$N says 'I can't fix that...'");
            scene.act(&says, To::Actor);
            scene.act(&says, To::Room);
        }
        Offer::Fine => {
            let says = act(if quiet {
                "$N shrugs."
            } else {
                "$N says 'Your armor looks fine to me.'"
            });
            scene.act(&says, To::Room);
            scene.act(&says, To::Actor);
        }
        Offer::Mend { price, to } => {
            let price = price.coins();
            let (hand, gone) = (Purse::Hand(who), Purse::Outside(Outside::Spent));
            if scene.world_mut().pay(hand, gone, price).is_err() {
                let says = if quiet {
                    SHAKES
                } else {
                    "$N says 'I'm sorry, you don't have enough money.'"
                };
                scene.act(&act(says), To::Actor);
            } else {
                let paid = Phrase::from("You give $N ")
                    .words(price.to_string().as_bytes())
                    .then(" coins.");
                scene.act(&Act::new(paid, who).towards(mender).hidden(), To::Actor);
                scene.act(&act("$n gives some money to $N.").with(item), To::Room);
                scene.act(&act("$N fiddles with $p.").with(item), To::Actor);
                if let Some(piece) = scene.world_mut().item_mut(item) {
                    piece.values[0] = to;
                    piece.values[1] = to;
                }
                if quiet {
                    scene.act(&act("$N smiles broadly."), To::Actor);
                } else {
                    let says = act("$N says 'All fixed.'");
                    scene.act(&says, To::Room);
                    scene.act(&says, To::Actor);
                }
            }
        }
    }
    scene.act(&act("$N gives you $p.").with(item), To::Actor);
}
