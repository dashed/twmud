//! A monk can gather the energy of spells in the room and let it go with a kick.
//! See do_charge_elements, charge_elements_check and do_mkick in skills.c.

use super::feats::usual;
use super::user::Played;
use super::{Able, Draw, Drawn, Trial};
use crate::fight::{self, Fate, Means};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::spells::working::{Magic, Working};
use crate::telling::{Line, Stage, Telling};
use crate::world::live::{CharacterId, Collected};

pub(super) fn charge(stage: &mut impl Played, able: Able<'_>) {
    let me = stage.player();
    let on = stage
        .world()
        .absorption(me)
        .is_some_and(|charges| charges.on());
    let mut word = able.argument();
    while let [b' ', rest @ ..] = word {
        word = rest;
    }
    match word {
        b"" => {
            if on {
                stage.tell(
                    me,
                    Line::Colored(b"You are currently absorbing elemental spells.\n\r"),
                );
            } else {
                stage.tell(
                    me,
                    Line::Colored(b"You are not currently absorbing elemental spells.\n\r"),
                );
            }
            stage.tell(me, Line::Colored(b"For help, type: $CRcharge help$CN.\n\r"));
        }
        b"help" => {
            for line in [
                "To start absorbing elemental spells, type $CRcharge on$CN.\n\r",
                "To stop absorbing elemental spells, type $CRcharge off$CN.\n\r",
                "To see what spells you have charged, type $CRcharge rep$CN.\n\r",
                "For this help screen, type $CRcharge help$CN.\n\r",
            ] {
                stage.tell(me, Line::Colored(line.as_bytes()));
            }
        }
        b"rep" => report(stage, me),
        b"off" if on => {
            stage.world_mut().takes_charges(me, false);
            stage.tell(
                me,
                Line::Colored(b"You are no longer absorbing elemental spells.\n\r"),
            );
        }
        b"off" => stage.tell(
            me,
            Line::Colored(b"You weren't absorbing elemental spells in the first place!\n\r"),
        ),
        b"on" if on => stage.tell(
            me,
            Line::Colored(b"You are already absorbing elemental spells.\n\r"),
        ),
        b"on" => start(stage, me, able),
        _ => stage.tell(
            me,
            Line::Colored(b"Illegal argument: type $CRcharge help$CN for help.\n\r"),
        ),
    }
}

fn report(stage: &mut impl Stage, me: CharacterId) {
    let Some(charges) = stage.world().absorption(me).copied() else {
        return stage.tell(
            me,
            Line::Colored(b"You aren't absorbing elemental spells, so you have no charges.\n\r"),
        );
    };
    stage.tell(
        me,
        Line::Colored(b"You have absorbed the following charges:\n\r"),
    );
    let mut spells = charges.spells().peekable();
    if spells.peek().is_none() {
        stage.tell(me, Line::Colored(b"  You have no charges yet.\n\r"));
    }
    for (spell, direct) in spells {
        let name = spell.terms().name;
        let line = if direct {
            format!("  $CR{name}$CN\n\r")
        } else {
            format!("  {name}\n\r")
        };
        stage.tell(me, Line::Colored(line.as_bytes()));
    }
}

fn start(stage: &mut impl Played, me: CharacterId, able: Able<'_>) {
    const TRIAL: Trial = Trial {
        draw: Draw::Nothing,
        ..usual(0)
    };
    if !able.on_own(stage) {
        stage.tell(
            me,
            Line::Colored(b"You try to absorb elemental spells, but fail horribly.\n\r"),
        );
        let _ = able.draw_first(stage, &TRIAL, |_| Some(Drawn::Badly));
        return;
    }
    stage.world_mut().takes_charges(me, true);
    let _: Drawn = able.draw(stage, &TRIAL);
    stage.tell(
        me,
        Line::Colored(b"You are now absorbing elemental spells.\n\r"),
    );
    stage.world_mut().holds_back(me, ROUND);
}

pub(crate) fn notice(stage: &mut impl Stage, taken: Collected) {
    match taken {
        Collected::RanOut(who) => stage.tell(
            who,
            Line::Colored(b"Your elemental absorbtion has run out!\n\r"),
        ),
        Collected::Took { who, from, full } => {
            for (caster, spell, direct) in from {
                let name = fight::name_of(stage.world(), caster);
                let spell = spell.terms().name.as_bytes();
                let mut line = if direct {
                    [
                        b"You absorb the full brunt of ".as_slice(),
                        &name,
                        b"'s ",
                        spell,
                        b"!\n\r",
                    ]
                    .concat()
                } else {
                    [
                        b"You absorb ".as_slice(),
                        &name,
                        b"'s left over ",
                        spell,
                        b" energy.\n\r",
                    ]
                    .concat()
                };
                line.truncate(4095);
                stage.tell(who, Line::Colored(&line));
            }
            if full {
                stage.tell(
                    who,
                    Line::Colored(b"$CRYou can't absorb any more elemental spells.$CN\n\r"),
                );
            }
        }
    }
}

pub(crate) fn release(stage: &mut impl Magic, working: Working, target: CharacterId, all: bool) {
    let caster = working.caster;
    let count = i32::from(working.level) * 3 / 4;
    while let Some((spell, sides, strength)) = stage.world_mut().spends_charge(caster) {
        let points = strength * stage.random().dice(count, sides);
        let fate = stage.hurt(caster, target, points, Means::Skill(spell));
        if !all || fate == Fate::Died || stage.world().character(target).is_none() {
            break;
        }
    }
}
