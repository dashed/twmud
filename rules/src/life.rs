//! Whether somebody lives: their hit points and their position, which change together, and the one
//! death that comes of them.
//!
//! A god can set hit points so low that somebody lies there in [`Position::Dead`]. A wound that
//! leaves them there ends their life, as does [`Life::ended`] in any position. Once somebody has
//! died, only [`Life::risen`] can bring them back.

use crate::position::{Condition, Position};

/// Somebody's hit points and position.
///
/// While they live, whoever has hit points left is never wounded to the ground. Whoever has none
/// is at least stunned. Somebody can die with hit points left, as when a god kills them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    hit_points: i32,
    state: State,
}

/// [`State::Died`] means somebody has to see to their death. A position alone never does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    At(Position),
    Died,
}

/// What came of a change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum Outcome {
    /// They live, or they were dead before.
    Nothing,
    /// They died of it. This comes once for each life.
    Died,
}

/// What decides somebody's position besides their hit points: see [`Condition`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub paralysed: bool,
    pub mounted: bool,
}

/// Hit points with which nobody lies there wounded, and no more than somebody can have: from 1 to
/// the most of theirs. There are no others that a program can give somebody, as nobody would have
/// killed whom it left dead:
///
/// ```
/// use rules::life::Living;
/// assert_eq!([-20, 0, 1, 77, 300].map(|asked| Living::nearest(asked, 76).points()), [1, 1, 1, 76, 76]);
/// ```
///
/// ```compile_fail,E0603
/// let dying = rules::life::Living(-20);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Living(i32);

impl Living {
    /// The nearest to `points` for somebody who can have `most`. Nobody can have less than 1.
    #[must_use]
    pub fn nearest(points: i64, most: i32) -> Living {
        if points > most as i64 {
            Living(if most < 1 { 1 } else { most })
        } else if points < 1 {
            Living(1)
        } else {
            Living(points as i32)
        }
    }

    #[must_use]
    pub fn points(self) -> i32 {
        self.0
    }
}

/// What somebody has of their hit points, mana or movement when so much comes back, up to the most
/// that they can have. Whoever has more than that is cut down to it: `come_back` in limits.c.
#[must_use]
pub fn restored(has: i32, gain: u64, most: i32) -> i32 {
    let room = most as i64 - has as i64;
    if room < 0 || gain >= room as u64 {
        most
    } else {
        (has as i64 + gain as i64) as i32
    }
}

impl Life {
    /// Somebody new, or back in the game: alive, and on their feet if they have hit points and can
    /// move. Fewer than 0 are 0.
    #[must_use]
    pub fn new(hit_points: i32, body: Body) -> Life {
        let hit_points = if hit_points < 0 { 0 } else { hit_points };
        Life {
            hit_points,
            state: State::At(position(Position::Stunned, hit_points, body)),
        }
    }

    #[must_use]
    pub fn hit_points(self) -> i32 {
        self.hit_points
    }

    #[must_use]
    pub fn position(self) -> Position {
        match self.state {
            State::At(place) => place,
            State::Died => Position::Dead,
        }
    }

    /// Whether a death is pending, whatever the position alone would say.
    #[must_use]
    pub fn is_dead(self) -> bool {
        matches!(self.state, State::Died)
    }

    /// Hit points are lost. A number below 0 takes none.
    pub fn wounded(self, by: i32, body: Body) -> (Life, Outcome) {
        let by = if by < 0 { 0 } else { by };
        self.with(self.hit_points.saturating_sub(by), body)
    }

    /// Something that kills nobody takes hit points from them, such as poison. Nobody loses their
    /// last one by it, and whoever has none keeps what they have. Nobody gets any, either, and they
    /// lie or stand as before. A number below 0 takes none.
    #[must_use]
    pub fn drained(self, by: i32) -> Life {
        if self.is_dead() || by < 1 || self.hit_points < 2 {
            return self;
        }
        let left = self.hit_points.saturating_sub(by);
        Life {
            hit_points: if left < 1 { 1 } else { left },
            state: self.state,
        }
    }

