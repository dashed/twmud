//! What ends effects before their time, and takes flags away whatever gives them.
//!
//! None of this looks at who gives a flag. So somebody with a ring of invisibility is seen after an
//! attack although they still wear it, and a fire giant has no shield any more after a dispel.

use crate::world::flags::{AffectFlags, MoreAffectFlags};
use crate::world::template::{Effect as Magic, MOST_EFFECTS};

use super::change::Flags;
use super::lasting::Lasts;
use super::texts;
use super::{Besides, Effects};

// Spells and skills, by their numbers in spells.h.
const INVISIBILITY: i16 = 29;
const CAMOUFLAGE: i16 = 80;
const CHAMELEON: i16 = 166;
const SNEAK: i16 = 45;
const SANCTUARY: i16 = 36;
const FIRESHIELD: i16 = 81;
const SLEEP: i16 = 38;

const fn first(flags: AffectFlags) -> Flags {
    Flags {
        affected: flags,
        ..Flags::NONE
    }
}

const fn second(flags: MoreAffectFlags) -> Flags {
    Flags {
        more: flags,
        ..Flags::NONE
    }
}

/// The spells that dispel magic ends. Each has a text for that.
const DISPELLED: [i16; 42] = [
    1, 3, 4, 17, 19, 29, 33, 36, 39, 44, 54, 56, 59, 62, 68, 69, 73, 81, 222, 225, 231, 223, 224,
    84, 86, 105, 141, 163, 92, 79, 164, 94, 96, 106, 80, 38, 212, 214, 213, 205, 208, 211,
];

/// The flags that dispel magic takes away one by one, and what is read then.
const DISPELLED_FLAGS: [(Flags, &str); 8] = [
    (
        first(AffectFlags::SANCTUARY),
        "You don't feel so invulnerable anymore.",
    ),
    (
        first(AffectFlags::FIRESHIELD),
        "You don't feel so fiery anymore.",
    ),
    (
        second(MoreAffectFlags::HASTE),
        "You don't feel so fast anymore.",
    ),
    (
        second(MoreAffectFlags::ELECSHIELD),
        "You are not crackling anymore.",
    ),
    (
        second(MoreAffectFlags::POISONSHIELD),
        "You are not shielded in poison anymore.",
    ),
    (
        second(MoreAffectFlags::ENERGYSHIELD),
        "You are not energized anymore.",
    ),
    (
        second(MoreAffectFlags::COLDSHIELD),
        "You are not freezing anymore.",
    ),
    (
        second(MoreAffectFlags::ACIDSHIELD),
        "You are not acidic anymore.",
    ),
];

/// What dispel magic did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dispelled {
    /// Read by whom it was cast on, a line each.
    pub texts: Vec<String>,
    /// Whether a monster takes it for an attack. It does if it had a sanctuary or a shield, even if
    /// it keeps them.
    pub provokes: bool,
}

/// Somebody invisible strikes: `appear` in fight.c. What gave the flag stays if it is not the
/// spell, and gives it no more until it is put on again.
pub fn appear(effects: &mut Effects) {
    effects.end_all_of(INVISIBILITY);
    effects.clear(first(AffectFlags::INVISIBLE));
}

/// A fight begins, for both sides: `set_fighting` in fight.c. Nobody hides or sneaks then.
/// What they read, a line each.
pub fn show_themselves(effects: &mut Effects, besides: Besides) -> Vec<&'static str> {
    let mut texts = Vec::new();
    for disguise in [CHAMELEON, CAMOUFLAGE] {
        if effects.any_of(disguise) {
            effects.end_all_of(disguise);
            texts.push("You reveal yourself...");
        }
    }
    for (flag, text) in [
        (AffectFlags::HIDE, "You come out of hiding..."),
        (AffectFlags::SNEAK, "You stop sneaking..."),
    ] {
        if takes_away(effects, first(flag), besides) {
            texts.push(text);
        }
    }
    texts
}

/// Whoever begins to fight, and did not fight before, wakes up from a spell.
pub fn wake_up(effects: &mut Effects, besides: Besides) {
    if effects.flags(besides).affected.has(AffectFlags::SLEEP) {
        effects.end_all_of(SLEEP);
    }
}

/// A fight is over: `stop_fighting` in fight.c. True if they were berserk.
pub fn calm_down(effects: &mut Effects, besides: Besides) -> bool {
    takes_away(effects, first(AffectFlags::BERSERK), besides)
}

