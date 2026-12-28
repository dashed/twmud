//! What Kani proves for every value: `conformance/prove.sh`.

use super::{Able, Draw, Drawn, Mana, Refusal, Scene, Trial, User, decides_by};
use crate::class::{ClassSet, Classes, Levels};
use crate::pulse::ROUND;
use crate::random::{Chances, Random};
use crate::sight::View;
use crate::skills::{Known, Modifiers, Skill, Targets, Terms};
use crate::spells::target::{Aim, Around, Target, Where};
use crate::telling::{Attention, Connections, Noticed};
use crate::world::live::{CharacterId, RoomId, World};
use rules::position::Position;

/// Of any skill that there could be, not only those of the table.
fn any_terms() -> Terms {
    Terms {
        name: "",
        wait: 0,
        position: Position::Standing,
        mana: kani::any(),
        targets: Targets(kani::any()),
        modifiers: Modifiers(0),
        learning: 0,
        is_cast: false,
        levels: Levels(kani::any()),
    }
}

fn any_user() -> User {
    User {
        is_charmed: kani::any(),
        is_a_gods: kani::any(),
        is_a_monsters: kani::any(),
        classes: Classes {
            set: ClassSet(kani::any()),
            levels: Levels(kani::any()),
        },
        mana: kani::any(),
        in_peace: kani::any(),
    }
}

/// Whoever may use a skill has its base price in mana. A second limb costs the same again,
/// even if that takes them below zero.
#[kani::proof]
fn whoever_may_use_a_skill_can_pay_for_it() {
    let terms = any_terms();
    let user = any_user();
    let known: Known = kani::any();
    let (mana, asked): (Mana, i32) = (kani::any(), terms.mana.into());
    let price = mana.of(&terms);
    let lacks = if mana == Mana::Twice { asked } else { 0 };
    assert!((0..=asked + lacks).contains(&price));

    // A single draw can cost the whole amount on success or half on failure.
    // Even an odd cost rounds down when it goes badly.
    let trial = super::super::feats::usual(0);
    assert_eq!(trial.well.mana.of(&terms), asked);
    assert_eq!(trial.badly.mana.of(&terms) * 2 + asked % 2, asked);

    let is_violent = terms.targets.has(Targets::VIOLENT);
    let is_free = !user.is_charmed || user.is_a_gods;
    let has_level = user.is_a_monsters || user.classes.levels.reach(&terms.levels);
    let has_mana = user.mana >= asked;
    let may = user.may_use(&terms, known);
    let refused = match (
        is_free,
        known.0,
        has_level,
        is_violent && user.in_peace,
        has_mana,
    ) {
        (false, ..) => Some(Refusal::Charmed),
        (_, 0, ..) => Some(Refusal::Untrained),
        (_, _, false, ..) => Some(Refusal::Lost),
        (_, _, _, true, _) => Some(Refusal::InPeace),
        (_, _, _, _, false) => Some(Refusal::NoMana),
        _ => None,
    };
    kani::cover!(may == Err(Refusal::Lost));
    kani::cover!(may == Err(Refusal::InPeace));
    kani::cover!(may == Err(Refusal::NoMana) && user.mana >= 0);
    kani::cover!(may.is_ok() && price > 0 && user.mana == price);
    kani::cover!(may.is_ok() && user.mana < price);
    let expected = match mana {
        Mana::Twice => asked + asked,
        Mana::All => asked,
        Mana::Half => asked / 2,
        Mana::Nothing => 0,
    };
    assert!(price == expected);
    assert!(may.err() == refused);
    assert!(may.is_err() || user.mana - price >= -lacks);
}

/// Somebody who uses a skill, and all that comes of it for them. Whatever a use asks beyond that is
/// [`unreachable`], and Kani sees to it.
struct Alone {
    user: User,
    known: Known,
    /// What they draw, whenever they do.
    number: i32,
    highest: i32,
    draws: u32,
    /// How often they have paid, and how much in all.
    payments: u32,
    paid: i32,
    waits: u32,
    waited: u32,
    tried: Option<Skill>,
    /// How often the game checked the connection for a refusal.
    checks: std::cell::Cell<u32>,
}