    /// Hit points come back, up to `most`, or to one if that is less. Nobody loses any by it:
    /// whoever has more than that keeps them, until [`Life::recovered`].
    pub fn healed(self, by: i32, most: i32, body: Body) -> (Life, Outcome) {
        let by = if by < 0 { 0 } else { by };
        let after = restored(self.hit_points, by as u64, if most < 1 { 1 } else { most });
        let had = self.hit_points;
        let now = if after < had { had } else { after };
        (self.adjusted(now, body), Outcome::Nothing)
    }

    /// Time passes, which gives them so much back. Afterwards nobody has more than `most`, not even who had
    /// more before, nor less than one. None for the dead, and for whoever is down worse than
    /// stunned: that does not help them.
    #[must_use]
    pub fn recovered(self, gain: u64, most: i32, body: Body) -> Option<Life> {
        match self.position() {
            Position::Dead | Position::MortallyWounded | Position::Incapacitated => None,
            _ => {
                let sum = restored(self.hit_points, gain, most);
                let hit_points = if sum < 1 { 1 } else { sum };
                Some(self.adjusted(hit_points, body))
            }
        }
    }

    /// The result of a wound. It can cause one death even for somebody who lay there already.
    pub fn with(self, hit_points: i32, body: Body) -> (Life, Outcome) {
        let now = self.adjusted(hit_points, body);
        match now.state {
            State::At(Position::Dead) => now.ended(),
            _ => (now, Outcome::Nothing),
        }
    }

    /// The new hit points and their position, as in `@set hitpts` and healing. There is no
    /// death to see to, and somebody whose death is already being told stays as they are.
    #[must_use]
    pub fn adjusted(self, hit_points: i32, body: Body) -> Life {
        if self.is_dead() {
            return self;
        }
        Life {
            hit_points,
            state: State::At(position(self.position(), hit_points, body)),
        }
    }

    /// So many hit points, with which nobody dies and whoever lay there wounded gets up. The dead
    /// stay dead.
    #[must_use]
    pub fn given(self, points: Living, body: Body) -> Life {
        self.adjusted(points.0, body)
    }

    /// An end that does not ask for hit points.
    pub fn ended(self) -> (Life, Outcome) {
        if self.is_dead() {
            return (self, Outcome::Nothing);
        }
        let life = Life {
            hit_points: self.hit_points,
            state: State::Died,
        };
        (life, Outcome::Died)
    }

    /// They sit, sleep, fight or stand. Only somebody can who has hit points and is not dead, and
    /// their wounds and not they decide about the positions below sleep.
    #[must_use]
    pub fn in_position(self, wanted: Position) -> Option<Life> {
        if self.is_dead() || self.hit_points < 1 {
            return None;
        }
        match wanted {
            Position::Dead
            | Position::MortallyWounded
            | Position::Incapacitated
            | Position::Stunned => None,
            Position::Sleeping
            | Position::Resting
            | Position::Sitting
            | Position::Fighting
            | Position::Standing
            | Position::Mounted => Some(Life {
                hit_points: self.hit_points,
                state: State::At(wanted),
            }),
        }
    }

    /// They lie stunned, by a spell or a blow and not for their wounds, until their next change: who
    /// is not paralysed gets up with it. Nobody does that by choice, so [`Life::in_position`] does
    /// not know it. None without a hit point, as then their wounds decide.
    #[must_use]
    pub fn stunned(self) -> Option<Life> {
        if self.is_dead() || self.hit_points < 1 {
            return None;
        }
        Some(Life {
            hit_points: self.hit_points,
            state: State::At(Position::Stunned),
        })
    }

    /// The arena or a new life after the corpse. A player's own body can be
    /// alive already after a shape died. It too starts with one hit point.
    #[must_use]
    pub fn after_death(self, body: Body) -> Life {
        self.risen(body).given(Living(1), body)
    }

    /// The dead are back, with one hit point. Whoever lives stays as they are.
    #[must_use]
    pub fn risen(self, body: Body) -> Life {
        if self.is_dead() {
            Life::new(1, body)
        } else {
            self
        }
    }
}

