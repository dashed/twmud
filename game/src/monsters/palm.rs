//! The palm reader of the gypsy village, StatTeller in spec_mobs.c.
use super::Procedure;
use crate::commands::CommandNumber;
use crate::fight::Cursed;
use crate::random::Random;
use crate::spells::working::is_god;
use crate::telling::{Act, Stage, Telling, To};
use crate::world::live::money::{Outside, Purse};
use crate::world::live::{CharacterId, Gone};

/// A reading costs ten thousand in hand. What follows the word does not matter.
pub fn command(stage: &mut impl Stage, who: CharacterId, command: CommandNumber) -> bool {
    if command != crate::shops::BUY {
        return false;
    }
    let Some(abilities) = stage.world().abilities_of(who) else {
        return false;
    };
    let paid = stage
        .world_mut()
        .pay(Purse::Hand(who), Purse::Outside(Outside::Spent), 10_000);
    if paid.is_err() {
        stage.tell(who, "You do not have the money to pay me.\n\r");
        return true;
    }
    let text = match stage.random().number(0, 2) {
        0 => format!(
            "STR: {}, WIS: {}, DEX: {}\n\r",
            abilities.strength(),
            abilities.wisdom(),
            abilities.dexterity()
        ),
        1 => format!(
            "INT: {}, DEX:  {}, CON: {} \n\r",
            abilities.intelligence(),
            abilities.dexterity(),
            abilities.constitution()
        ),
        _ => format!(
            "CON: {}, INT: {} , WIS: {} \n\r",
            abilities.constitution(),
            abilities.intelligence(),
            abilities.wisdom()
        ),
    };
    stage.tell(who, &text);
    true
}

/// In a fight the evil eye takes hit points for good. A god also hears it.
pub fn turn(scene: &mut impl Cursed, reader: CharacterId) -> Result<Procedure, Gone> {
    let Some(who) = scene.world().opponent(reader) else {
        return scene.world().still_there(reader).map(Procedure::GoesOn);
    };
    let act = |text| Act::new(text, reader).towards(who);
    scene.act(
        &act("$n gives you the evil eye!  You feel your hitpoints ebbing away"),
        To::Other,
    );
    scene.act(
        &act("$n gives $N the evil eye!  $N seems weaker!"),
        To::Room,
    );
    if !is_god(scene, who) {
        let death = scene.world_mut().feels_the_eye(who);
        scene.after_the_eye(reader, who, death);
    }
    scene.world().still_there(reader).map(Procedure::Everything)
}
