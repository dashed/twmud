//! Somebody types a line, as `game::commands` has it, in a room where nobody and nothing else takes
//! the line first.

use game::commands::{Actor, Alias, Call, CommandNumber, Holder, Log, Scene, Watched, Words};
use game::commands::{Groups, Real, interpret};
use game::telling::Telling;
use game::world::live::CharacterId;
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
pub fn somebody(is_monster: bool, position: Position, level: u8, trust: i8) -> Actor {
    Actor {
        frozen: false,
        connected: true,
        player: !is_monster,
        somewhere: true,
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

impl<S: Telling> Scene for Typed<'_, S> {
    type Owner = ();

    fn actor(&self) -> Option<Actor> {
        Some(self.actor)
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