fn position(before: Position, hit_points: i32, body: Body) -> Position {
    before.updated(Condition {
        hit_points,
        paralysed: body.paralysed,
        mounted: body.mounted,
    })
}

/// Proofs for every life, every number and every body, from the compiled code.
#[cfg(kani)]
mod proofs {
    use super::*;

    const ALL: [Position; 10] = [
        Position::Dead,
        Position::MortallyWounded,
        Position::Incapacitated,
        Position::Stunned,
        Position::Sleeping,
        Position::Resting,
        Position::Sitting,
        Position::Fighting,
        Position::Standing,
        Position::Mounted,
    ];

    fn any_position() -> Position {
        let number: usize = kani::any();
        kani::assume(number < ALL.len());
        ALL[number]
    }

    fn any_body() -> Body {
        Body {
            paralysed: kani::any(),
            mounted: kani::any(),
        }
    }

    /// What the head of [`Life`] promises.
    fn is_sound(life: Life) -> bool {
        let hit = life.hit_points;
        match life.position() {
            Position::Dead => life.is_dead() || hit < -10,
            Position::MortallyWounded => -10 <= hit && hit <= -6,
            Position::Incapacitated => -5 <= hit && hit <= -3,
            // Paralysed with hit points left, or wounded.
            Position::Stunned => -2 <= hit,
            _ => 0 < hit,
        }
    }

    impl Life {
        /// The world must keep even an unusual result of a change exactly.
        pub fn any_for_proof() -> Self {
            Life {
                hit_points: kani::any(),
                state: if kani::any() {
                    State::Died
                } else {
                    State::At(any_position())
                },
            }
        }
    }

    fn any_life() -> Life {
        let life = Life::any_for_proof();
        kani::assume(is_sound(life));
        life
    }

    /// One change: the life stays sound; they die of it exactly if they lived before and do not
    /// afterwards; and the dead stay as they are.
    fn is_a_change(before: Life, after: Life, outcome: Outcome) {
        assert!(is_sound(after));
        let died = !before.is_dead() && after.is_dead();
        assert!((outcome == Outcome::Died) == died);
        if before.is_dead() {
            assert!(after == before);
        }
        kani::cover!(died, "a death");
        kani::cover!(before.is_dead(), "the dead");
        kani::cover!(!before.is_dead() && !after.is_dead(), "they live on");
    }

    #[kani::proof]
    fn a_new_life_is_sound() {
        let life = Life::new(kani::any(), any_body());
        assert!(is_sound(life) && !life.is_dead() && life.hit_points() >= 0);
        kani::cover!(life.hit_points() == 0, "without hit points");
        kani::cover!(
            life.position() == Position::Stunned && life.hit_points() > 0,
            "paralysed"
        );
        kani::cover!(life.position() == Position::Mounted, "on a mount");
    }

    #[kani::proof]
    fn a_wound_kills_once() {
        let (before, by) = (any_life(), kani::any());
        let (after, outcome) = before.wounded(by, any_body());
        is_a_change(before, after, outcome);
        assert!(after.hit_points() <= before.hit_points());
        assert!(after.is_dead() == (before.is_dead() || after.hit_points() <= -11));
        kani::cover!(by == i32::MAX, "the worst wound");
        kani::cover!(by < 0, "less than none");
    }

    #[kani::proof]
    fn what_drains_kills_nobody_and_lifts_nobody() {
        let (before, by): (Life, i32) = (any_life(), kani::any());
        let after = before.drained(by);
        is_a_change_without_death(before, after);
        assert!(after.position() == before.position());
        assert!(after.hit_points() <= before.hit_points());
        assert!(after.hit_points() >= before.hit_points().min(1));
        // They lose all of it, as long as one is left.
        let left = i64::from(before.hit_points()) - i64::from(by.max(0));
        assert!(before.is_dead() || left < 1 || i64::from(after.hit_points()) == left);
        kani::cover!(
            before.is_dead() && before.hit_points() > 1 && by > 0,
            "ended with hit points"
        );
        kani::cover!(before.hit_points() < 0 && by > 0, "the wounded keep it");
        kani::cover!(
            after.hit_points() == 1 && before.hit_points() > 1,
            "the last one"
        );
        kani::cover!(by < 0, "less than none");
    }

