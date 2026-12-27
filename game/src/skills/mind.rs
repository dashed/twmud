//! Hypnosis, suggestion and animal friendship in skills.c.

use super::contest::{Ability, Contest};
use super::feats::{
    BY_ONE_DRAW, BY_THE_STEPS, FEAT, Feat, Whom, between, cost, openly, own, usual,
};
use super::table::Skill;
use super::user::Played;
use super::using::{Drawn, Mana, Trial, ask};
use crate::commands::{Call, Command, CommandNumber, Whose, first_that_counts, halves};
use crate::effects::change::Flags;
use crate::find::{People, Wanted, person};
use crate::following::{NO_PLACE, Obeying};
use crate::spells::gives::{Both, If, PAYS_ATTENTION, Step, Who, hardens, tell};
use crate::spells::saving::Saving;
use crate::spells::songs::has_instrument;
use crate::spells::working::{Goal, Source, Working, is_god};
use crate::telling::{Act, Phrase, Telling, To};
use crate::world::flags::{AffectFlags, Immunities};
use crate::world::live::Kind;
use crate::world::template::Immunity;

use Who::{Actor, Target};

const RESISTANT: Immunity = Immunity {
    resistant: Immunities::CHARM,
    ..Flags::NONE.immunity
};

const IMMUNE: Immunity = Immunity {
    immune: Immunities::CHARM,
    ..Flags::NONE.immunity
};

/// A monster that has withstood it once resists all such charms from then on, and after the second time
/// it is immune.
const LEARNS_FROM_IT: Step = Step::When(
    If::Both(
        &If::Not(&If::Plays(Target)),
        &If::Not(&If::Immune(Target, Immunities::CHARM)),
    ),
    &[Step::Either(
        If::Resists(Target, Immunities::CHARM),
        &[hardens(Target, IMMUNE)],
        &[hardens(Target, RESISTANT)],
    )],
);

/// They follow the user and obey for as long as that one has the mana, as after the spell that charms.
pub(super) const HYPNOSIS: Feat = Feat {
    whom: Whom::Named,
    before: &[
        Step::Stop(
            If::Both(&If::Plays(Actor), &If::Plays(Target)),
            &[
                openly("$CYYou can't seem to hypnotize $N.", To::Actor),
                between("$CY$n tries to hypnotizes you, but can't.", To::Other),
                between("$CY$n tries to hypnotize $N but fails.", To::Room),
            ],
        ),
        Step::Stop(
            If::LeadsTheActor,
            &[tell(
                Actor,
                "Sorry, following in circles cannot be allowed.\n\r",
            )],
        ),
        PAYS_ATTENTION,
        Step::Stop(If::NoPlaceForMore, &[tell(Actor, NO_PLACE)]),
    ],
    trial: usual(1),
    well: &[
        Step::Stop(
            If::KeepsTheirMind,
            &[
                Step::Either(
                    If::Dares,
                    &[
                        between("$n fails to hypnotize a now $CRangry$CN $N!", To::Room),
                        between(
                            "You are $CRangered$CN by $n's attempt to hypnotize you!",
                            To::Other,
                        ),
                        own("You fail to hypnotize a now $CRangry$CN $N!"),
                        Step::Hates,
                        Step::When(If::Not(&If::Fights(Target)), &[Step::StrikesBack]),
                    ],
                    &[
                        openly("You fail to hypnotize $N.", To::Actor),
                        between("$n attempts to hypnotize you.", To::Other),
                        between("$n fails to hypnotize $N.", To::Room),
                    ],
                ),
                LEARNS_FROM_IT,
            ],
        ),
        between("$n hypnotizes $N.", To::Room),
        between("You are hypnotized by $n.", To::Other),
        own("You hypnotize $N."),
        Step::Charms(Skill::Hypnosis),
    ],
    badly: &[tell(Actor, "Your attempt at hypnosis was laughable.\n\r")],
    ..FEAT
};

/// Either the attempt itself was poor, or the animal resisted it.
const FAILED: &[Step] = &[
    Step::Pays(Mana::Half),
    Step::Either(
        If::ByLevel(Target, 100),
        &[
            own("You try to make friends with $N but get attacked for your efforts!"),
            between(
                "$n puts out $s hands to make friends with $N but gets attacked!",
                To::Room,
            ),
            Step::Hates,
            Step::Attacks(Target),
        ],
        &[
            own("You try to make friends with $N but are unsuccesful."),
            between(
                "$n puts out $s hands to make friends with $N but is unsuccesful.",
                To::Room,
            ),
        ],
    ),
    Step::Waits(Actor, 2),
];

/// An animal that makes friends needs no upkeep. The saving throw in do_animal_friendship
/// has no bonus even for those immune to charm: saves_spell disregards its last argument.
pub(super) const BEFRIEND: Feat = Feat {
    whom: Whom::NamedAsFor(Skill::Rescue),
    before: &[
        Step::Stop(
            If::LeadsTheActor,
            &[tell(
                Actor,
                "Sorry, following in circles can not be allowed.\n\r",
            )],
        ),
        Step::Stop(If::NoPlaceForMore, &[tell(Actor, NO_PLACE)]),
        Step::Stop(
            If::Not(&If::Animal),
            &[tell(Actor, "Sorry, that's not an animal.\n\r")],
        ),
        PAYS_ATTENTION,
        Step::Stop(
            If::Outranked,
            &[tell(
                Actor,
                "This beast is too powerful for you to befriend!\n\r",
            )],
        ),
        Step::Stop(
            If::Affected(Target, AffectFlags::CHARM),
            &[tell(
                Actor,
                "That creature is already someone's friend!\n\r",
            )],
        ),
    ],
    trial: BY_ONE_DRAW,
    well: &[
        Step::Stop(If::Saved(Saving::Spell, 0), FAILED),
        Step::Pays(Mana::All),
        own("You make friends with $N!"),
        between(
            "$n puts out $s hands to make friends with $N and is successful!",
            To::Room,
        ),
        Step::Charms(Skill::Befriend),
        Step::Waits(Actor, 2),
    ],
    badly: FAILED,
    ..FEAT
};

