//! Somebody types a line, as `game::commands` has it, in a room where nobody and nothing else takes
//! the line first.

use game::commands::{Actor, Call, CommandNumber, Hearers, Holder, Log, Scene, Speaker};
use game::commands::{Groups, Real, Watched, Words, interpret};
use game::telling::Telling;
use game::world::live::{Aliases, CharacterId};
use rules::position::Position;

/// What comes of a line: `run` for a command that is to be done, and `betray` before that if the
/// command shows whoever hides.
pub fn types<S: Telling>(
    scene: &mut S,
    actor: Actor,
    me: CharacterId,
    line: &str,
    mut betray: impl FnMut(&mut S),
    mut run: impl FnMut(&mut S, Call),
) {
    let mut typed = Typed {
        scene,
        actor,
        me,
        betray: &mut betray,
        run: &mut run,
    };
    interpret(&mut typed, line.as_bytes());
}

/// Whoever stands in a room and does nothing else. The highest of their levels is `level`.
pub fn somebody(position: Position, level: u8, trust: i8) -> Actor {
    Actor {
        frozen: false,
        connected: true,
        away: false,
        hidden: false,
        paralysed: false,
        position: Some(position),
        watched: Watched::No,
        real: Real {
            level,
            trust,
            groups: Groups::default(),
        },
    }
}

struct Typed<'a, S> {
    scene: &'a mut S,
    actor: Actor,
    me: CharacterId,
    betray: &'a mut dyn FnMut(&mut S),
    run: &'a mut dyn FnMut(&mut S, Call),
}

impl<S> Hearers for Typed<'_, S> {
    type Owner = ();
    type List = ();

    /// Whether they are a player makes no difference: there is no alias and no program.
    fn speaker(&self) -> Option<Speaker> {
        Some(Speaker {
            player: true,
            somewhere: true,
        })
    }

    fn lists(&self, _: Holder) -> Vec<()> {
        Vec::new()
    }

    fn members(&self, (): ()) -> Vec<()> {
        Vec::new()
    }

    fn list_of(&self, (): ()) -> Option<()> {
        None
    }

    fn program(&mut self, (): (), _: &Words) -> Option<i64> {
        None
    }
}

impl<S: Telling> Scene for Typed<'_, S> {
    fn actor(&self) -> Option<Actor> {
        Some(self.actor)
    }

    fn aliases(&self) -> Option<&Aliases> {
        None
    }

    fn begin(&mut self) {}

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
        (self.betray)(self.scene);
    }

    fn tell(&mut self, text: &'static str) {
        self.scene.tell(self.me, text);
    }

    fn log(&mut self, _: Log, _: &[u8]) {}

    fn run(&mut self, call: Call) {
        (self.run)(self.scene, call);
    }
}
