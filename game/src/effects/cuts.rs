//! What ends effects before their time, and takes flags away whatever gives them.
//!
//! None of this looks at who gives a flag. So somebody with a ring of invisibility is seen after an
//! attack although they still wear it, and a fire giant has no shield any more after a dispel.

use crate::world::flags::{AffectFlags, MoreAffectFlags};
use crate::world::template::{Effect as Magic, MOST_EFFECTS};

use super::change::Flags;
use super::lasting::Lasts;
use super::texts::{self, NoText};
use super::{Besides, EffectId, Effects};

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

/// The flags that dispel magic takes away one by one, and what is read then by whoever had it and by
/// the others in the room.
const DISPELLED_FLAGS: [(Flags, &str, &str); 8] = [
    (
        first(AffectFlags::SANCTUARY),
        "You don't feel so invulnerable anymore.",
        "The white glow around $n's body fades.",
    ),
    (
        first(AffectFlags::FIRESHIELD),
        "You don't feel so fiery anymore.",
        "The red glow around $n's body fades.",
    ),
    (
        second(MoreAffectFlags::HASTE),
        "You don't feel so fast anymore.",
        "$n does not appear to be moving so fast.",
    ),
    (
        second(MoreAffectFlags::ELECSHIELD),
        "You are not crackling anymore.",
        "$n does not appear to be crackling anymore.",
    ),
    (
        second(MoreAffectFlags::POISONSHIELD),
        "You are not shielded in poison anymore.",
        "$n does not appear to be shielded with poison anymore.",
    ),
    (
        second(MoreAffectFlags::ENERGYSHIELD),
        "You are not energized anymore.",
        "$n does not appear to be energized anymore.",
    ),
    (
        second(MoreAffectFlags::COLDSHIELD),
        "You are not freezing anymore.",
        "$n does not appear to be freezing anymore.",
    ),
    (
        second(MoreAffectFlags::ACIDSHIELD),
        "You are not acidic anymore.",
        "$n does not appear to be acidic anymore.",
    ),
];

/// Dispel magic on its way through all that somebody is under: `spell_dispel_magic` in magic.c.
///
/// First comes each spell, the newest first, and then each shield, whatever gives it. Spells of the
/// same kind that are listed together get one chance. What is together is seen when their turn comes:
/// what stood between two of them may have ended until then.
#[derive(Debug)]
pub struct Dispelling(Turn);

#[derive(Debug)]
enum Turn {
    /// This one is next.
    Spell(EffectId),
    /// Its place in [`DISPELLED_FLAGS`].
    Flag(usize),
}

/// One thing that dispel magic tries to end, once: only [`Dispelling::next`] makes them, and what
/// ends it uses it up.
///
/// ```compile_fail,E0382
/// use game::{effects::cuts::Dispels, world::live::EffectsMut};
/// fn twice(effects: &mut EffectsMut, one: Dispels) {
///     effects.dispel(one);
///     effects.dispel(one);
/// }
/// ```
/// ```
/// # use game::{effects::cuts::Dispels, world::live::EffectsMut};
/// # fn once(effects: &mut EffectsMut, one: Dispels) {
/// effects.dispel(one);
/// # }
/// ```
#[derive(Debug)]
pub struct Dispels(Tries);

#[derive(Debug)]
enum Tries {
    /// All of a spell, of which this is one. In vain if it is one of the forms that a psionicist
    /// takes on.
    Spell {
        one: EffectId,
        of: i16,
        is_a_form: bool,
    },
    /// Its place in [`DISPELLED_FLAGS`].
    Flag(usize),
}

/// What is read when dispel magic ends something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fades {
    /// By whoever was under it, without the end of the line.
    pub own: Result<&'static str, NoText>,
    /// By the others in the room.
    pub others: &'static str,
    /// Those who do not see whom it is about read nothing.
    pub hidden: bool,
}

/// Somebody invisible strikes: `appear` in fight.c. What gave the flag stays if it is not the
/// spell, and gives it no more until it is put on again.
pub fn appear(effects: &mut Effects) {
    effects.end_all_of(INVISIBILITY);
    effects.clear(first(AffectFlags::INVISIBLE));
}

/// How somebody keeps from being seen until a fight begins. Whoever strikes throws all of them off,
/// and so does whoever is struck: `set_fighting` in fight.c.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disguise {
    Chameleon,
    Camouflage,
    Hiding,
    Sneaking,
}

impl Disguise {
    /// In the order in which they go.
    pub const ALL: [Disguise; 4] = [
        Disguise::Chameleon,
        Disguise::Camouflage,
        Disguise::Hiding,
        Disguise::Sneaking,
    ];

    /// What they read, and what the others in the room do.
    pub fn texts(self) -> (&'static str, &'static str) {
        match self {
            Disguise::Chameleon | Disguise::Camouflage => {
                ("You reveal yourself...\n\r", "$n reveals $mself...")
            }
            Disguise::Hiding => ("You come out of hiding...\n\r", "$n comes out of hiding..."),
            Disguise::Sneaking => ("You stop sneaking...\n\r", "$n stops sneaking..."),
        }
    }
}

