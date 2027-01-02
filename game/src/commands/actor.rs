//! Whether a character may use a command now: the checks of `command_interpreter` in
//! `interpreter.c`, and what each says to those whom it refuses.

use rules::position::Position;

use super::table::{Groups, Needs};
use super::typing::Whose;

/// What a character is like at one moment, as far as the way of a line depends on it. Whoever
/// hears the line can change any of this, so it is read again before each decision.
#[derive(Clone, Copy, Debug)]
pub struct Actor {
    /// A god has frozen them.
    pub frozen: bool,
    /// Somebody is connected to this character. Without that, aliases are not looked at.
    pub connected: bool,
    /// Away from the keyboard: `PLR_AFK`.
    pub away: bool,
    /// They hide, and not as a chameleon, whom nothing betrays.
    pub hidden: bool,
    pub paralysed: bool,
    /// Nothing stands for a number above those that structs.h names. Three monsters have one,
    /// and no command is refused to them for it.
    pub position: Option<Position>,
    pub watched: Watched,
    /// What the body may do by itself. For a monster that is what any monster may, whoever is in it.
    pub own: Rights,
    /// What whoever is behind the character may do: the player who took another shape, or the god
    /// who has switched into a monster. For everybody else, the same as `own`.
    pub behind: Rights,
}

/// Level and privileges. Everything else is always that of the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rights {
    /// The highest of their levels.
    pub level: u8,
    /// The trust of a god, or 0. Any other number passes the check of the level.
    pub trust: i8,
    pub groups: Groups,
}

/// Whose commands the server's log keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watched {
    No,
    /// A god has asked for it: `PLR_LOGALL`.
    ByAGod,
    /// The body's own trust is from 1 to 9, and it is no monster's.
    AsAGod,
}

/// Why a character may not use a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// It takes a higher level, or a group that they were not given. They are told what
    /// somebody is told who types nonsense.
    NotTheirs,
    Paralysed,
    /// The command takes a better position than this one.
    Position(Position),
}

impl Refusal {
    pub fn text(self) -> &'static str {
        match self {
            Refusal::NotTheirs => super::UNKNOWN,
            Refusal::Paralysed => " You are paralyzed, you can't do much of anything!\n\r",
            Refusal::Position(position) => match position {
                Position::Dead => "Lie still; you are DEAD!!! :-( \n\r",
                Position::MortallyWounded | Position::Incapacitated => {
                    "You are in a pretty bad shape, unable to do anything!\n\r"
                }
                Position::Stunned => "All you can do right now, is think about the stars!\n\r",
                Position::Sleeping => "In your dreams, or what?\n\r",
                Position::Resting => "Nah... You feel too relaxed to do that..\n\r",
                Position::Sitting => "Maybe you should get on your feet first?\n\r",
                Position::Fighting => "No way! You are fighting for your life!\n\r",
                Position::Standing => "You can't do that right now.\n\r",
                // Nothing takes a better one, so nobody is refused for it.
                Position::Mounted => "",
            },
        }
    }
}

impl Actor {
    /// The first reason that there is, if any, not to let them use a command that needs this, in a
    /// line of that one.
    pub fn may_use(&self, needs: Needs, line: Whose) -> Result<(), Refusal> {
        let Rights {
            level,
            trust,
            groups,
        } = line.counts(self.own, self.behind);
        let given = needs.group.is_none_or(|group| groups.has(group));
        if !given || (level < needs.level && trust == 0) {
            return Err(Refusal::NotTheirs);
        }
        needs.posture(self.position, self.paralysed)
    }
}

impl Needs {
    /// The posture a command requires also governs a passive display of it.
    pub(crate) fn posture(
        self,
        position: Option<Position>,
        paralysed: bool,
    ) -> Result<(), Refusal> {
        if paralysed && self.position > Position::Stunned {
            return Err(Refusal::Paralysed);
        }
        match position {
            Some(position) if position < self.position => Err(Refusal::Position(position)),
            _ => Ok(()),
        }
    }
}

/// Proofs for every character and everything that a command could need, not only what those of
/// the table do. Kani makes them from the compiled code: see conformance/prove.sh.
#[cfg(kani)]
mod proofs {
    use super::*;
    use crate::commands::table::Group;

    fn any_position() -> Position {
        let all = [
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
        let number: usize = kani::any();
        kani::assume(number < all.len());
        all[number]
    }

    fn any_rights() -> Rights {
        Rights {
            level: kani::any(),
            trust: kani::any(),
            groups: Groups(kani::any()),
        }
    }

    fn anybody() -> Actor {
        Actor {
            frozen: kani::any(),
            connected: kani::any(),
            away: kani::any(),
            hidden: kani::any(),
            paralysed: kani::any(),
            position: kani::any::<bool>().then(any_position),
            watched: Watched::No,
            own: any_rights(),
            behind: any_rights(),
        }
    }

    /// Whoever may use a command has all that it takes, and whoever may not is told the first of
    /// the three things that they lack: that it is theirs, that they can move, their position.
    ///
    /// Whoever is behind them makes no difference to a line that they did not type.
    fn the_first_that_is_missing_is_told(
        may_use: impl Fn(&Actor, Needs, Whose) -> Result<(), Refusal>,
    ) {
        let who = anybody();
        let (line, theirs) = match kani::any() {
            true => (Whose::HANDED_ON, who.own),
            false => (Whose::typed(), who.behind),
        };
        let needs = Needs {
            position: any_position(),
            level: kani::any(),
            group: kani::any(),
        };
        let answer = may_use(&who, needs, line);

        let has_group = match needs.group {
            None => true,
            // The sign of an int: any bit from there on.
            Some(Group::Wizset) => theirs.groups.0 >> 31 != 0,
            Some(group) => theirs.groups.0 >> group as u8 & 1 == 1,
        };
        let god = theirs.trust != 0;
        let is_theirs = has_group && (god || theirs.level >= needs.level);
        let can_move = !who.paralysed || needs.position <= Position::Stunned;
        let good_enough = who.position.is_none_or(|is| is >= needs.position);
        assert!((answer == Ok(())) == (is_theirs && can_move && good_enough));
        assert!((answer == Err(Refusal::NotTheirs)) == !is_theirs);
        assert!((answer == Err(Refusal::Paralysed)) == (is_theirs && !can_move));
        if let Err(Refusal::Position(told)) = answer {
            assert!(who.position == Some(told));
        }

        kani::cover!(answer == Ok(()) && needs.group.is_some(), "a god may");
        kani::cover!(answer == Ok(()) && who.position.is_none(), "in no position");
        kani::cover!(!is_theirs && has_group, "of too low a level");
        kani::cover!(!has_group && god, "a god without the group");
        kani::cover!(
            answer == Ok(()) && theirs.level < needs.level,
            "a god of a low level"
        );
        kani::cover!(answer == Err(Refusal::Paralysed), "paralysed");
        kani::cover!(
            answer == Ok(()) && who.paralysed,
            "paralysed, and it needs no moving"
        );
        kani::cover!(
            matches!(answer, Err(Refusal::Position(_))),
            "in too bad a position"
        );
    }

    #[kani::proof]
    fn who_may_use_a_command() {
        the_first_that_is_missing_is_told(Actor::may_use);
    }

    /// The proof above can fail: here one level of 256 is not refused.
    #[kani::proof]
    #[kani::should_panic]
    fn one_wrong_level_is_noticed() {
        the_first_that_is_missing_is_told(|who, needs, line| {
            let level = if needs.level == 51 { 50 } else { needs.level };
            who.may_use(Needs { level, ..needs }, line)
        });
    }
}