/// Caught in a faerie fog: `spell_faerie_fog` in magic.c. True if it reveals them.
pub fn reveal(effects: &mut Effects, besides: Besides) -> bool {
    let mut found = false;
    for (spell, flag) in [
        (INVISIBILITY, AffectFlags::INVISIBLE),
        (CHAMELEON, AffectFlags::HIDE),
        (SNEAK, AffectFlags::SNEAK),
    ] {
        found |= effects.any_of(spell);
        effects.end_all_of(spell);
        found |= takes_away(effects, first(flag), besides);
    }
    found
}

/// Somebody comes into a room, and is the first of these people there, each with their flags.
/// Continual light and continual darkness take each other away: `AffRoomContDark` and
/// `AffRoomContLight` in db.relate.c. Whoever brings one takes the other from all who have it, also
/// from themselves, and pays with what they brought.
///
/// Who loses which flag, one after the other.
pub fn meet<W: Copy>(people: impl IntoIterator<Item = (W, AffectFlags)>) -> Vec<(W, AffectFlags)> {
    const LIGHT: AffectFlags = AffectFlags::CONTINUAL_LIGHT;
    const DARK: AffectFlags = AffectFlags::CONTINUAL_DARK;
    let mut people = people.into_iter().peekable();
    let Some((newcomer, flags)) = people.peek().copied() else {
        return Vec::new();
    };
    let (brings, takes) = match () {
        () if flags.has(DARK) => (DARK, LIGHT),
        () if flags.has(LIGHT) => (LIGHT, DARK),
        () => return Vec::new(),
    };
    let have = people.filter(|(_, flags)| flags.has(takes));
    let mut lose: Vec<_> = have.map(|(who, _)| (who, takes)).collect();
    if !lose.is_empty() {
        lose.push((newcomer, brings));
    }
    lose
}

/// `APPLY_SPELL` in structs.h
const FLAGS: i16 = 29;

/// An item that is worn gives this flag no more, for good: `KillAffectObjOnChar` in db.relate.c.
/// How many times its magic fades, which is more than once if it gave the flag more than once.
pub fn fade(magic: &mut [Magic; MOST_EFFECTS], flag: AffectFlags) -> usize {
    let flag = flag.0.cast_signed();
    let (mut times, mut at) = (0, 0);
    while at < MOST_EFFECTS {
        let one = &mut magic[at];
        if one.on != FLAGS || one.by & flag == 0 {
            at += 1;
            continue;
        }
        times += 1;
        one.by &= !flag;
        // Those after one that is empty move up a place.
        if one.by == 0 {
            *one = Magic::default();
            magic[at..].rotate_left(1);
        }
    }
    times
}

/// Takes a flag away if it is there.
fn takes_away(effects: &mut Effects, flag: Flags, besides: Besides) -> bool {
    let there = shows(effects, flag, besides);
    if there {
        effects.clear(flag);
    }
    there
}

fn shows(effects: &Effects, flag: Flags, besides: Besides) -> bool {
    let flags = effects.flags(besides);
    flags.without(flag) != flags
}

/// Dispel magic: `spell_dispel_magic` in magic.c. `resists` is asked for each spell and each
/// shield in turn, with the effects that are left then: what has ended may have helped.
pub fn dispel(
    effects: &mut Effects,
    besides: Besides,
    mut resists: impl FnMut(&Effects) -> bool,
) -> Dispelled {
    let mut dispelled = Dispelled::default();
    // Those of the same spell that are listed together get one chance.
    let mut turn = effects.list().first().map(|(id, _)| *id);
    while let Some(id) = turn {
        let mut rest = effects.list().iter().skip_while(|(its, _)| *its != id);
        let (_, effect) = rest.next().expect("only others were ended");
        let (of, lasts) = (effect.of, effect.lasts);
        turn = rest.find(|(_, other)| other.of != of).map(|(id, _)| *id);
        if !DISPELLED.contains(&of) {
            continue;
        }
        dispelled.provokes |= of == SANCTUARY || of == FIRESHIELD;
        if !resists(effects) && !matches!(lasts, Lasts::Mana { form: true, .. }) {
            dispelled.texts.extend(texts::text(of).map(String::from));
            effects.end_all_of(of);
        }
    }
    for (flag, text) in DISPELLED_FLAGS {
        if shows(effects, flag, besides) {
            dispelled.provokes = true;
            if !resists(effects) {
                effects.clear(flag);
                dispelled.texts.push(text.to_owned());
            }
        }
    }
    dispelled
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_spell_that_is_dispelled_has_a_text() {
        for of in DISPELLED {
            assert!(texts::text(of).is_ok(), "{of}");
        }
    }
}