    #[kani::proof]
    fn healing_kills_nobody() {
        let (before, by, most) = (any_life(), kani::any(), kani::any());
        let (after, outcome) = before.healed(by, most, any_body());
        is_a_change_without_death(before, after);
        assert!(outcome == Outcome::Nothing);
        // They get what was given or less, and nothing above the most.
        let got = i64::from(after.hit_points()) - i64::from(before.hit_points());
        assert!(0 <= got && got <= i64::from(by.max(0)));
        if got > 0 {
            assert!(after.hit_points() <= most.max(1));
        }
        // Whoever gets less than that has as many as they can have, or more.
        if !before.is_dead() && got < i64::from(by.max(0)) {
            assert!(after.hit_points() >= most.max(1));
        }
        kani::cover!(before.is_dead(), "the dead");
        kani::cover!(
            before.position() < Position::Stunned && after.hit_points() > 0,
            "back up"
        );
        kani::cover!(
            got == 0 && by > 0 && before.hit_points() > most.max(1),
            "more than the most"
        );
        kani::cover!(
            before.hit_points() < -11 && got > 0 && after.hit_points() == -11,
            "still down"
        );
        kani::cover!(
            before.hit_points() == -11 && got > 0 && after.hit_points() > 0,
            "up again"
        );
        kani::cover!(most < 1 && after.hit_points() == 1, "a most below one");
    }

    /// What separates time from healing: it leaves nobody without a hit point, and does nothing
    /// for who is dead or down worse than stunned.
    #[kani::proof]
    fn an_hour_is_not_healing() {
        let (before, gain, most, body) = (any_life(), kani::any(), kani::any(), any_body());
        let Some(after) = before.recovered(gain, most, body) else {
            assert!(before.position() < Position::Stunned);
            kani::cover!(before.is_dead(), "the dead");
            kani::cover!(!before.is_dead(), "down");
            return;
        };
        assert!(before.position() >= Position::Stunned);
        assert!(is_sound(after) && !after.is_dead());
        let sum = before.hit_points() as i128 + gain as i128;
        let sum = if sum > most as i128 {
            most as i128
        } else {
            sum
        };
        assert!(after.hit_points() as i128 == if sum < 1 { 1 } else { sum });
        // Only whoever was stunned gets up by it.
        assert!(before.position() == Position::Stunned || after.position() == before.position());
        let by = kani::any_where(|by| *by >= 0 && *by as u64 == gain);
        let (healed, _) = before.healed(by, most, body);
        kani::cover!(healed.hit_points() > after.hit_points(), "time that takes");
        kani::cover!(healed.hit_points() < after.hit_points(), "one hit point");
        kani::cover!(healed == after && after != before, "as healing does");
        kani::cover!(after.position() > before.position(), "they get up");
    }

    fn is_a_change_without_death(before: Life, after: Life) {
        assert!(is_sound(after));
        assert!(after.is_dead() == before.is_dead());
        if before.is_dead() {
            assert!(after == before);
        }
    }

    #[kani::proof]
    fn a_wound_and_a_setting_have_the_same_position() {
        let (before, hit, body) = (any_life(), kani::any(), any_body());
        let set = before.adjusted(hit, body);
        is_a_change_without_death(before, set);
        let (after, outcome) = before.with(hit, body);
        is_a_change(before, after, outcome);
        assert!(set.position() == after.position() && set.hit_points() == after.hit_points());
        if !before.is_dead() {
            assert!(set.hit_points() == hit);
            assert!(set.position() == position(before.position(), hit, body));
            assert!((outcome == Outcome::Died) == (hit <= -11));
        }
        kani::cover!(!before.is_dead() && hit == -11, "down without dying");
        kani::cover!(
            before.position() == Position::Dead && set.hit_points() == 1 && !set.is_dead(),
            "a new setting"
        );
    }