impl Alone {
    fn any(draw: Draw) -> Alone {
        let highest = match draw {
            Draw::Known | Draw::KnownOrPure | Draw::OnceLess => 101,
            Draw::KnownOfAHundred => 100,
            Draw::Nothing => 0,
        };
        let number = kani::any();
        kani::assume(highest == 0 || (1 <= number && number <= highest));
        Alone {
            user: any_user(),
            known: kani::any(),
            number,
            highest,
            draws: 0,
            payments: 0,
            paid: 0,
            waits: 0,
            waited: 0,
            tried: None,
            checks: std::cell::Cell::new(0),
        }
    }

    fn goes_well(&self, draw: Draw) -> bool {
        let known = i32::from(self.known.0);
        match draw {
            Draw::Known | Draw::KnownOfAHundred => self.number <= known,
            Draw::OnceLess => self.number < known,
            Draw::KnownOrPure => self.number < known || self.user.classes.is_pure(),
            Draw::Nothing => true,
        }
    }

    fn has_done_nothing(&self) -> bool {
        self.draws == 0 && self.payments == 0 && self.waits == 0
    }
}

impl View for Alone {
    fn world(&self) -> &World {
        unreachable!("who uses a skill")
    }
    fn night(&self, _: RoomId) -> bool {
        unreachable!("who uses a skill")
    }
}

impl Connections for Alone {
    /// Whoever is told something is asked for this first, and with nobody connected that is all.
    fn attention(&self, _: CharacterId) -> Attention {
        self.checks.set(self.checks.get() + 1);
        Attention::Away
    }
    fn playing(&self) -> Vec<CharacterId> {
        unreachable!("who uses a skill")
    }
    fn send(&mut self, _: CharacterId, _: &[u8]) {
        unreachable!("who uses a skill")
    }
    fn watches(&self, _: CharacterId) -> bool {
        unreachable!("who uses a skill")
    }
    fn noticed(&mut self, _: CharacterId, _: Noticed) {
        unreachable!("who uses a skill")
    }
    fn keep(&mut self, _: crate::channels::entry::LogLine<'_>) {
        unreachable!("who uses a skill")
    }
}

impl Around for Alone {
    fn find(&self, _: &[u8], _: Where) -> Option<Target<'static>> {
        unreachable!("who uses a skill")
    }
    fn myself(&self) -> CharacterId {
        CharacterId::for_proof()
    }
    fn enemy(&self) -> Option<CharacterId> {
        unreachable!("who uses a skill")
    }
    fn aim(&self, _: CharacterId) -> Aim {
        unreachable!("who uses a skill")
    }
}

impl Random for Alone {
    fn number(&mut self, from: i32, to: i32) -> i32 {
        assert!(from == 1 && to == self.highest);
        self.draws += 1;
        self.number
    }
    fn number_range(&mut self, _: i32, _: i32) -> i32 {
        unreachable!("who uses a skill")
    }
}

impl Chances for Alone {
    fn random(&mut self) -> &mut impl Random {
        self
    }
}

impl crate::actions::FileLog for Alone {
    fn file_log(&mut self, action: crate::actions::Action<'_>) {
        let crate::actions::Action::Tried(who, skill) = action else {
            unreachable!("only can_do here")
        };
        assert!(who == self.myself() && self.tried.is_none());
        assert!(self.checks.get() == 0 && self.has_done_nothing());
        self.tried = Some(skill);
    }
}

impl Scene for Alone {
    fn user(&self) -> User {
        assert!(self.tried.is_some());
        self.user
    }
    fn known(&self, _: Skill) -> Known {
        self.known
    }
    fn waits(&mut self, pulses: u32) {
        self.waits += 1;
        self.waited += pulses;
    }
    fn takes_mana(&mut self, mana: i32) {
        self.payments += 1;
        self.paid += mana;
    }
}