/// False if they had no such disguise.
pub fn throw_off(effects: &mut Effects, besides: Besides, disguise: Disguise) -> bool {
    let spell = match disguise {
        Disguise::Chameleon => CHAMELEON,
        Disguise::Camouflage => CAMOUFLAGE,
        Disguise::Hiding => return takes_away(effects, first(AffectFlags::HIDE), besides),
        Disguise::Sneaking => return takes_away(effects, first(AffectFlags::SNEAK), besides),
    };
    let is_under = effects.any_of(spell);
    effects.end_all_of(spell);
    is_under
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

impl Dispelling {
    pub fn new(effects: &Effects) -> Dispelling {
        Dispelling(match effects.list().first() {
            Some((newest, _)) => Turn::Spell(*newest),
            None => Turn::Flag(0),
        })
    }

    /// What is next of all that is still there. What began since is not among them.
    pub fn next(&mut self, effects: &Effects, besides: Besides) -> Option<Dispels> {
        while let Turn::Spell(next) = self.0 {
            let mut left = effects.list().iter().skip_while(|(id, _)| *id != next);
            let Some((one, effect)) = left.next() else {
                self.0 = Turn::Flag(0);
                break;
            };
            let another = left.find(|(_, other)| other.of != effect.of);
            self.0 = another.map_or(Turn::Flag(0), |(id, _)| Turn::Spell(*id));
            if DISPELLED.contains(&effect.of) {
                return Some(Dispels(Tries::Spell {
                    one: *one,
                    of: effect.of,
                    is_a_form: matches!(effect.lasts, Lasts::Mana { form: true, .. }),
                }));
            }
        }
        while let Turn::Flag(flag) = self.0 {
            let (what, ..) = DISPELLED_FLAGS.get(flag)?;
            self.0 = Turn::Flag(flag + 1);
            if shows(effects, *what, besides) {
                return Some(Dispels(Tries::Flag(flag)));
            }
        }
        None
    }
}

impl Dispels {
    /// Whether a monster takes it for an attack, even if it keeps what it has.
    pub fn provokes(&self) -> bool {
        match self.0 {
            Tries::Spell { of, .. } => of == SANCTUARY || of == FIRESHIELD,
            Tries::Flag(_) => true,
        }
    }

    /// What is read of it, before it ends. None if it does not.
    pub fn fades(&self) -> Option<Fades> {
        match self.0 {
            Tries::Spell {
                is_a_form: true, ..
            } => None,
            Tries::Spell { of, .. } => Some(Fades {
                own: texts::text(of),
                others: "Some of the magic around $n's body fades.",
                hidden: true,
            }),
            Tries::Flag(flag) => {
                let (_, own, others) = DISPELLED_FLAGS[flag];
                Some(Fades {
                    own: Ok(own),
                    others,
                    hidden: false,
                })
            }
        }
    }
}

/// Dispel magic ends this, if it has not ended since.
pub fn dispel(effects: &mut Effects, what: Dispels) {
    match what.0 {
        Tries::Spell {
            is_a_form: true, ..
        } => (),
        Tries::Spell { one, of, .. } => {
            if effects.get(one).is_some() {
                effects.end_all_of(of);
            }
        }
        Tries::Flag(flag) => effects.clear(DISPELLED_FLAGS[flag].0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{change::Change, lasting::Effect};

    #[test]
    fn each_spell_that_is_dispelled_has_a_text() {
        for of in DISPELLED {
            assert!(texts::text(of).is_ok(), "{of}");
        }
    }

    const BESIDES: Besides = Besides {
        own: Flags::NONE,
        worn: &[],
    };

    fn spell(of: i16) -> Effect {
        Effect {
            of,
            left: 5,
            change: Change::default(),
            lasts: Lasts::Hours,
            bonus: 0,
            caster: None,
        }
    }

    /// Between its turn and its end a spell can end otherwise, and another of the same kind begin.
    #[test]
    fn what_began_since_is_not_dispelled() {
        let armor = spell(DISPELLED[0]);
        for goes_on in [true, false] {
            let mut effects = Effects::default();
            let first = effects.begin(armor);
            let mut dispelling = Dispelling::new(&effects);
            let one = dispelling.next(&effects, BESIDES).unwrap();
            if !goes_on {
                assert!(effects.end(first));
                effects.begin(armor);
            }
            dispel(&mut effects, one);
            assert_eq!(effects.any_of(armor.of), !goes_on);
            assert!(dispelling.next(&effects, BESIDES).is_none());
        }
    }

    /// Of sleep, armor, sleep and armor, the second armor has a chance of its own only if a sleep
    /// still stands between the two when the first one has its turn.
    #[test]
    fn what_is_together_has_one_chance() {
        let [armor, sleep] = [DISPELLED[0], SLEEP].map(spell);
        for (ends, turns) in [
            (None, vec![SLEEP, armor.of, SLEEP, armor.of]),
            (Some(0), vec![SLEEP, armor.of]),
            (Some(1), vec![SLEEP, armor.of, SLEEP]),
            (Some(2), vec![SLEEP, armor.of, SLEEP, armor.of]),
        ] {
            let mut effects = Effects::default();
            for one in [armor, sleep, armor, sleep] {
                effects.begin(one);
            }
            let mut dispelling = Dispelling::new(&effects);
            let mut had = Vec::new();
            while let Some(one) = dispelling.next(&effects, BESIDES) {
                let Tries::Spell { of, .. } = one.0 else {
                    panic!("{one:?}")
                };
                had.push(of);
                if ends == Some(had.len() - 1) {
                    dispel(&mut effects, one);
                }
            }
            assert_eq!(had, turns, "{ends:?} ends");
        }
    }
}