    #[kani::proof]
    fn what_a_program_gives_ends_nobody() {
        let (asked, most) = (kani::any(), kani::any());
        let points = Living::nearest(asked, most);
        let most = most.max(1);
        assert!(1 <= points.points() && points.points() <= most);
        if 1 <= asked && asked <= i64::from(most) {
            assert!(i64::from(points.points()) == asked);
        }
        let (before, body) = (any_life(), any_body());
        let after = before.given(points, body);
        assert!(is_sound(after));
        if before.is_dead() {
            assert!(after == before);
        } else {
            assert!(!after.is_dead() && after.hit_points() == points.points());
            assert!(body.paralysed || after.position() != Position::Stunned);
        }
        kani::cover!(before.is_dead(), "the dead stay as they are");
        kani::cover!(asked < 0 && before.hit_points() < 0, "the wounded get up");
        kani::cover!(asked > i64::from(most), "more than there can be");
    }

    #[kani::proof]
    fn an_end_comes_once() {
        let before = any_life();
        let (after, outcome) = before.ended();
        assert!(after.is_dead() && is_sound(after));
        assert!((outcome == Outcome::Died) == !before.is_dead());
        assert!(after.ended() == (after, Outcome::Nothing));
        kani::cover!(before.is_dead(), "the dead");
        kani::cover!(
            !before.is_dead() && before.position() == Position::Dead,
            "they quit"
        );
        kani::cover!(before.hit_points() == i32::MAX, "in full health");
    }

    #[kani::proof]
    fn nobody_lies_down_dead_or_stands_wounded() {
        let (before, position) = (any_life(), any_position());
        match before.in_position(position) {
            Some(after) => {
                assert!(is_sound(after) && !after.is_dead() && !before.is_dead());
                assert!(after.position() == position && position > Position::Stunned);
                assert!(after.hit_points() == before.hit_points());
            }
            None => assert!(
                before.hit_points() < 1 || before.is_dead() || position <= Position::Stunned
            ),
        }
        kani::cover!(before.in_position(position).is_some(), "they do");
        kani::cover!(before.in_position(position).is_none(), "they cannot");
    }

    /// It takes nothing but the position, and lasts until the next change for who is not paralysed.
    #[kani::proof]
    fn a_stun_ends_nobody_and_lifts_nobody() {
        let (before, body) = (any_life(), any_body());
        let Some(after) = before.stunned() else {
            assert!(before.is_dead() || before.hit_points() < 1);
            kani::cover!(before.is_dead(), "the dead");
            kani::cover!(!before.is_dead(), "down for their wounds");
            return;
        };
        assert!(before.position() >= Position::Stunned && before.hit_points() >= 1);
        assert!(is_sound(after) && after.position() == Position::Stunned);
        assert!(after.hit_points() == before.hit_points());
        let (next, outcome) = after.wounded(0, body);
        assert!(outcome == Outcome::Nothing && next.hit_points() == before.hit_points());
        assert!((next.position() == Position::Stunned) == body.paralysed);
        kani::cover!(body.paralysed, "paralysed");
        kani::cover!(next.position() == Position::Standing, "they get up");
        kani::cover!(next.position() == Position::Mounted, "on their mount");
    }

    #[kani::proof]
    fn only_the_dead_rise() {
        let before = any_life();
        let body = any_body();
        let back = before.after_death(body);
        assert!(is_sound(back) && !back.is_dead() && back.hit_points() == 1);
        kani::cover!(
            !before.is_dead() && before.hit_points() > 1,
            "a shape returned with strength to spare"
        );
        let after = before.risen(body);
        assert!(is_sound(after) && !after.is_dead());
        if before.is_dead() {
            assert!(after.hit_points() == 1);
        } else {
            assert!(after == before);
        }
        kani::cover!(before.is_dead(), "the dead");
        kani::cover!(!before.is_dead(), "the living");
    }
}
