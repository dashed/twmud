//! What somebody learns about a thing by looking at it closely: `do_appraise` in skills.c.

use super::feats::cost;
use super::{Able, Draw, Drawn, Mana, Played, Skill, Trial, UserScene};
use crate::class::Class;
use crate::commands::whole;
use crate::find::{Things, Wanted, item};
use crate::random::Random;
use crate::telling::Telling;
use crate::{carrying, spells, wearing};

pub(super) fn appraise(stage: &mut impl Played, able: Able<'_>) {
    // They need the mana, but spend none. The wait begins as soon as they find the item.
    const LOOK: Trial = Trial {
        draw: Draw::Nothing,
        well: cost(Mana::Nothing, 10),
        badly: cost(Mana::Nothing, 10),
    };
    let me = stage.player();
    let name = whole(able.argument());
    // The count starts over on the floor, even if they carry one of that name.
    let mut places = [Things::Carried, Things::OnTheFloor].into_iter();
    let found = places.find_map(|place| item(stage, me, Wanted::read(name), place));
    let Some(found) = found else {
        return stage.tell(me, "Yes, but what is it you are appraising?.\n\r");
    };
    if able.draw(stage, &LOOK) != Drawn::Well {
        return;
    }
    let classes = stage.user().classes;
    let known = stage.known(Skill::Appraise);
    let wisdom = stage.world().abilities_of(me).map_or(1, |has| has.wisdom());
    // Even a thief who can tell everything has this draw. More wisdom raises the error.
    let error = 100 - i32::from(known.0) + stage.random().number(1, 3) * (i32::from(wisdom) - 17);
    let Some(is) = stage.world().item(found) else {
        return;
    };
    if !classes.set.has(Class::Thief)
        && (wearing::restricted(is.flags, classes.set) || !carrying::may_use(stage, me, found))
    {
        return stage.tell(
            me,
            "You examine the object closely and discover that you haven't a clue what it is.\n\r",
        );
    }
    stage.tell(me, "You examine the object closely and discover:\n\r");
    let text = {
        let parts = stage.parts();
        let Some(is) = parts.world.item(found) else {
            return;
        };
        spells::identify::appraised(is, classes, error, parts.random)
    };
    stage.tell(me, &text);
}
