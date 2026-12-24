//! Somebody types a command for a skill, in both servers. Its function is one that only asks what
//! all of them have to ask, so any command can be tried, also one that is not ported yet.

use game::commands::{Actor, Alias, Call, Command, CommandNumber, Groups, Holder, Log, Real};
use game::commands::{Watched, Words, interpret};
use game::skills::{Cost, Draw, Drawn, Mana, Skill, Targets, Trial, ask};
use game::telling::Telling;

use super::{Called, Ours, Scene, Seen};
use crate::drive::Program;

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
        let mut typed = Typed(Ours::new(self, seed));
        interpret(&mut typed, line.as_bytes());
        typed.0.seen(skill)
    }
}

/// Whose line it is.
struct Typed<'a>(Ours<'a>);

/// Nobody is around who takes a line.
impl game::commands::Scene for Typed<'_> {
    type Owner = ();

    fn actor(&self) -> Option<Actor> {
        let is = &self.0.scene.hero;
        Some(Actor {
            frozen: false,
            connected: true,
            player: !is.is_monster,
            somewhere: true,
            away: false,
            hidden: false,
            paralysed: false,
            position: Some(is.position),
            watched: Watched::No,
            real: match is.played_by_a_god {
                Some(is_god) => Real {
                    level: 0,
                    trust: is_god.into(),
                    groups: Groups::default(),
                },
                None => Real {
                    level: is.classes.levels.0.into_iter().max().unwrap_or_default(),
                    trust: (is.is_god && !is.is_monster).into(),
                    groups: Groups::default(),
                },
            },
        })
    }

    fn aliases(&self) -> &[Alias] {
        &[]
    }

    fn begin(&mut self) {}

    fn next(&self, _: Holder, _: Option<()>) -> Option<()> {
        None
    }

    fn program(&mut self, (): (), _: &Words) -> Option<i64> {
        None
    }

    fn special(&mut self, (): (), _: CommandNumber, _: &[u8]) -> bool {
        false
    }

    fn place(&mut self) {
        unreachable!("they are in a room");
    }

    fn come_back(&mut self) {
        unreachable!("they are not away");
    }

    fn betray(&mut self) {
        unreachable!("they do not hide");
    }

    fn tell(&mut self, text: &'static str) {
        let hero = self.0.hero;
        Telling::tell(&mut self.0, hero, text);
    }

    fn log(&mut self, _: Log, _: &[u8]) {}

    fn run(&mut self, call: Call) {
        let scene = &mut self.0;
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
}
