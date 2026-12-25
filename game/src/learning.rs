//! Somebody gains or loses experience, and reads about it: `gain_exp` and `gain_exp_heal` in
//! utility.c. How much it is belongs to [`rules::experience`], and the [`World`] keeps it.
//!
//! After each of these, the file of a player has to be written. That is a step of the [`Scene`], so
//! nobody can learn something here and forget it.

use rules::experience::{Learned, for_next};

use crate::class::Class;
use crate::pulse::ROUND;
use crate::telling::{Line, Stage, Telling};
use crate::world::code::{Coded, Sex};
use crate::world::flags::AffectFlags;
use crate::world::live::{CharacterId, World};

pub trait Scene: Stage {
    /// What this player has now is written, and the list of heroes may change: `do_save`.
    fn saves(&mut self, who: CharacterId);
}

/// So many pulses whoever has gained or lost experience gets no other command.
const WAIT: u32 = 2 * ROUND;

/// How the server says what somebody gets, and why they get no more.
struct Words {
    gets: &'static str,
    limits: &'static str,
}

const ALONE: Words = Words {
    gets: "You get",
    limits: "Due to a maximum of 300k exp per kill and/or reaching maximum experience,",
};

const IN_A_GROUP: Words = Words {
    gets: "You get your share of",
    limits: "Due to maximum of 300k exp per share and/or to reaching maximum exp.",
};

/// Somebody has had a part in a kill: a [`Reward`](crate::world::live::Reward). Whoever learns nothing
/// by it waits all the same, unless they are a god.
pub fn by_a_kill(stage: &mut impl Scene, who: CharacterId, learned: Option<&Learned>) {
    stage.world_mut().holds_back(who, WAIT);
    let Some(learned) = learned else { return };
    let words = match shares(stage.world(), who) {
        true => IN_A_GROUP,
        false => ALONE,
    };
    tell(stage, who, learned, &words);
    stage.saves(who);
}

/// Somebody has healed so much, as it counts for this spell. Nobody waits for that.
pub fn by_healing(stage: &mut impl Scene, who: CharacterId, by: i32) {
    if let Some(learned) = stage.world_mut().learn_by_healing(who, by) {
        tell(stage, who, &learned, &ALONE);
        stage.saves(who);
    }
}

/// Somebody loses so much, as for running away. They read nothing.
pub fn lose(stage: &mut impl Scene, who: CharacterId, by: i32) {
    stage.world_mut().holds_back(who, WAIT);
    if stage.world_mut().forget(who, by) {
        stage.saves(who);
    }
}

/// Whether somebody shares with others, whom they follow or lead.
fn shares(world: &World, who: CharacterId) -> bool {
    let is_grouped = world
        .flags_of(who)
        .is_some_and(|flags| flags.affected.has(AffectFlags::GROUP));
    is_grouped && (world.leader(who).is_some() || world.followers(who).next().is_some())
}

fn tell(stage: &mut impl Scene, who: CharacterId, learned: &Learned, words: &Words) {
    let Learned { gained, wasted, .. } = learned;
    let Words { gets, limits } = words;
    let mut lines = vec![format!("$Cw{gets}$CG {gained}$Cw experience.$CN\n\r")];
    if *wasted > 0 {
        lines.push(format!(
            "  {limits}\n\r  You lost$CY {wasted}$CN experience.\n\r"
        ));
    }
    if learned.full {
        let full = "$CGYou must go gain before you can gain any more experience.$CN\n\r";
        lines.push(full.to_owned());
    }
    for (place, title) in titles(stage.world(), who, learned).into_iter().enumerate() {
        let begins = match place {
            0 => "$CgYou have received enough exp to be",
            _ => "$Cg  Or",
        };
        lines.push(format!("{begins} a(an)$CG {title}$CN\n\r"));
    }
    for line in lines {
        stage.tell(who, Line::Colored(line.as_bytes()));
    }
}

/// What they could be from now on: the title of the next level in each class.
fn titles(world: &World, who: CharacterId, learned: &Learned) -> Vec<&'static str> {
    let (Some(one), Some(numbers)) = (world.character(who), world.numbers_of(who)) else {
        return Vec::new();
    };
    let is_woman = Coded::from(Sex::Female).number() == numbers.sex;
    let levels = one.life().levels();
    let all = Class::ALL.into_iter();
    let could = all.map(|class| (class, levels.of(class)));
    let could = could.filter(|(_, level)| {
        let needs = for_next(*level);
        *level > 0 && learned.before < needs && learned.experience >= needs
    });
    could
        .map(|(class, level)| class.title(level.saturating_add(1), is_woman))
        .collect()
}