/// The two classes become eligible separately. The command still needs the listed
/// mana in a non-peaceful room, even though its target is chosen as for rescue.
#[kani::proof]
#[kani::unwind(13)]
fn either_class_can_befriend_an_animal() {
    use crate::class::Class;
    use crate::skills::feats::{Whom, feat};

    let skill = Skill::Befriend;
    let entry = feat(skill).unwrap();
    let mut scene = Alone::any(Draw::Known);
    let druid = kani::any();
    let ranger = kani::any();
    let mut levels = Levels::one(Class::Druid, druid);
    levels.0[Class::Ranger as usize] = ranger;
    scene.user.classes.levels = levels;
    scene.user.is_a_monsters = false;
    let user = scene.user;
    let may = (!user.is_charmed || user.is_a_gods)
        && scene.known.0 != 0
        && (druid >= 2 || ranger >= 10)
        && user.mana >= 15
        && !user.in_peace;
    let able = super::decides(&mut scene, skill, b"animal");
    assert!(matches!(entry.whom, Whom::NamedAsFor(Skill::Rescue)));
    assert!(able.is_some() == may);
    assert!(scene.has_done_nothing() && scene.checks.get() == u32::from(!may));
    if let Some(able) = able {
        // Only the first draw. Whether the animal saves depends on the target.
        let rolled = able.number(&mut scene, entry.trial.draw);
        assert!(scene.draws == 1 && scene.payments == 0 && scene.waits == 0);
        assert!((rolled == Drawn::Well) == (scene.number <= i32::from(scene.known.0)));
        kani::cover!(druid == 2 && ranger == 0 && scene.number == i32::from(scene.known.0));
        kani::cover!(druid == 0 && ranger == 10 && scene.number == 101 && user.mana == 15);
    }
    kani::cover!(!may && druid == 1 && ranger == 9 && user.mana >= 15);
}

