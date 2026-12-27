//! The Sanctuary mayor's rounds. The next step, like the static
//! path and index in spec_mobs.c, is shared by all mayors.

use rules::position::Position;

use super::{CharacterId, World};
use crate::world::number::Direction;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Round {
    Open,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Deed {
    Walk(Direction),
    Wake,
    Honey,
    View,
    Vandals,
    GoodDay,
    Gate,
    Declare,
    Sleep,
    Done,
}

impl Deed {
    fn needs_a_voice(self) -> bool {
        matches!(
            self,
            Self::Honey | Self::View | Self::Vandals | Self::GoodDay | Self::Declare
        )
    }
}

/// Both paths take exactly the same steps. Only what the mayor does
/// at the two gates and the declarations depend on which round it is.
const PATH: &[Deed] = &{
    use Deed::*;
    const N: Deed = Walk(Direction::North);
    const E: Deed = Walk(Direction::East);
    const S: Deed = Walk(Direction::South);
    const W: Deed = Walk(Direction::West);
    [
        Wake, W, Honey, W, N, N, W, View, W, W, N, N, N, Vandals, E, E, E, GoodDay, N, GoodDay, E,
        E, E, Gate, Declare, W, W, W, W, W, W, Gate, Declare, S, S, Vandals, S, S, S, E, E, S, S,
        E, S, E, E, E, Honey, E, Sleep, Done,
    ]
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct At {
    round: Round,
    next: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Mayor(Option<At>);

impl Mayor {
    /// This happens even on hearing somebody's command and even
    /// in a fight. Neither takes a step.
    fn starts(&mut self, hour: u8) -> bool {
        if self.0.is_some() {
            return false;
        }
        let round = match hour {
            6 => Round::Open,
            20 => Round::Close,
            _ => return false,
        };
        self.0 = Some(At { round, next: 0 });
        true
    }

    fn goes_on(&mut self, hour: u8, position: i8, silent: bool) -> Option<(Round, Deed)> {
        self.starts(hour);
        let At { round, next } = self.0?;
        if position < Position::Sleeping as i8 || position == Position::Fighting as i8 {
            return None;
        }
        let deed = PATH[next];
        if silent && deed.needs_a_voice() {
            return None;
        }
        self.0 = match deed {
            Deed::Done => None,
            _ => Some(At {
                round,
                next: next + 1,
            }),
        };
        Some((round, deed))
    }
}

impl World {
    pub(crate) fn mayor_hears(&mut self, hour: u8) -> bool {
        self.mayor.starts(hour)
    }

    pub(crate) fn mayor_turn(
        &mut self,
        who: CharacterId,
        hour: u8,
        silent: bool,
    ) -> Option<(Round, Deed)> {
        let position = self.character(who)?.life().position().number();
        self.mayor.goes_on(hour, position, silent)
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;
    /// Each unimpeded turn leaves one fewer step. This includes
    /// failed walks and the final quiet turn after going to sleep.
    #[kani::proof]
    fn keeps_or_finishes_the_round() {
        let hour: u8 = kani::any();
        let position: i8 = kani::any();
        let silent: bool = kani::any();
        let next: usize = kani::any();
        kani::assume(next < PATH.len());
        let round = if kani::any() {
            Round::Open
        } else {
            Round::Close
        };
        let mut mayor = Mayor(if kani::any() {
            Some(At { round, next })
        } else {
            None
        });
        let before = mayor;
        let mut heard = mayor;
        let began = heard.starts(hour);
        assert!(began == (before.0.is_none() && (hour == 6 || hour == 20)));
        if began {
            let round = if hour == 6 { Round::Open } else { Round::Close };
            assert!(heard.0 == Some(At { round, next: 0 }));
        } else {
            assert!(heard == before);
        }
        let did = mayor.goes_on(hour, position, silent);
        if let Some(at) = heard.0 {
            let deed = PATH[at.next];
            let waits = position < Position::Sleeping as i8
                || position == Position::Fighting as i8
                || (silent
                    && matches!(
                        deed,
                        Deed::Honey | Deed::View | Deed::Vandals | Deed::GoodDay | Deed::Declare
                    ));
            if waits {
                assert!(did.is_none() && mayor == heard);
            } else {
                assert!(did == Some((at.round, deed)));
                match mayor.0 {
                    Some(after) => {
                        assert!(after.round == at.round && after.next == at.next + 1);
                        assert!(after.next < PATH.len());
                    }
                    None => assert!(deed == Deed::Done && at.next + 1 == PATH.len()),
                }
            }
        } else {
            assert!(did.is_none() && mayor.0.is_none());
        }
        kani::cover!(
            began && position == Position::Fighting as i8,
            "starts while fighting"
        );
        kani::cover!(
            began && did == Some((Round::Open, Deed::Wake)),
            "starts at six"
        );
        kani::cover!(
            silent
                && !began
                && heard.0.is_some()
                && did.is_none()
                && position == Position::Standing as i8,
            "waits for a voice"
        );
        kani::cover!(
            hour == 6 && did == Some((Round::Close, Deed::Gate)),
            "closes even the next morning"
        );
        kani::cover!(
            did == Some((Round::Close, Deed::Done)) && mayor.0.is_none(),
            "ends after sleep"
        );
    }
}