/// Nothing is drawn: it costs all of the mana, whatever comes of it.
const COSTS_ALL: Trial = Trial {
    well: cost(Mana::All, 0),
    ..BY_THE_STEPS
};

/// By their numbers, from one to another: what a monster can be brought to do. No other command can be
/// suggested, not even one like `drop`.
const HARMLESS: [(u16, u16); 53] = [
    (1, 9),
    (17, 19),
    (22, 37),
    (40, 40),
    (42, 46),
    (49, 49),
    (53, 53),
    (75, 75),
    (83, 84),
    (86, 86),
    (94, 94),
    (96, 128),
    (130, 147),
    (151, 151),
    (154, 163),
    (165, 165),
    (169, 169),
    (171, 172),
    (176, 176),
    (178, 192),
    (197, 198),
    (206, 207),
    (209, 209),
    (214, 214),
    (232, 233),
    (239, 239),
    (245, 246),
    (248, 249),
    (252, 252),
    (257, 257),
    (260, 260),
    (262, 299),
    (301, 309),
    (311, 319),
    (323, 323),
    (327, 327),
    (329, 329),
    (331, 332),
    (334, 334),
    (338, 338),
    (355, 364),
    (367, 367),
    (375, 376),
    (389, 397),
    (410, 414),
    (416, 416),
    (422, 427),
    (431, 431),
    (434, 434),
    (436, 437),
    (456, 456),
    (464, 480),
    (485, 487),
];

/// Only the commands in the old game's suggestion list can be handed on.
pub fn may_suggest(CommandNumber(number): CommandNumber) -> bool {
    HARMLESS
        .iter()
        .any(|(first, last)| (*first..=*last).contains(&number))
}

const ASLEEP: Step = Step::Stop(
    If::Either(&If::Sleeps(Target), &If::Fights(Target)),
    &[openly(
        "You decide against persuading a sleeping $N.",
        To::Actor,
    )],
);

const IS_NOT_PERSUADED: Step = Step::Stop(
    If::Loses(Contest {
        between_equals: 20,
        counts: &[Ability::Intelligence, Ability::Charisma],
        armor: false,
        against: Immunities::BARD,
    }),
    &[Step::Either(
        If::Percent(33),
        &[
            openly(
                "The now angry $N does not like your attempt at persuasion!",
                To::Actor,
            ),
            between(
                "You are angered by $n's attempt to persuade you!",
                To::Other,
            ),
            between(
                "$N becomes very critical of $n's suggestions - and attacks!",
                To::Room,
            ),
            Step::Hates,
            Step::StrikesBack,
        ],
        &[
            openly("$N is not persuaded.", To::Actor),
            between("$n tries to suggest something improper.", To::Other),
            between("$N ignores $n's suggestion.", To::Room),
        ],
    )],
);

/// Somebody types `suggestion`, and if it is well received, a monster does what they have suggested, as if
/// it had typed that: `do_suggestion`.
pub fn suggest(stage: &mut (impl Played + Obeying), call: Call) {
    const WHAT: &str = "Whom do you wish to suggest to do what?\n\r";

    let me = stage.player();
    let Some(able) = ask(stage, call) else {
        return;
    };
    let (name, line) = halves(able.argument());
    let _: Drawn = able.draw(stage, &COSTS_ALL);
    if !has_instrument(stage, me) {
        return;
    }
    if name.is_empty() || line.is_empty() {
        return stage.tell(me, WHAT);
    }
    let Some(other) = person(stage, me, Wanted::read(name), People::Here) else {
        return stage.tell(me, "Try suggesting to someone who is here!\n\r");
    };
    if is_god(stage, other) {
        let text = "Do you really think you can influence an immortal?\n\r";
        return stage.tell(me, text);
    }
    if { stage.world().character(other) }.is_some_and(|is| is.kind() == Kind::Player) {
        let text = "You can just keep your suggestions to yourself!\n\r";
        return stage.tell(me, text);
    }
    let Some(command) = Command::find(&first_that_counts(line).0) else {
        return stage.tell(me, WHAT);
    };
    let working = Working {
        spell: Skill::Suggestion,
        level: { stage.world().character(me) }.map_or(0, |me| me.life().level()),
        source: Source::Spell,
        caster: me,
        on: Some(Goal::Somebody(other)),
    };
    let both = Both::of_skill(working, other, 0, false);
    if !both.go_on(stage, &[ASLEEP, IS_NOT_PERSUADED]) {
        return;
    }
    if !may_suggest(command.number()) {
        let text = "You can't suggest that someone will do that!\n\r";
        return stage.tell(me, text);
    }
    let text = Phrase::from("$n has suggested that you '")
        .words(line)
        .then("'.");
    stage.act(&Act::new(text, me).towards(other), To::Other);
    stage.tell(me, "Ok.\n\r");
    stage.does(other, line, Whose::HANDED_ON);
    stage.act(&Act::new("$N is persuaded.", me).towards(other), To::Actor);
    let text = Phrase::from("$n has suggested that $N should '")
        .words(line)
        .then("'.");
    stage.act(&Act::new(text, me).towards(other).hidden(), To::Room);
}