/// Whoever may use a skill draws once for it, if it is drawn at all, pays once, what the entry says for how
/// it went, and waits once if it says so. A refusal checks the connection once and spends nothing.
/// A skill can ask after a draw that went well what comes of it, and `asks` is the answer to that. If it is
/// None, it has cost nothing.
fn is_paid_once(
    asks: Option<Drawn>,
    draws: impl FnOnce(Able<'_>, &mut Alone, &Trial) -> Option<Drawn>,
) {
    let trial = kani::any::<Trial>();
    let mut scene = Alone::any(trial.draw);
    let terms = &any_terms();
    let may = scene.user.may_use(terms, scene.known).is_ok();
    kani::cover!(!may, "may not");
    kani::cover!(may && trial.draw == Draw::Nothing, "nothing to draw");
    kani::cover!(
        may && trial.draw == Draw::Known && scene.number == 101,
        "one in 101"
    );
    kani::cover!(
        may && trial.draw == Draw::KnownOfAHundred && scene.number == 100,
        "one in 100"
    );
    kani::cover!(
        may && trial.draw == Draw::OnceLess && scene.number == i32::from(scene.known.0),
        "a draw equal to what the archer knows"
    );
    kani::cover!(may && trial.well.rounds == 2 && terms.mana > 0, "as usual");
    // Which one it is only says how well they know it, and that can be anything here.
    let allowed = decides_by(&mut scene, Skill::Kick, terms, b"");
    assert!(scene.tried == Some(Skill::Kick));
    let Some(able) = allowed else {
        assert!(!may && scene.checks.get() == 1 && scene.has_done_nothing());
        return;
    };
    assert!(may && scene.checks.get() == 0 && scene.has_done_nothing());

    let goes_well = scene.goes_well(trial.draw);
    let drawn = draws(able, &mut scene, &trial);
    assert!(drawn == if goes_well { asks } else { Some(Drawn::Badly) });
    assert!(scene.draws == u32::from(trial.draw != Draw::Nothing));
    assert!(scene.checks.get() == 0);
    let cost = match drawn {
        Some(Drawn::Well) => trial.well,
        Some(Drawn::Badly) => trial.badly,
        None => {
            assert!(scene.payments == 0 && scene.waits == 0);
            return;
        }
    };
    assert!(scene.payments == 1 && scene.paid == cost.mana.of(terms));
    assert!(scene.waits == u32::from(cost.rounds > 0));
    assert!(scene.waited == u32::from(cost.rounds) * ROUND);
}

#[kani::proof]
fn a_skill_is_drawn_and_paid_once() {
    is_paid_once(Some(Drawn::Well), |able, scene, trial| {
        Some(able.draw(scene, trial))
    });
}

/// The extra half is due before the brewer can be stunned. Check the balance
/// at the mishap, including a brewer with just enough mana to start.
#[kani::proof]
fn a_spoiled_brew_costs_half_before_and_all_after() {
    let mut scene = Alone::any(Draw::Known);
    let terms = &any_terms();
    let allowed = decides_by(&mut scene, Skill::Brew, terms, b"");
    assert!(scene.tried == Some(Skill::Brew));
    let Some(able) = allowed else {
        assert!(scene.has_done_nothing());
        return;
    };
    let god: bool = kani::any();
    let missed = scene.number > i32::from(scene.known.0);
    let full = i32::from(terms.mana);
    let mut spoiled = false;
    able.pay_for_brew(&mut scene, god, 2 * ROUND, |scene| {
        assert!(scene.draws == 1 && scene.waits == 0);
        assert!(scene.payments == 1 && scene.paid == full / 2);
        spoiled = true;
    });
    kani::cover!(missed && god && !spoiled, "a god cannot spoil a brew");
    kani::cover!(
        spoiled && full == 15 && scene.user.mana == full,
        "just enough to begin"
    );
    kani::cover!(!missed && !god, "a good roll");
    assert!(scene.draws == 1 && spoiled == (missed && !god));
    assert!(scene.payments == 1 + u32::from(spoiled));
    assert!(scene.paid == if spoiled { (full * 3) / 2 } else { full });
    assert!(scene.waits == u32::from(spoiled));
    assert!(scene.waited == if spoiled { 2 * ROUND } else { 0 });
}

#[kani::proof]
fn a_missile_flies_before_the_wait() {
    is_paid_once(Some(Drawn::Well), |able, scene, trial| {
        let drawn = able.before_cost(scene, trial, |scene, drawn| {
            assert!(scene.draws == u32::from(trial.draw != Draw::Nothing));
            assert!(scene.payments == 0 && scene.waits == 0);
            drawn
        });
        Some(drawn)
    });
}

#[kani::proof]
fn a_skill_that_draws_first_is_paid_once() {
    let answer = match kani::any::<u8>() {
        0 => None,
        1 => Some(Drawn::Badly),
        _ => Some(Drawn::Well),
    };
    is_paid_once(answer, |able, scene, trial| {
        let should_ask = scene.goes_well(trial.draw);
        let mut asked = false;
        let drawn = able.draw_first(scene, trial, |scene| {
            asked = true;
            assert!(scene.draws == u32::from(trial.draw != Draw::Nothing));
            assert!(scene.payments == 0 && scene.waits == 0);
            answer
        });
        assert!(asked == should_ask);
        kani::cover!(drawn.is_none(), "it costs nothing");
        drawn
    });
}

#[kani::proof]
#[kani::should_panic]
fn a_skill_that_is_paid_twice_is_noticed() {
    is_paid_once(Some(Drawn::Well), |able, scene, trial| {
        let price = trial.well.mana.of(able.terms);
        let drawn = able.draw(scene, trial);
        scene.takes_mana(price);
        Some(drawn)
    });
}
