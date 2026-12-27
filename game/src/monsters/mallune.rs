//! Mallune's avatar in spec_mobs.c. One of each of the things she wants buys one mantle.

use crate::commands::{CommandNumber, GIVE, first_that_counts};
use crate::find::{self, Things, Wanted};
use crate::newcomers::{self, Finish, Making};
use crate::telling::{Act, Telling, To};
use crate::world::live::{CharacterId, Place};
use crate::world::number::ItemNumber;

const COMB: ItemNumber = ItemNumber(18504);
const MIRROR: ItemNumber = ItemNumber(18507);
const BOOK: ItemNumber = ItemNumber(18522);
const MANTLE: ItemNumber = ItemNumber(18510);

/// The avatar takes every give in the room. Whom the giver names makes no difference.
pub fn command(
    game: &mut impl Making,
    avatar: CharacterId,
    who: CharacterId,
    command: CommandNumber,
    argument: &[u8],
) -> bool {
    if command != GIVE {
        return false;
    }

    let says = |text: &'static str| Act::new(text, who).towards(avatar).hidden();
    let (word, _) = first_that_counts(argument);
    let offered = find::item(game, who, Wanted::read(&word), Things::Carried);
    let world = game.world();
    let Some(item) = offered.and_then(|id| world.item(id)) else {
        game.tell(who, "You do not have that item.");
        return true;
    };
    if item.number() != COMB {
        game.act(&says("$N says 'I don't want that, you keep it."), To::Actor);
        return true;
    }

    // The offered comb must be visible. The first of each kind is taken, even
    // when the giver showed her a different comb.
    let hand = Place::Carried(who);
    let first = |kind| {
        world
            .items_in(hand)
            .find(|id| world.item(*id).is_some_and(|item| item.number() == kind))
    };
    let [Some(comb), Some(mirror), Some(book)] = [COMB, MIRROR, BOOK].map(first) else {
        game.act(
            &says("$N says 'You do not have everything that I asked for.'"),
            To::Actor,
        );
        return true;
    };

    // Make sure she can pay before taking anything. The four kinds are distinct
    // and no other command runs until this one is over.
    let Ok(prize) = newcomers::item_or_log(game, MANTLE, hand, Finish::Varied) else {
        return true;
    };
    for id in [comb, mirror, book] {
        if let Some(item) = game.world_mut().remove_item(id)
            && id != comb
        {
            let removed = b" is removed swiftly from your inventory by an unseen force\n";
            let text = [item.short_description.as_bytes(), removed].concat();
            game.tell(who, &text);
        }
    }
    let thanks = says("$N gives you $p as a thank you for your services").with(prize);
    game.act(&thanks, To::Actor);
    true
}
