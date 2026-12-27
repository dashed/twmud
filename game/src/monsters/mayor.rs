//! The mayor of Sanctuary. Asking a mayor for a command can begin
//! the rounds but never takes that command away from the player.

use crate::calendar::Daytime;
use crate::doors::{self, Work};
use crate::hunt::Walks;
use crate::sounds::is_deaf;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::mayor::{Deed, Round};
use crate::world::live::{CharacterId, Down, Gone};

use super::Procedure;

/// Whether the mayor started a round.
pub fn hears(scene: &mut (impl Stage + Daytime)) -> bool {
    let hour = scene.hour();
    scene.world_mut().mayor_hears(hour)
}

pub(super) fn turn(
    scene: &mut (impl Walks + Daytime),
    who: CharacterId,
) -> Result<Procedure, Gone> {
    let hour = scene.hour();
    let silent = is_deaf(scene.world(), who);
    let Some((round, deed)) = scene.world_mut().mayor_turn(who, hour, silent) else {
        return scene.world().still_there(who).map(Procedure::GoesOn);
    };
    let says = |text| Act::new(text, who);
    match deed {
        Deed::Walk(way) => scene.walks(who, way),
        Deed::Wake => {
            scene.world_mut().get_up(who);
            scene.act(&says("$n awakens and groans loudly."), To::Room);
        }
        Deed::Sleep => {
            let _ = scene.world_mut().goes_down(who, Down::Sleeping);
            scene.act(&says("$n lies down and instantly falls asleep."), To::Room);
        }
        Deed::Honey => {
            scene.act(&says("$n says 'Hello Honey!'"), To::Room);
            scene.act(&says("$n smirks."), To::Room);
        }
        Deed::View => scene.act(
            &says("$n says 'What a view! I must get something done about that dump!'"),
            To::Room,
        ),
        Deed::Vandals => scene.act(
            &says("$n says 'Vandals! Youngsters nowadays have no respect for anything!'"),
            To::Room,
        ),
        Deed::GoodDay => scene.act(&says("$n says 'Good day, citizens!'"), To::Room),
        Deed::Gate => {
            let jobs = match round {
                Round::Open => [Work::Unlock, Work::Open],
                Round::Close => [Work::Close, Work::Lock],
            };
            for work in jobs {
                scene.world().still_there(who)?;
                doors::gate(scene, who, work);
            }
        }
        Deed::Declare => {
            let text = match round {
                Round::Open => "$n says 'I hereby declare the bazaar open!'",
                Round::Close => "$n says 'I hereby declare Sanctuary closed!'",
            };
            scene.act(&says(text), To::Room);
        }
        Deed::Done => {}
    }
    scene.world().still_there(who).map(Procedure::Everything)
}
