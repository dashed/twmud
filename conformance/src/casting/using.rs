//! Somebody types a command for a skill, in both servers. Its function is one that only asks what
//! all of them have to ask, so any command can be tried, also one that is not ported yet.

use game::commands::{Call, Command};
use game::skills::{Cost, Draw, Drawn, Mana, Skill, Targets, Trial, ask};

use super::{Called, Ours, Scene, Seen};
use crate::drive::Program;
use crate::typed::{somebody, types};

/// What this function of a command costs: it is that of `only_asks` in `drive/casting.c`.
const TRIAL: Trial = Trial {
    draw: Draw::Known,
    well: Cost {
        mana: Mana::All,
        rounds: 1,
    },
    badly: Cost {
        mana: Mana::Half,
        rounds: 2,
    },
};

impl Scene {
    /// The hero types this line, whose first word stands for a command for this skill. In what
    /// comes of it the spell is the skill, if they could try it, and its level is 1 if that went
    /// well.
    pub fn server_asks(
        &self,
        server: &mut Program,
        command: Command,
        skill: Skill,
        line: &str,
        seed: u64,
    ) -> Seen {
        self.enter(server, seed);
        let (command, skill) = (command.number().0, skill.number());
        Seen::new(&server.ask(&format!("able {command} {skill} {line}")))
    }

    /// The same with `game::commands` and `game::skills`.
    pub fn ours_asks(&self, skill: Skill, line: &str, seed: u64) -> Seen {
        let mut ours = Ours::new(self, seed);
        let is = &self.hero;
        let (level, trust) = match is.played_by_a_god {
            Some(is_god) => (0, is_god),
            None => {
                let highest = is.classes.levels.0.into_iter().max();
                (highest.unwrap_or_default(), is.is_god && !is.is_monster)
            }
        };
        let actor = somebody(is.is_monster, is.position, level, trust.into());
        let me = ours.hero;
        let betray = |_: &mut Ours| unreachable!("they do not hide");
        types(&mut ours, actor, me, line, betray, only_asks);
        ours.seen(skill)
    }
}

/// Asks what `only_asks` in `drive/casting.c` asks.
fn only_asks(scene: &mut Ours, call: Call) {
    let Some(able) = ask(scene, call) else {
        return;
    };
    let skill = able.skill();
    let for_somebody = [Targets::CHAR_ROOM, Targets::FIGHT_VICT, Targets::SELF_ONLY];
    let who = match for_somebody.map(|flag| skill.terms().targets.has(flag)) {
        [false, false, false] => None,
        _ => match able.target(scene) {
            Some(who) => Some(scene.number(who)),
            None => return,
        },
    };
    let drawn = able.draw(scene, &TRIAL);
    scene.spell = Some(Called {
        number: skill.number(),
        level: (drawn == Drawn::Well).into(),
        who,
        what: None,
        argument: String::new(),
    });
}
