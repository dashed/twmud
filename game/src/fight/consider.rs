//! `do_consider` in act.info.c.

use super::blow::Power;
use crate::commands::whole;
use crate::find::{self, People, Wanted};
use crate::random::Chances;
use crate::sight::is_immortal;
use crate::telling::{Connections, Telling};
use crate::world::code::ItemKind;
use crate::world::flags::MonsterFlags;
use crate::world::live::{CharacterId, Kind, Slot, World};
use crate::world::number::MonsterNumber;

/// Up to this difference, somebody reads that. The last one of a table is for all above.
type Step = (i32, &'static str);

/// By how much the level of the monster is higher.
const LEVELS: [Step; 12] = [
    (-10, "Too easy to be believed.\n\r"),
    (-5, "Not a problem.\n\r"),
    (-3, "Rather easy.\n\r"),
    (-2, "Easy.\n\r"),
    (-1, "Fairly easy.\n\r"),
    (0, "The perfect match!\n\r"),
    (1, "You would need some luck!\n\r"),
    (2, "You would need a lot of luck!\n\r"),
    (3, "You would need a lot of luck and great equipment!\n\r"),
    (5, "Do you feel lucky, punk?\n\r"),
    (10, "Are you crazy?  Is that your problem?\n\r"),
    (i32::MAX, "You ARE mad!\n\r"),
];

/// By how many hit points it has more left.
#[rustfmt::skip]
const HIT_POINTS: [Step; 12] = [
    (-200, "This mobile does not have near as many hitpoints as you do.\n\r"),
    (-150, "This mobile has very little hitpoints in comparison to you.\n\r"),
    (-100, "This mobile's hitpoints are much lower than yours.\n\r"),
    (-50, "This mobile's hitpoints could use a boost to compare to yours.\n\r"),
    (-25, "This mobile has lower hitpoints than you do, but is catching up.\n\r"),
    (0, "This mobile has almost as many or the same amount of hitpoints as you do.\n\r"),
    (15, "This mobile has slightly greater hitpoints than you do.\n\r"),
    (35, "This mobile has a little more hitpoints than you do.\n\r"),
    (75, "This mobile has quite a few more hitpoints than you do.\n\r"),
    (115, "This mobile has much more hitpoints than you do.\n\r"),
    (155, "This mobile has many more hitpoints than you do!\n\r"),
    (i32::MAX, "As far as hit points go, this mobile blows you away!\n\r"),
];

/// By how much more it does with a blow.
#[rustfmt::skip]
const DAMAGE: [Step; 12] = [
    (-25, "This mobile's average damage is MUCH less than yours.\n\r"),
    (-20, "This mobile's average damage is a lot less than yours.\n\r"),
    (-15, "This mobile's average damage is quite a bit less than yours!\n\r"),
    (-10, "This mobile's average damage is not as much as yours.\n\r"),
    (-5, "This mobile's average damage is catching up to yours.\n\r"),
    (0, "This mobile's average damage is the same, or almost the same, as yours.\n\r"),
    (5, "This mobile's average damage is slightly greater than yours.\n\r"),
    (10, "This mobile's average damage is a little bit greater than yours.\n\r"),
    (15, "This mobile's average damage is greater than yours!\n\r"),
    (20, "This mobile's average damage is much greater than yours!\n\r"),
    (25, "This mobile's average damage kicks your butt!\n\r"),
    (i32::MAX, "This mobile's average damage blows you away!\n\r"),
];

fn of(steps: &[Step], difference: i32) -> &'static str {
    let step = steps.iter().find(|(up_to, _)| difference <= *up_to);
    let (_, text) = step.expect("the last one is for all above");
    text
}

/// Somebody asks how they would do in a fight against a monster in their room. It draws ten blows of
/// each to know. `has_procedure` says whether the game has a special procedure for its kind.
pub fn consider(
    game: &mut (impl Connections + Chances),
    who: CharacterId,
    argument: &[u8],
    has_procedure: impl Fn(MonsterNumber) -> bool,
) {
    let wanted = Wanted::read(whole(argument));
    let Some(other) = find::person(game, who, wanted, People::Here) else {
        return game.tell(who, "Consider killing who?\n\r");
    };
    if other == who {
        return game.tell(who, "Easy! Very easy indeed!\n\r");
    }
    let world = game.world();
    let (Some(mine), Some(theirs)) = (world.character(who), world.character(other)) else {
        return;
    };
    if theirs.is_player() || is_immortal(theirs, &game.world().rank(other)) {
        return game.tell(who, "Would you like to borrow a cross and a shovel?\n\r");
    }
    let (Some(my_blow), Some(their_blow)) = (power(world, who), power(world, other)) else {
        return;
    };
    let [level, more_level] = [mine, theirs].map(|is| i32::from(is.life().level()));
    let [left, more_left] = [mine, theirs].map(|is| is.life().hit_points());
    let lies_dead = theirs.life().lies_dead();
    let is_special = theirs.traits().flags.has(MonsterFlags::SPEC)
        && matches!(theirs.kind(), Kind::Monster(kind) if has_procedure(kind));

    let (mut done, mut suffered) = (0i32, 0i32);
    for _ in 0..10 {
        suffered = suffered.wrapping_add(their_blow.draw(game.random()));
        done = done.wrapping_add(my_blow.draw(game.random()));
    }
    // A god can leave a monster lying dead. GetWeaponDam still draws each blow.
    let done = if lies_dead { 0 } else { done };
    let texts = [
        "Level comparison:  ",
        of(&LEVELS, more_level - level),
        of(&HIT_POINTS, more_left.wrapping_sub(left)),
        of(&DAMAGE, suffered / 10 - done / 10),
        match is_special {
            true => "This mobile has special powers, and you might proceed with caution.\n\r",
            false => "",
        },
    ];
    game.tell(who, &texts.concat());
}

/// Of a blow with what they wield, if that is a weapon.
fn power(world: &World, who: CharacterId) -> Option<Power> {
    let wields = world.worn(who, Slot::Wielded);
    let weapon = wields.filter(|item| {
        let item = world.item(*item);
        item.is_some_and(|item| item.kind == ItemKind::Weapon.into())
    });
    Power::of(world, who, weapon)
}
