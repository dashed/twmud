//! How a monster does something that its table has: the functions `pre_...` in engprecall.c.
//!
//! It casts a spell with other words than a player, and the spell works as any other does. The shields that
//! last while a player has the mana for them it has for good. A skill it uses like a player who has typed
//! the command.

use crate::effects::change::{Flags, On as Changes};
use crate::find::unseen::real_names;
use crate::following::{Obeying, order};
use crate::pulse::ROUND;
use crate::random::Random;
use crate::skills::feats::{self, SHIELDED};
use crate::skills::{Played, Skill};
use crate::spells::gives::{Both, By, GIFT, Gift, Step, Who, seen, sets};
use crate::spells::working::Fate;
use crate::spells::{monster_casts, of_a_monster};
use crate::telling::{Act, Telling, To};
use crate::world::flags::{AffectFlags, MoreAffectFlags};
use crate::world::live::{CharacterId, Unbound};

/// Nothing here knows yet how a monster does this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotHere(pub Skill);

enum Way {
    /// The others see this if they see it at all, and then the spell works.
    Casts(Option<&'static str>, On),
    /// The same, and all that obey it are told to look after it, the one that this calls as well.
    Calls(&'static str),
    /// The others see this, and it has these flags until something takes them away.
    Has(&'static str, Flags),
    /// By chance, and at a price that is not the one of the list.
    Attempts(&'static Attempt),
    /// The command of a player, with this behind it.
    Uses(Named),
    /// By the short description: the guard sees the body it helps.
    UsesDescription,
    /// The same with nothing behind it, and all that obey it are told to look after it.
    CallsBySkill,
}

enum On {
    /// What it is of use for.
    Target,
    /// The monster itself in any case.
    Itself,
}

enum Named {
    Nobody,
    Itself,
    /// Whom it is of use for. If it fights already, it names nobody and goes on with that one.
    Target,
    /// Whom it is of use for, also while it fights.
    TargetInAnyCase,
}

/// As likely to go well as it knows it, and two rounds long either way.
struct Attempt {
    /// So much mana it takes if it goes well, and so much if not.
    well: i32,
    badly: i32,
    /// These happen if it goes well.
    steps: &'static [Step],
}

const VANISHES: Attempt = Attempt {
    well: 10,
    badly: 5,
    steps: &[
        seen(Who::Actor, "$n suddenly disappears!"),
        sets(Who::Actor, AffectFlags::INVISIBLE),
    ],
};

const SHIELDS_ITSELF: Attempt = Attempt {
    well: 30,
    badly: 15,
    steps: &[
        seen(
            Who::Actor,
            "$n is surounded by a magical globe which is tranparent.",
        ),
        Step::Gift(Gift {
            on: Changes::Resistant,
            by: By::Level(|_| SHIELDED.0 as i32),
            mana: 10,
            is_another: true,
            ..GIFT
        }),
    ],
};

const fn casts(says: &'static str) -> Way {
    Way::Casts(Some(says), On::Target)
}

const fn casts_at_itself(says: &'static str) -> Way {
    Way::Casts(Some(says), On::Itself)
}

const SAYS_NOTHING: Way = Way::Casts(None, On::Target);

const fn has(says: &'static str, affected: AffectFlags) -> Way {
    Way::Has(
        says,
        Flags {
            affected,
            ..Flags::NONE
        },
    )
}

const fn has_more(says: &'static str, more: MoreAffectFlags) -> Way {
    Way::Has(
        says,
        Flags {
            more,
            ..Flags::NONE
        },
    )
}

/// The tables and the rescue attempted by a city guard.
const fn way(what: Skill) -> Option<Way> {
    Some(match what {
        Skill::Vanish => Way::Attempts(&VANISHES),
        Skill::SpellShield => Way::Attempts(&SHIELDS_ITSELF),
        Skill::Sneak
        | Skill::Hide
        | Skill::Berserk
        | Skill::IllusionaryShroud
        | Skill::Tolerance => Way::Uses(Named::Nobody),
        Skill::Bash
        | Skill::Blast
        | Skill::Disarm
        | Skill::Kick
        | Skill::Stun
        | Skill::Thrust
        | Skill::Trip
        | Skill::WarCry => Way::Uses(Named::Target),
        Skill::Rescue => Way::UsesDescription,
        Skill::Backstab => Way::Uses(Named::TargetInAnyCase),
        Skill::LayHands => Way::Uses(Named::Itself),
        Skill::PhantasmalKiller => Way::CallsBySkill,
        Skill::AnimalSummoning => {
            Way::Calls("$n conjures assistance from the wilds with an utterance of 'ansum'.")
        }
        Skill::AcidBlast => {
            casts("The air reeks with noxious fumes as $n utters the words 'acid blast'.")
        }
        Skill::AcidRain => casts("The skies darken as $n utters the words 'acid rain'."),
        Skill::AcidShield => has_more(
            "$n throws up an erroding barrier, and is now protected by a 'acidshield'.",
            MoreAffectFlags::ACIDSHIELD,
        ),
        Skill::Blindness => {
            casts("$n conjures a blast of intense light with an utterance of 'blindness'.")
        }
        Skill::BurningHands => {
            casts("The hands of $n blast searing flames with the words 'burning hands'.")
        }
        Skill::CallLightning => {
            casts("Electricity flies as $n beckons to the skies with 'call lightning'.")
        }
        Skill::Camouflage => {
            casts("$n fades into the foliage and treads silently with the word 'camouflage'.")
        }
        Skill::ChainElectrocution => {
            casts("Sparks fly as $n utters the words 'chain electrocution'.")
        }
        Skill::ChillTouch => {
            casts("The fingers of $n turn ice blue with an invocation of 'chill touch'.")
        }
        Skill::ColdShield => has_more(
            "$n throws up a wall of ice, and is now protected by a 'coldshield'.",
            MoreAffectFlags::COLDSHIELD,
        ),
        Skill::CreepingDoom => SAYS_NOTHING,
        Skill::CureCritic => casts_at_itself("$n rejuvenates with the words 'cure critic'."),
        Skill::CureLight => casts_at_itself("$n rejuvenates with the words 'cure light'."),
        Skill::CureSerious => casts_at_itself("$n rejuvenates with the words 'cure serious'."),
        Skill::Curse => casts("$n spits and froths while screaming the word 'curse'."),
        Skill::Disintegrate => {
            casts("$n wreaks havoc at the molecular level with the word 'disintegrate'.")
        }
        Skill::DispelMagic => {
            casts("$n dissolves some magic with an invocation of 'dispel magic'.")
        }
        Skill::Earthquake => {
            casts("The ground trembles as $n calls upon natural forces with 'earthquake'.")
        }
        Skill::ElectricFire => {
            casts("$n creates a mass of crackling flame with an utterance of 'electric fire'.")
        }
        Skill::ElectricShield => has_more(
            "$n throws up a wall of sparks, and is now protected by a 'elecshield'.",
            MoreAffectFlags::ELECSHIELD,
        ),
        Skill::Electrocute => {
            casts("$n builds up a great charge of electricity with the word 'electrocute'.")
        }
        Skill::EnergyDrain => {
            casts("The eyes of $n become dark and sinister with the words 'energy drain'.")
        }
        Skill::EnergyShield => has_more(
            "$n starts generating power, and is now protected by a 'energyshield'.",
            MoreAffectFlags::ENERGYSHIELD,
        ),
        Skill::FaerieFire => {
            casts("$n calls upon magical faeries for aid with the words 'faerie fire'.")
        }
        Skill::Fear => casts_at_itself("$n exploits hidden terrors with the word 'fear'."),
        Skill::FireShield => has(
            "$n throws up a wall of flame, and is now protected by a 'fireshield'.",
            AffectFlags::FIRESHIELD,
        ),
        Skill::FireWind => casts("$n creates a blast of flaming wind with the words 'fire wind'."),
        Skill::Fireball => casts("With power of mind and hand, $n lets fly a massive 'fireball'."),
        Skill::Flamestrike => {
            casts("$n brings forth a blast of fire with an utterance of 'flamestrike'.")
        }
        Skill::FrostCloud => {
            casts("$n creates a cloud of searing cold with the words 'frost cloud'.")
        }
        Skill::Geyser => SAYS_NOTHING,
        Skill::HarmfulTouch => {
            casts("$n reaches out with a black hand after uttering 'harmful touch'.")
        }
        Skill::Heal => casts_at_itself("$n casts 'heal'."),
        Skill::IceStorm => {
            casts("The air freezes with flying ice as $n utters the words 'ice storm'.")
        }
        Skill::Implode => casts("$n conjure crushing forces with the words 'implode'."),
        Skill::Invisibility => has(
            "$n vigorously gestures, becoming 'invisible'.",
            AffectFlags::INVISIBLE,
        ),
        Skill::LavaStorm => casts("Lava erupts from below."),
        Skill::ManaShield => has_more(
            "$n starts magnetism, and is now protected by a 'manashield'.",
            MoreAffectFlags::MANASHIELD,
        ),
        Skill::MoveShield => has_more(
            "$n starts radiating, and is now protected by a 'moveshield'.",
            MoreAffectFlags::MOVESHIELD,
        ),
        Skill::Paralyze => {
            casts("The air seems to thicken and solidify as $n utters the word 'paralyze'.")
        }
        Skill::Poison => casts("$n calls upon all that is noxious with an utterance of 'poison'."),
        Skill::PoisonGas => {
            casts("$n exhales a thick noxious fog with an utterance of 'poison gas'.")
        }
        Skill::PoisonShield => has_more(
            "$n throws up a wall of snakes, and is now protected by a 'poisonshield'.",
            MoreAffectFlags::POISONSHIELD,
        ),
        Skill::RemoveCurse => casts_at_itself("$n recovers with the words 'remove curse'."),
        Skill::RemovePoison => {
            casts_at_itself("$n drives off the impurities within with the words 'remove poison'.")
        }
        Skill::Rupture => casts("$n conjure explosive force with the word 'rupture'."),
        Skill::Sanctuary => has(
            "Drawing upon inner strength, $n is now protected by 'sanctuary'.",
            AffectFlags::SANCTUARY,
        ),
        Skill::ShockingGrasp => {
            casts("Electricity crackles from the hands of $n with the words 'shocking grasp'.")
        }
        Skill::Sleep => {
            casts("With a soothing and relaxed voice, $n softly utters the word 'sleep'.")
        }
        Skill::Sunray => SAYS_NOTHING,
        Skill::Thorn => casts("$n calls to the plants for aid with the word 'thorn'."),
        Skill::VampireShield => has_more(
            "$n grows some deadly fangs, and is now protected by a 'vampshield'.",
            MoreAffectFlags::VAMPSHIELD,
        ),
        Skill::VampyricTouch => casts(
            "$n grins evilly and reaches out with clawed hands after uttering 'vampyric touch'.",
        ),
        Skill::Vine => casts("The ground rumbles as $n utters the word 'vine'."),
        Skill::Weakness => {
            casts("$n drains the strength of others with an utterance of 'weakness'.")
        }
        Skill::Web => casts("Fine sticky strands fly outward as $n utters the word 'web'."),
        Skill::WindStorm => {
            casts("The winds reach hurricane proportions as $n utters the words 'wind storm'.")
        }
        Skill::Wither => casts("$n attacks the living flesh with the word 'decay'."),
        _ => return None,
    })
}

/// The same choice as in goes_off. A skill used like a command needs a feat, too.
pub(super) const fn can_use(what: Skill) -> bool {
    match way(what) {
        Some(Way::Uses(_) | Way::UsesDescription | Way::CallsBySkill) => {
            feats::feat(what).is_some()
        }
        Some(_) => true,
        None => false,
    }
}

// The city guard can also call this one from outside the tables.
const _: () = assert!(can_use(Skill::Rescue));

/// Whoever acts here does it now, and this is whom it is of use for. Nothing has happened if nothing
/// here can do it yet.
pub fn goes_off(
    stage: &mut (impl Played + Obeying),
    what: Skill,
    target: CharacterId,
) -> Result<(), NotHere> {
    let who = stage.player();
    match way(what).ok_or(NotHere(what))? {
        Way::Casts(says, On::Target) => lets_out(stage, what, says, target),
        Way::Casts(says, On::Itself) => lets_out(stage, what, says, who),
        Way::Calls(says) => calls(stage, what, says, target),
        Way::Has(says, flags) => {
            stage.act(&Act::new(says, who).hidden(), To::Room);
            // None of them takes a bond with somebody.
            let (flags, _) = Unbound::split(flags);
            if let Some(mut effects) = stage.world_mut().effects_mut(who) {
                effects.set(flags);
            }
        }
        Way::Attempts(attempt) => tries(stage, what, attempt),
        Way::UsesDescription => {
            feats::by_description(stage, what, target).map_err(|_| NotHere(what))?
        }
        Way::Uses(named) => {
            let world = stage.world();
            let whom = match named {
                Named::Nobody => None,
                Named::Itself => Some(who),
                Named::Target => world.opponent(who).is_none().then_some(target),
                Named::TargetInAnyCase => Some(target),
            };
            let names = whom.map(|whom| real_names(world, whom)).unwrap_or_default();
            let name = names.to_vec();
            feats::uses(stage, what, &name).map_err(|_| NotHere(what))?;
        }
        Way::CallsBySkill => {
            feats::uses(stage, what, b"").map_err(|_| NotHere(what))?;
            are_to_guard(stage, who);
        }
    }
    Ok(())
}

/// All that obey it look after it from now on.
fn are_to_guard(stage: &mut (impl Played + Obeying), who: CharacterId) {
    // semguard: -commands-through-interpret -- nobody typed it: the server calls `do_order` here as well
    order(stage, who, b"followers guard on");
}

/// All the followers get the order, including those just summoned.
pub(in crate::monsters) fn calls(
    stage: &mut (impl Played + Obeying),
    what: Skill,
    says: &'static str,
    target: CharacterId,
) {
    let who = stage.player();
    lets_out(stage, what, Some(says), target);
    are_to_guard(stage, who);
}

/// The spell works on that one.
pub(in crate::monsters) fn lets_out(
    stage: &mut impl Played,
    what: Skill,
    says: Option<&'static str>,
    on: CharacterId,
) {
    let who = stage.player();
    if let Some(says) = says {
        stage.act(&Act::new(says, who).hidden(), To::Room);
    }
    // Whoever dies of it is gone, and there is nothing else to do to them here.
    let _: Fate = monster_casts(stage, who, what, on);
}

fn tries(stage: &mut impl Played, what: Skill, attempt: &Attempt) {
    let who = stage.player();
    let known = stage.world().skill_of(who, what).unwrap_or(0);
    let goes_well = stage.random().number(1, 101) <= known.into();
    if goes_well {
        stage.world_mut().pay_mana(who, attempt.well);
        let both = Both::of_skill(of_a_monster(stage.world(), who, what, who), who, 0, false);
        both.go_on(stage, attempt.steps);
    } else {
        stage.world_mut().pay_mana(who, attempt.badly);
    }
    stage.world_mut().holds_back(who, 2 * ROUND);
}
